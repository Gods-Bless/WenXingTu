import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:wenxingtu_mobile/session.dart';
import 'package:wenxingtu_mobile/native.dart';
import 'package:wenxingtu_mobile/transport.dart';

class Suspended implements Transfer {
  final started = Completer<void>();
  final result = Completer<Response>();
  bool cancelled = false;
  @override
  void cancel() {
    cancelled = true;
  }

  @override
  Future<Response> post(String body, String key) {
    started.complete();
    return result.future;
  }
}

void main() {
  final enabled = Platform.environment.containsKey('WXT_TEST_LIB');
  final fake = 'sk-' + 'x' * 24;
  test('malformed, cancelled and echoed secrets never open a socket', () async {
    expect(validKey('short'), isFalse);
    expect(validKey(fake + '\r\n'), isFalse);
    expect(validKeyFor(ModelProviderType.anthropic, 'sk-ant-api03-1234567890abcdef'), isTrue);
    expect(validKeyFor(ModelProviderType.anthropic, fake), isFalse);
    expect(validKeyFor(ModelProviderType.gemini, 'AIzaSySyntheticGeminiKey1234567890'), isTrue);
    expect(validKeyFor(ModelProviderType.gemini, fake), isFalse);
    expect(validKeyFor(ModelProviderType.openaiCompat, '1234567890abcdef.SyntheticGlmKey'), isTrue);
    expect(validKeyFor(ModelProviderType.local, ''), isTrue);

    // Endpoint & loopback security rules.
    expect(
      const ServiceConfig(
        provider: ModelProviderType.openaiCompat,
        model: 'qwen-plus',
        baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
      ).endpointUri().toString(),
      'https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions',
    );
    expect(
      const ServiceConfig(
        provider: ModelProviderType.openaiCompat,
        model: 'qwen-plus',
        baseUrl: 'http://dashscope.aliyuncs.com/compatible-mode/v1',
      ).endpointUri(),
      isNull,
    );
    expect(
      const ServiceConfig(
        provider: ModelProviderType.local,
        model: 'qwen2.5:7b',
        baseUrl: 'http://127.0.0.1:11434/v1',
      ).endpointUri().toString(),
      'http://127.0.0.1:11434/v1/chat/completions',
    );
    expect(
      const ServiceConfig(
        provider: ModelProviderType.local,
        model: 'qwen2.5:7b',
        baseUrl: 'http://192.168.1.9:11434/v1',
      ).endpointUri(),
      isNull,
    );
    expect(
      const ServiceConfig(
        provider: ModelProviderType.gemini,
        model: 'gemini-3.5-flash',
      ).endpointUri().toString(),
      'https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash:streamGenerateContent?alt=sse',
    );

    final t = DeepSeekTransfer();
    expect((await t.post('{"key":"$fake"}', fake)).status, 0);
    t.cancel();
    expect((await t.post('{}', fake)).status, 0);
  });

  group('In-process Rust and Flutter session', () {
    late Directory root;
    late Session s;
    late Suspended wire;
    setUp(() async {
      root = await Directory.systemTemp.createTemp('wxt-native-');
      wire = Suspended();
      s = Session(directory: () async => root.path, transfer: () => wire);
    });
    tearDown(() async {
      await s.shutdown();
      await root.delete(recursive: true);
    });

    test('invalid reconfiguration keeps the active writer available', () async {
      final a = await NativeHost.open(root.path, false, null, null);
      try {
        await expectLater(
          NativeHost.open('relative', false, null, null),
          throwsA(isA<LocalError>()),
        );
        await expectLater(
          NativeHost.open(root.path, true, 0, 5),
          throwsA(isA<LocalError>()),
        );
        expect((await a.request('/state'))['seq'], 0);
      } finally {
        await a.close();
      }
    });
    test(
      'new engine excludes stale handles, even for receipt and close',
      () async {
        final a = await NativeHost.open(root.path, false, null, null);
        final b = await NativeHost.open(root.path, false, null, null);
        try {
          await expectLater(a.request('/ack', 1), throwsA(isA<LocalError>()));
          await expectLater(a.close(), throwsA(isA<LocalError>()));
          expect((await b.request('/state'))['seq'], 0);
        } finally {
          await b.close();
        }
      },
    );

    test('backgrounding cancels a pending model, no resubmission or stale delivery', () async {
      expect(
        await s.configure(
          online: true,
          key: fake,
          maxRequests: 8,
          budgetFen: 12,
        ),
        true,
      );
      expect(s.maxRequests, 8);
      await s.send('create', text: '冬青', grade: 8);
      await s.send('consent');
      await s.send('record');
      expect(await s.send('ask', text: fake), false);
      final done = s.send('ask', text: '天空为什么是蓝色？');
      expect(await s.send('ask', text: '重复'), false);
      await wire.started.future.timeout(const Duration(seconds: 4));
      s.setForeground(false);
      expect(wire.cancelled, true);
      wire.result.complete((status: 200, body: 'not delivered'));
      expect(await done, false);
      expect(s.delivery, isNull);
      s.setForeground(true);
      expect(s.view['turns'], isEmpty);
      await s.send('page', text: 'history');
      expect(s.view['count'], 0);
      await s.configure(online: false);
      expect(s.hasKey, false);
      expect(s.view['profiles'], isEmpty);
      await s.configure(online: true);
      expect(s.maxRequests, 8);
      expect(s.hasKey, false);
      await s.send('choose', id: 1);
      expect(await s.send('consent'), false);
      expect(await s.send('ask', text: '测试'), false);
      expect(await s.send('page', text: 'history'), true);
      expect(s.view['count'], 0);
    });

    test(
      'stale paint is ignored, user may still cancel before confirmation',
      () async {
        await s.restart();
        await s.send('create', text: '早芽', grade: 6);
        await s.send('record');
        final rendered = Completer<void>();
        s.addListener(() {
          final d = s.delivery;
          if (d != null && !rendered.isCompleted) {
            s.acknowledge({...d});
            rendered.complete();
          }
        });
        final sent = s.send('ask', text: s.view['examples'][4] as String);
        await rendered.future.timeout(const Duration(seconds: 4));
        await s.cancel();
        expect(await sent, false);
        await s.send('page', text: 'history');
        expect(s.view['count'], 0);
      },
    );

    test(
      'multi-provider sessions configure Anthropic, Gemini, and keyless local loopback over FFI',
      () async {
        // Local loopback needs no API key and still passes consent + delivery.
        expect(
          await s.configure(
            online: true,
            service: const ServiceConfig(
              provider: ModelProviderType.local,
              model: 'qwen2.5:7b',
              baseUrl: 'http://127.0.0.1:11434/v1',
            ),
          ),
          true,
        );
        expect(s.canAsk, true);
        expect(s.hasKey, false);
        expect(s.view['service']['kind'], 'local');
        expect(s.view['service']['localModel'], true);
        await s.send('create', text: '夏禾', grade: 7);
        await s.send('consent');
        s.addListener(() {
          final d = s.delivery;
          if (d != null) s.acknowledge(d);
        });
        final localTurn = s.send('ask', text: '为什么月光也能照出影子？');
        await wire.started.future.timeout(const Duration(seconds: 4));
        wire.result.complete((
          status: 200,
          body:
              'data: {"id":"local-1","model":"qwen2.5:7b","choices":[{"index":0,"delta":{"content":"物体挡住月光，就会形成影子。"},"finish_reason":"stop"}]}\n\ndata: [DONE]\n\n',
        ));
        expect(await localTurn, true);
        expect(s.view['cost']['calls'], 1);
        expect(s.view['cost']['pricing'], 'local-free');

        // Switching to Anthropic clears any prior key and exposes Anthropic metadata.
        expect(
          await s.configure(
            online: true,
            service: const ServiceConfig(
              provider: ModelProviderType.anthropic,
              model: 'claude-haiku-4-5',
            ),
            key: 'sk-ant-api03-synthetic-key-123456',
          ),
          true,
        );
        expect(s.view['service']['kind'], 'anthropic');
        expect(s.view['service']['host'], 'api.anthropic.com');
        expect(s.view['profiles'][0]['name'], '夏禾');
      },
    );
  }, skip: !enabled);
}
