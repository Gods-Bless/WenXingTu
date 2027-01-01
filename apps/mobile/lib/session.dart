import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'native.dart';
import 'transport.dart';

Future<String> _profileRoot() async {
  const platform = MethodChannel('org.wenxingtu.mobile/storage');
  final root = await platform.invokeMethod<String>('root');
  if (root == null || !root.startsWith('/')) throw const LocalError('storage');
  return root;
}

class Session extends ChangeNotifier {
  Session({
    OpenHost open = NativeHost.open,
    Future<String> Function() directory = _profileRoot,
    Transfer Function()? transfer,
  }) : _open = open,
       _directory = directory,
       _transfer = transfer;

  final OpenHost _open;
  final Future<String> Function() _directory;
  final Transfer Function()? _transfer;
  Host? _host;
  ServiceConfig _service = const ServiceConfig.deepseek();
  String _key = '';
  Json _view = {};
  Json? _delivery;
  bool _online = false;
  bool _busy = false;
  bool _disposed = false;
  bool _foreground = true;
  bool _cancelled = false;
  bool _confirmed = false;
  String _error = '';
  int _seq = 0;
  int? _pending;
  Transfer? _network;
  int? _requestId;

  Json get view => _view;
  Json? get delivery => _delivery;
  bool get online => _online;
  bool get busy => _busy;
  ServiceConfig get service => _service;
  bool get hasKey => _key.isNotEmpty;
  bool get canAsk => !_online || !_service.provider.requiresKey || hasKey;
  String get error => _error;
  int get maxRequests => _view['limits']?['maxRequests'] as int? ?? 60;
  int get budgetFen => _view['limits']?['budgetFen'] as int? ?? 100;

  void _update() {
    if (!_disposed) notifyListeners();
  }

  void setForeground(bool active) {
    _foreground = active;
    if (!active && _pending != null) unawaited(cancel());
    if (active) _update();
  }

  Future<void> restart() async {
    await configure(online: _online, service: _service, key: _key);
  }

  bool _reject(String message) {
    _error = message;
    _update();
    return false;
  }

  Future<bool> configure({
    required bool online,
    ServiceConfig? service,
    String? key,
    int? maxRequests,
    int? budgetFen,
  }) async {
    if (_disposed || busy) return false;
    final nextService = online ? (service ?? _service) : _service;
    if (online) {
      if (!nextService.validModel) {
        return _reject('请检查模型名称格式。');
      }
      if (nextService.endpointUri() == null) {
        return _reject(
          nextService.provider == ModelProviderType.local
              ? '本机模型仅允许连接 127.0.0.1、localhost 或 [::1] 回环地址。'
              : '请填写有效的 https:// 接口地址。',
        );
      }
    }
    // Never reuse a previous provider's API key after switching providers.
    final sameProvider = nextService.provider == _service.provider;
    final next = online
        ? (key?.trim() ?? (sameProvider ? _key : ''))
        : '';
    if (online && next.isNotEmpty && !nextService.validKey(next)) {
      return _reject('请检查 ${nextService.provider.shortLabel} 密钥格式。');
    }
    if ((maxRequests == null) != (budgetFen == null) ||
        maxRequests != null && (maxRequests < 1 || maxRequests > 1000) ||
        budgetFen != null && (budgetFen < 1 || budgetFen > 10000)) {
      return _reject('请同时设置次数和金额上限，或全部留空。');
    }
    _busy = true;
    _error = '';
    _view = {};
    _delivery = null;
    _online = online;
    if (online) _service = nextService;
    _key = next;
    _update();
    try {
      final old = _host;
      _host = null;
      await old?.close();
      final root = await _directory();
      if (_disposed) return false;
      final host = await _open(
        root,
        online,
        online ? maxRequests : null,
        online ? budgetFen : null,
        service: online ? _service : null,
      );
      if (_disposed) {
        await host.close();
        return false;
      }
      _host = host;
      final state = await host.request('/state');
      _seq = state['seq'] as int;
      _view = state['view'] as Json;
      return true;
    } catch (_) {
      _key = '';
      _error = '无法打开本机档案，请检查配置与可用空间后重试。';
      return false;
    } finally {
      _busy = false;
      _update();
    }
  }

  static const _questions = {'ask', 'open', 'branch', 'detour'};

  Future<bool> send(
    String op, {
    String text = '',
    int id = 0,
    int grade = 0,
    Json? reference,
  }) async {
    final host = _host;
    if (busy || !_foreground || _disposed || host == null || view.isEmpty) {
      return false;
    }
    final question = _questions.contains(op);
    if (online && (op == 'consent' || question) && !canAsk) {
      return _reject('请先配置服务密钥。你仍可管理本机档案。');
    }
    if (hasKey && text.contains(_key)) return _reject('请不要在问题或档案中填写密钥。');
    if (utf8.encode(text).length > 16384) return _reject('内容太长，请分成几个问题。');
    final seq = _seq + 1;
    final command = {
      'op': op,
      'text': text,
      'id': id,
      'grade': grade,
      'seq': seq,
      if (reference != null)
        'reference': {
          'source': reference['source'],
          'state': reference['state'],
        },
    };
    if (utf8.encode(jsonEncode(command)).length > 24 * 1024) {
      return _reject('请先缩短问题。');
    }
    _busy = true;
    _error = '';
    _confirmed = false;
    _cancelled = false;
    if (question) _pending = seq;
    _update();
    try {
      // A failed submit is never retried. The host owns the durable call ledger.
      var state = await host.request('/run', command);
      while (!_disposed && state['busy'] == true) {
        if (state['seq'] != seq) throw const LocalError('sequence');
        final delivery = state['delivery'];
        if (delivery is Json && !_cancelled && _delivery == null) {
          _delivery = delivery;
          _update();
        }
        if (!_cancelled &&
            _foreground &&
            online &&
            question &&
            canAsk &&
            view['consent'] == true) {
          await _pump(host, seq);
        }
        await Future<void>.delayed(const Duration(milliseconds: 48));
        if (_disposed) return false;
        state = await host.request('/state');
      }
      if (_disposed) return false;
      if (state['seq'] != seq) throw const LocalError('sequence');
      _view = state['view'] as Json;
      _seq = seq;
      return !_cancelled && _view['referenceRejected'] != true;
    } catch (_) {
      // Never reconstruct an unknown turn or acknowledge a previous session.
      _view = {};
      _error = '本机连接中断，未自动重发。请重新连接并核对学习记录。';
      return false;
    } finally {
      _pending = null;
      _abort();
      _delivery = null;
      _busy = false;
      _update();
    }
  }

  Future<void> _pump(Host host, int seq) async {
    final poll = await host.request('/poll');
    if (_cancelled || _disposed || !_foreground || seq != _pending) return;
    if (_requestId != poll['active']) _abort();
    final request = poll['request'];
    if (request is! Json ||
        _network != null ||
        request['id'] != poll['active']) {
      return;
    }
    final id = _requestId = request['id'] as int;
    final transfer = _network =
        _transfer != null ? _transfer() : ProviderTransfer(_service);
    unawaited(_complete(host, transfer, id, seq, request['body'] as String));
  }

  Future<void> _complete(
    Host host,
    Transfer transfer,
    int id,
    int seq,
    String body,
  ) async {
    Response answer;
    try {
      answer = await transfer.post(body, _key);
    } catch (_) {
      answer = (status: 0, body: '');
    }
    if (_cancelled ||
        _disposed ||
        _pending != seq ||
        !_foreground ||
        !identical(_network, transfer) ||
        _requestId != id) {
      return;
    }
    try {
      await host.request('/reply', {
        'id': id,
        'status': answer.status,
        'body': answer.body,
      });
    } catch (_) {
      // The Rust deadline or a cancellation may have won. Never replay.
    }
  }

  void _abort() {
    _network?.cancel();
    _network = null;
    _requestId = null;
  }

  // Only the widget that painted this exact delivery can confirm it.
  void acknowledge(Json visible) {
    final seq = _pending;
    if (_disposed ||
        !_foreground ||
        _cancelled ||
        _confirmed ||
        seq == null ||
        !identical(visible, _delivery)) {
      return;
    }
    _confirmed = true;
    unawaited(_signal('/ack', seq));
  }

  Future<void> _signal(String op, int seq) async {
    try {
      await _host?.request(op, seq);
    } catch (_) {
      // Completion and cancellation can race. Only /state is authoritative.
    }
  }

  Future<void> cancel() async {
    final seq = _pending;
    if (seq == null || _cancelled || _confirmed) return;
    _cancelled = true;
    _delivery = null;
    _abort();
    _update();
    await _signal('/cancel', seq);
  }

  Future<void> shutdown() async {
    _disposed = true;
    _key = '';
    _view = {};
    _delivery = null;
    _pending = null;
    _abort();
    final host = _host;
    _host = null;
    try {
      await host?.close();
    } catch (_) {
      /* Host was already lost. */
    }
  }

  @override
  void dispose() {
    unawaited(shutdown());
    super.dispose();
  }
}
