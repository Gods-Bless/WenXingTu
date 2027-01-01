import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

typedef Response = ({int status, String body});
const _failed = (status: 0, body: '');

enum ModelProviderType {
  deepseek(
    id: 'deepseek',
    label: 'DeepSeek',
    shortLabel: 'DeepSeek',
    defaultModel: 'deepseek-flash',
    presets: ['deepseek-flash', 'deepseek-v4-pro'],
    keyHint: 'sk-…',
    requiresKey: true,
    usesBaseUrl: false,
  ),
  openai(
    id: 'openai',
    label: 'OpenAI',
    shortLabel: 'OpenAI',
    defaultModel: 'gpt-4.1-mini',
    presets: ['gpt-4.1-mini', 'gpt-4o-mini', 'gpt-4o', 'gpt-4.1', 'gpt-5-mini'],
    keyHint: 'sk-…',
    requiresKey: true,
    usesBaseUrl: false,
  ),
  anthropic(
    id: 'anthropic',
    label: 'Anthropic Claude',
    shortLabel: 'Claude',
    defaultModel: 'claude-haiku-4-5',
    presets: ['claude-haiku-4-5', 'claude-sonnet-4-5', 'claude-3-5-haiku-latest'],
    keyHint: 'sk-ant-…',
    requiresKey: true,
    usesBaseUrl: false,
  ),
  gemini(
    id: 'gemini',
    label: 'Google Gemini',
    shortLabel: 'Gemini',
    defaultModel: 'gemini-3.5-flash',
    presets: [
      'gemini-3.5-flash',
      'gemini-3.5-flash-lite',
      'gemini-flash-latest',
      'gemini-3.1-pro-preview',
    ],
    keyHint: 'AIza…',
    requiresKey: true,
    usesBaseUrl: false,
  ),
  openaiCompat(
    id: 'openai-compat',
    label: 'OpenAI 兼容（通义/智谱/Kimi 等）',
    shortLabel: '兼容服务',
    defaultModel: '',
    presets: ['qwen-plus', 'glm-4-plus', 'kimi-k2-0711-preview'],
    keyHint: '服务商 API Key',
    requiresKey: true,
    usesBaseUrl: true,
  ),
  local(
    id: 'local',
    label: '本机模型（Ollama / LM Studio）',
    shortLabel: '本机模型',
    defaultModel: 'qwen2.5:7b',
    presets: ['qwen2.5:7b', 'llama3.2', 'gemma3:4b'],
    keyHint: '通常留空（仅本机回环）',
    requiresKey: false,
    usesBaseUrl: true,
  );

  const ModelProviderType({
    required this.id,
    required this.label,
    required this.shortLabel,
    required this.defaultModel,
    required this.presets,
    required this.keyHint,
    required this.requiresKey,
    required this.usesBaseUrl,
  });

  final String id;
  final String label;
  final String shortLabel;
  final String defaultModel;
  final List<String> presets;
  final String keyHint;
  final bool requiresKey;
  final bool usesBaseUrl;
}

final class ServiceConfig {
  const ServiceConfig({
    required this.provider,
    required this.model,
    this.baseUrl = '',
  });

  const ServiceConfig.deepseek({String model = 'deepseek-flash'})
    : provider = ModelProviderType.deepseek,
      model = model,
      baseUrl = '';

  final ModelProviderType provider;
  final String model;
  final String baseUrl;

  String get effectiveModel =>
      model.trim().isEmpty ? provider.defaultModel : model.trim();

  String get effectiveBaseUrl {
    final trimmed = baseUrl.trim();
    if (provider == ModelProviderType.local && trimmed.isEmpty) {
      return 'http://127.0.0.1:11434/v1';
    }
    return trimmed;
  }

  bool get validModel {
    final m = effectiveModel;
    if (m.isEmpty || m.length > 128 || m.contains('..') || m.startsWith('/') || m.endsWith('/')) {
      return false;
    }
    if (provider == ModelProviderType.deepseek) {
      return m == 'deepseek-flash' || m == 'deepseek-v4-pro';
    }
    if (provider == ModelProviderType.gemini) {
      return RegExp(r'^[a-zA-Z0-9._-]+$').hasMatch(m);
    }
    return RegExp(r'^[a-zA-Z0-9._:/-]+$').hasMatch(m);
  }

  bool validKey(String key) => validKeyFor(provider, key);

  /// Strict URL validation mirroring Rust `spec.rs`. Never permits userinfo,
  /// redirects, non-HTTPS remote endpoints, or non-loopback local endpoints.
  Uri? endpointUri() {
    if (!validModel) return null;
    switch (provider) {
      case ModelProviderType.deepseek:
        return Uri.https('api.deepseek.com', '/chat/completions');
      case ModelProviderType.openai:
        return Uri.https('api.openai.com', '/v1/chat/completions');
      case ModelProviderType.anthropic:
        return Uri.https('api.anthropic.com', '/v1/messages');
      case ModelProviderType.gemini:
        return Uri.https(
          'generativelanguage.googleapis.com',
          '/v1beta/models/$effectiveModel:streamGenerateContent',
          {'alt': 'sse'},
        );
      case ModelProviderType.openaiCompat:
        return _normalizeOpenAiUri(effectiveBaseUrl, loopbackOnly: false);
      case ModelProviderType.local:
        return _normalizeOpenAiUri(effectiveBaseUrl, loopbackOnly: true);
    }
  }

  @override
  bool operator ==(Object other) =>
      other is ServiceConfig &&
      other.provider == provider &&
      other.effectiveModel == effectiveModel &&
      other.effectiveBaseUrl == effectiveBaseUrl;

  @override
  int get hashCode => Object.hash(provider, effectiveModel, effectiveBaseUrl);
}

bool _isLoopbackHost(String host) {
  final lower = host.toLowerCase();
  if (lower == 'localhost') return true;
  final address = InternetAddress.tryParse(host);
  return address != null && address.isLoopback;
}

Uri? _normalizeOpenAiUri(String raw, {required bool loopbackOnly}) {
  if (raw.isEmpty ||
      raw.length > 512 ||
      raw.contains(RegExp(r'[\s?#@\\"\x27]')) ||
      raw.codeUnits.any((c) => c < 0x21 || c > 0x7E)) {
    return null;
  }
  final parsed = Uri.tryParse(raw);
  if (parsed == null ||
      !parsed.hasAuthority ||
      parsed.host.isEmpty ||
      parsed.userInfo.isNotEmpty ||
      parsed.hasQuery ||
      parsed.hasFragment) {
    return null;
  }
  if (loopbackOnly) {
    if (parsed.scheme != 'http' && parsed.scheme != 'https') return null;
    if (!_isLoopbackHost(parsed.host)) return null;
  } else {
    if (parsed.scheme != 'https') return null;
    if (_isLoopbackHost(parsed.host)) return null;
    final addr = InternetAddress.tryParse(parsed.host);
    if (addr == null && !parsed.host.contains('.')) return null;
  }
  final rawPath = parsed.path;
  if (rawPath.contains('//') || rawPath.split('/').contains('..')) return null;
  final trimmed = rawPath.replaceFirst(RegExp(r'/+$'), '');
  final endpointPath = trimmed.endsWith('/chat/completions')
      ? trimmed
      : trimmed.isEmpty
      ? '/v1/chat/completions'
      : '$trimmed/chat/completions';
  return parsed.replace(path: endpointPath);
}

bool validKey(String key) => validKeyFor(ModelProviderType.deepseek, key);

bool validKeyFor(ModelProviderType provider, String key) {
  switch (provider) {
    case ModelProviderType.deepseek:
    case ModelProviderType.openai:
      return RegExp(r'^sk-[a-zA-Z0-9_-]{16,509}$').hasMatch(key);
    case ModelProviderType.anthropic:
      return RegExp(r'^sk-ant-[a-zA-Z0-9_-]{16,505}$').hasMatch(key);
    case ModelProviderType.gemini:
      return RegExp(r'^AIza[a-zA-Z0-9_-]{20,508}$').hasMatch(key);
    case ModelProviderType.openaiCompat:
      return RegExp(r'^[a-zA-Z0-9._:+\-/=]{16,512}$').hasMatch(key);
    case ModelProviderType.local:
      return key.isEmpty ||
          RegExp(r'^[a-zA-Z0-9._:+\-/=]{16,512}$').hasMatch(key);
  }
}

abstract interface class Transfer {
  Future<Response> post(String body, String key);
  void cancel();
}

/// A single bounded request for the explicitly configured model provider.
/// Never accepts a destination, redirect, external proxy, certificate override,
/// or authorization header from lesson content.
class ProviderTransfer implements Transfer {
  ProviderTransfer(this.service);
  final ServiceConfig service;
  static const maxBytes = 2 * 1024 * 1024;
  HttpClient? _client;
  bool _cancelled = false;

  @override
  void cancel() {
    _cancelled = true;
    _client?.close(force: true);
  }

  @override
  Future<Response> post(String body, String key) async {
    final destination = service.endpointUri();
    if (_cancelled ||
        _client != null ||
        destination == null ||
        !service.validKey(key) ||
        (key.isNotEmpty && body.contains(key)) ||
        !body.startsWith('{')) {
      return _failed;
    }
    final data = utf8.encode(body);
    if (data.length > 256 * 1024) return (status: 413, body: '');
    try {
      final client = _client = HttpClient()
        ..connectionTimeout = const Duration(seconds: 10)
        ..autoUncompress = false
        ..findProxy = (_) => 'DIRECT';
      return await _send(
        client,
        destination,
        data,
        key,
      ).timeout(const Duration(seconds: 60));
    } on TimeoutException {
      return (status: 408, body: '');
    } catch (_) {
      return _failed;
    } finally {
      cancel();
    }
  }

  Future<Response> _send(
    HttpClient client,
    Uri destination,
    Uint8List data,
    String key,
  ) async {
    final request = await client.postUrl(destination);
    if (_cancelled) {
      request.abort();
      return _failed;
    }
    request
      ..followRedirects = false
      ..persistentConnection = false
      ..contentLength = data.length
      ..headers.contentType = ContentType.json
      ..headers.set('accept-encoding', 'identity');
    switch (service.provider) {
      case ModelProviderType.deepseek:
      case ModelProviderType.openai:
      case ModelProviderType.openaiCompat:
        request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $key');
      case ModelProviderType.anthropic:
        request.headers.set('x-api-key', key);
        request.headers.set('anthropic-version', '2023-06-01');
      case ModelProviderType.gemini:
        request.headers.set('x-goog-api-key', key);
      case ModelProviderType.local:
        if (key.isNotEmpty) {
          request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $key');
        }
    }
    request.add(data);
    final response = await request.close();
    if (response.statusCode != 200) {
      return (status: response.statusCode, body: '');
    }
    if (response.contentLength > maxBytes) return (status: 413, body: '');
    final out = BytesBuilder(copy: false);
    await for (final chunk in response) {
      if (_cancelled) return _failed;
      if (out.length + chunk.length > maxBytes) return (status: 413, body: '');
      out.add(chunk);
    }
    if (_cancelled) return _failed;
    final result = utf8.decode(out.takeBytes());
    if (key.isNotEmpty && result.contains(key)) return _failed;
    return (status: 200, body: result);
  }
}

/// Backward-compatible DeepSeek transfer using the official pinned endpoint.
final class DeepSeekTransfer extends ProviderTransfer {
  DeepSeekTransfer() : super(const ServiceConfig.deepseek());
}
