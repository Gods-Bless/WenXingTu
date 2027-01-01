// Paid simulator exercise. The runner supplies synthetic cases and one
// credential over a private FIFO at runtime. Never pass a key to --dart-define.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wenxingtu_mobile/main.dart';
import 'package:wenxingtu_mobile/session.dart';
import 'package:wenxingtu_mobile/transport.dart';

final class Meter implements Transfer {
  Meter(this.statuses, this.started, this.questions, this.contextRows);
  final List<String> questions;
  final List<List<int>> contextRows;
  final VoidCallback started;
  final List<int> statuses;
  final _client = DeepSeekTransfer();
  @override
  void cancel() => _client.cancel();
  @override
  Future<Response> post(String body, String key) async {
    // Report only indices of synthetic questions seen on the wire. Never
    // export the request body, instructions or provider credentials.
    final messages = jsonDecode(body)['messages'] as List;
    final sent = messages
        .where((m) => m['role'] == 'user')
        .map((m) => m['content'])
        .toSet();
    contextRows.add([
      for (var i = 0; i < questions.length; i++)
        if (sent.contains(questions[i])) i + 1,
    ]);
    started();
    final answer = await _client.post(body, key);
    statuses.add(answer.status);
    return answer;
  }
}

void main() {
  const run = String.fromEnvironment('WXT_DEVICE_EVAL');
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testWidgets(
    'iPhone synthetic teaching review',
    (t) async {
      const storage = MethodChannel('org.wenxingtu.mobile/storage');
      final parent = Directory((await storage.invokeMethod<String>('root'))!);
      final dir = Directory('${parent.path}/qa-$run')..createSync();
      File file(String suffix) => File('${dir.path}/$suffix');
      final codes = <int>[];
      var starts = 0;
      final history = <String>[];
      final contexts = <List<int>>[];
      final s = Session(
        directory: () async => dir.path,
        transfer: () => Meter(codes, () => starts++, history, contexts),
      );
      Finder k(String name) => find.byKey(ValueKey(name));
      Future<void> pump() => t.pump(const Duration(milliseconds: 70));
      Future<void> waitFor(String name) async {
        for (var i = 0; i < 600; i++) {
          if (file(name).existsSync()) return;
          await pump();
        }
        fail('Missing test runner handshake');
      }

      Future<void> settle() async {
        for (var i = 0; i < 1850; i++) {
          await pump();
          if (!s.busy) {
            await t.pumpAndSettle();
            expect(s.error, isEmpty);
            return;
          }
        }
        fail('Timeout waiting for review');
      }

      Future<void> tap(Finder f) async {
        await t.ensureVisible(f);
        await t.pumpAndSettle();
        expect(f.hitTestable(), findsOneWidget);
        await t.tap(f);
        await settle();
      }

      Future<void> capture(String label) async {
        file('snap').writeAsStringSync(label);
        for (var i = 0; i < 40 && file('snap').existsSync(); i++) {
          await pump();
        }
      }

      try {
        file('ready').writeAsStringSync('ready');
        await waitFor('cases');
        final cases = jsonDecode(file('cases').readAsStringSync()) as List;
        final secret = (await file(
          'pipe',
        ).openRead().transform(utf8.decoder).join()).trim();
        if (!validKey(secret)) fail('Invalid credential');
        await t.pumpWidget(WenXingTu(session: s));
        await settle();
        expect(
          await s.configure(
            online: true,
            key: secret,
            maxRequests: 56,
            budgetFen: 80,
          ),
          isTrue,
        );
        await settle();
        var index = 0;
        for (final group in cases) {
          final id = group['id'] as String;
          final grade = group['grade'] as int;
          if (index > 0) {
            await s.send('profiles');
            await settle();
          }
          await s.send(
            'create',
            text: '小${String.fromCharCode(65 + index++)}',
            grade: grade,
          );
          await settle();
          expect(s.view['profile']?['grade'], grade);
          expect(s.view['consent'], false);
          await tap(k('consent'));
          expect(s.view['consent'], true);
          history.clear();
          final questions = group['questions'] as List;
          final interactive = group['dialogue'] == true;
          for (var j = 0; j < questions.length; j++) {
            final tag = '$id-${j + 1}';
            final next = file('next-$tag');
            if (interactive) {
              file('waiting-$tag').writeAsStringSync('ready');
              for (var tries = 0; !next.existsSync() && tries < 3000; tries++) {
                await pump();
              }
              if (!next.existsSync()) fail('Dialogue timed out');
            }
            final q = interactive
                ? next.readAsStringSync()
                : questions[j] as String;
            final prior = s.view['turns'] as List;
            final before = prior.length;
            final lastNumber = prior.lastOrNull?['number'];
            final requestIndex = contexts.length;
            history.add(q);
            final prevCodes = codes.length;
            final quote = j == 1 ? group['quote'] : null;
            if (quote != null &&
                before > 0 &&
                s.view['turns'].last['exploration'] != null) {
              final cost = s.view['cost']['calls'];
              if (quote == 'triangle') {
                await tap(find.text('试试移动顶点'));
                await tap(find.text('移到外侧'));
                await tap(find.text('减半到 2 格'));
              } else {
                await tap(find.text('试试逐步查找'));
                await tap(find.text('下一步'));
              }
              await capture('$tag-step');
              await tap(find.text('带着这一步问'));
              expect(s.view['cost']['calls'], cost);
            }
            await t.enterText(k('question'), q);
            await t.pumpAndSettle();
            final canHide = find
                .byTooltip('收起键盘')
                .hitTestable()
                .evaluate()
                .isNotEmpty;
            if (j == 0 && index == 1) {
              await capture('draft');
              if (canHide) {
                await tap(find.byTooltip('收起键盘'));
                expect(t.widget<TextField>(k('question')).controller!.text, q);
                expect(k('nav-settings').hitTestable(), findsOneWidget);
              }
            }
            final watch = Stopwatch()..start();
            expect(k('send').hitTestable(), findsOneWidget);
            await t.tap(k('send'));
            await t.pump();
            await t.pump(const Duration(milliseconds: 250));
            final waiting = s.busy && s.delivery == null;
            final visible = find.text(q).hitTestable().evaluate().isNotEmpty;
            if (j == 0 && index == 1) await capture('waiting');
            await settle();
            watch.stop();
            final turns = s.view['turns'] as List;
            final row = turns.isNotEmpty && turns.last['number'] != lastNumber
                ? turns.last
                : null;
            final topVisible = find.text(q).hitTestable().evaluate().isNotEmpty;
            final d = row?['diagram'];
            final record = jsonEncode({
              'tag': tag,
              'grade': grade,
              'q': q,
              'sent': contexts.skip(requestIndex).toList(),
              'window': turns.length,
              'number': row?['number'],
              'answer': row?['answer'],
              'guides': row?['guides'],
              'diagram': d,
              'reference': row?['reference'],
              'notice': s.view['notice'],
              'cost': s.view['cost'],
              'ms': watch.elapsedMilliseconds,
              'http': codes.skip(prevCodes).toList(),
              'pending': waiting,
              'questionVisible': visible,
              'topVisible': topVisible,
              'hide': canHide,
            });
            if (record.contains(secret)) fail('Credential in output');
            file('answers').writeAsStringSync(
              '$record\n',
              mode: FileMode.append,
              flush: true,
            );
            print(
              'Reviewed $tag status=${codes.skip(prevCodes).toList()} diagram=${d?["id"]} chars=${row?["answer"]?.length}',
            );
            if (j == 0 ||
                row?['reference'] != null ||
                (interactive &&
                    (j == questions.length - 1 ||
                        (j + 1) % 5 == 0 ||
                        row == null ||
                        j == 20)))
              await capture('$tag-reply');
            if (d != null && find.text('看图解 ↓').evaluate().isNotEmpty) {
              await tap(find.text('看图解 ↓').last);
              await capture('$tag-figure');
            }
            if ((!interactive && row == null) ||
                codes.contains(401) ||
                codes.contains(402))
              break;
          }
          if (codes.contains(401) || codes.contains(402)) break;
          // Opt-in extra request. It can be billed even when the app discards it.
          if (group['cancelProbe'] == true) {
            final before = starts;
            final count = (s.view['turns'] as List).length;
            const draft = '请再举一个例子，说明刚才的道理。';
            await t.enterText(k('question'), draft);
            await t.pumpAndSettle();
            await t.tap(k('send'));
            for (var i = 0; starts == before && i < 40; i++) {
              await pump();
            }
            expect(starts, before + 1);
            await t.tap(k('cancel'));
            await settle();
            expect((s.view['turns'] as List).length, count);
            expect(s.delivery, isNull);
            expect(t.widget<TextField>(k('question')).controller!.text, draft);
            expect(k('send').hitTestable(), findsOneWidget);
            expect(find.textContaining('/usage'), findsNothing);
            await capture('$id-stopped');
            expect(starts, before + 1);
          }
        }
        file('done').writeAsStringSync('ok');
        await waitFor('saved');
      } finally {
        await t.pumpWidget(const SizedBox.shrink());
        await s.shutdown();
        if (dir.existsSync()) await dir.delete(recursive: true);
      }
    },
    skip: !Platform.isIOS || !RegExp(r'^[a-f0-9]{24}$').hasMatch(run),
    timeout: const Timeout(Duration(minutes: 22)),
  );
}
