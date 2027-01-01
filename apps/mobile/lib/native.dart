import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

import 'transport.dart' show ServiceConfig;

typedef Json = Map<String, dynamic>;

/// Test doubles use the same request protocol without reading real profiles.
abstract interface class Host {
  Future<Json> request(String op, [Object body = const <String, dynamic>{}]);
  Future<void> close();
}

typedef OpenHost = Future<Host> Function(
  String root,
  bool online,
  int? requests,
  int? budget, {
  ServiceConfig? service,
  int? maxTokens,
});

class LocalError implements Exception {
  const LocalError(this.code);
  final String code;
}

// Only this isolate owns pointers. Keys never cross the native channel.
void _serve(SendPort port) {
  try {
    final library = Platform.isIOS
        ? DynamicLibrary.process()
        : DynamicLibrary.open(
            Platform.isAndroid
                ? 'libwxt_mobile.so'
                : Platform.environment['WXT_TEST_LIB']!,
          );
    final call = library
        .lookupFunction<
          Pointer<Utf8> Function(Pointer<Utf8>),
          Pointer<Utf8> Function(Pointer<Utf8>)
        >('wxt_call');
    final release = library
        .lookupFunction<
          Void Function(Pointer<Utf8>),
          void Function(Pointer<Utf8>)
        >('wxt_free');
    final inbox = ReceivePort();
    port.send(inbox.sendPort);
    inbox.listen((dynamic message) {
      final (int id, Json request) = message as (int, Json);
      try {
        final input = jsonEncode(request).toNativeUtf8();
        try {
          final output = call(input);
          if (output == nullptr) throw const LocalError('engine');
          try {
            port.send((id, jsonDecode(output.toDartString()) as Json));
          } finally {
            release(output);
          }
        } finally {
          malloc.free(input);
        }
      } catch (_) {
        port.send((id, <String, dynamic>{'error': 'engine'}));
      }
      if (request['op'] == '/close') inbox.close();
    });
  } catch (_) {
    port.send(null);
  }
}

/// One worker per application session. Sequence numbers below are for IPC
/// only. Rust enforces the independent question and receipt sequence.
final class NativeHost implements Host {
  NativeHost._();
  final _port = ReceivePort();
  final _ready = Completer<SendPort>();
  final _requests = <int, Completer<Json>>{};
  int _counter = 0;
  int _handle = 0;
  bool _ended = false;
  Isolate? _worker;

  static Future<Host> open(
    String root,
    bool online,
    int? requests,
    int? budget, {
    ServiceConfig? service,
    int? maxTokens,
  }) async {
    final host = NativeHost._();
    host._port.listen(host._receive);
    try {
      host._worker = await Isolate.spawn(
        _serve,
        host._port.sendPort,
        onExit: host._port.sendPort,
        onError: host._port.sendPort,
        debugName: 'WenXingTu',
      );
      await host._ready.future.timeout(const Duration(seconds: 10));
      final payload = <String, dynamic>{
        'op': '/open',
        'root': root,
        'online': online,
        'maxRequests': requests,
        'budgetFen': budget,
      };
      if (online && service != null) {
        payload['provider'] = service.provider.id;
        if (service.effectiveModel.isNotEmpty) {
          payload['model'] = service.effectiveModel;
        }
        if (service.provider.usesBaseUrl && service.effectiveBaseUrl.isNotEmpty) {
          payload['baseUrl'] = service.effectiveBaseUrl;
        }
        if (maxTokens != null) {
          payload['maxTokens'] = maxTokens;
        }
      }
      final result = await host._call(payload);
      host._handle = result['host'] as int;
      return host;
    } catch (_) {
      host._finish();
      rethrow;
    }
  }

  void _receive(dynamic message) {
    if (message is SendPort) {
      _ready.complete(message);
    } else if (message is (int, Json)) {
      final reply = _requests.remove(message.$1);
      if (reply == null) return;
      final value = message.$2;
      if (value['error'] is String) {
        reply.completeError(LocalError(value['error'] as String));
      } else {
        reply.complete(value);
      }
    } else {
      _finish();
    }
  }

  void _finish() {
    if (_ended) return;
    _ended = true;
    const error = LocalError('closed');
    if (!_ready.isCompleted && _worker != null) _ready.completeError(error);
    for (final c in _requests.values) {
      c.completeError(error);
    }
    _requests.clear();
    _port.close();
    _worker?.kill(priority: Isolate.beforeNextEvent);
  }

  Future<Json> _call(Json request) async {
    final send = await _ready.future;
    if (_ended) throw const LocalError('closed');
    final id = ++_counter;
    final c = _requests[id] = Completer<Json>();
    send.send((id, request));
    try {
      return await c.future.timeout(const Duration(seconds: 25));
    } finally {
      _requests.remove(id);
    }
  }

  @override
  Future<Json> request(String op, [Object body = const <String, dynamic>{}]) =>
      _call({'op': op, 'host': _handle, 'body': body});

  @override
  Future<void> close() async {
    if (_ended) return;
    try {
      await request('/close');
    } finally {
      _finish();
    }
  }
}
