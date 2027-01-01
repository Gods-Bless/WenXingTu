// The normal widget suite needs no binary. Set WXT_TEST_LIB to an absolute
// path to the desktop build of wxt_mobile to exercise the real Rust host.
// No credential, connection or existing student directory is used.
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wenxingtu_mobile/session.dart';
import 'package:wenxingtu_mobile/ui/chart.dart';
import 'package:wenxingtu_mobile/ui/design.dart';
import 'package:wenxingtu_mobile/ui/home.dart';

void main() {
  testWidgets(
    'Full offline mobile journey through SQLite, Rust and the actual widgets',
    (t) async {
      final root = Directory.systemTemp.createTempSync('wxt-flutter-');
      final session = Session(directory: () async => root.path);
      Future<void> settle() async {
        // Pump widget animation time but also let real host messages arrive.
        for (var i = 0; i < 250; i++) {
          await t.pump(const Duration(milliseconds: 55));
          if (!session.busy) {
            await t.pumpAndSettle();
            expect(session.error, isEmpty);
            return;
          }
          await t.runAsync(() async {
            await Future<void>.delayed(const Duration(milliseconds: 5));
          });
        }
        fail('Local host did not complete');
      }

      Finder key(String name) => find.byKey(ValueKey(name));
      Future<void> tap(Finder f) async {
        await t.ensureVisible(f);
        await t.pumpAndSettle();
        await t.tap(f);
        await settle();
      }

      Future<void> ask(String q) async {
        await t.enterText(key('question'), q);
        await tap(key('send'));
      }

      t.view.physicalSize = const Size(390, 844);
      t.view.devicePixelRatio = 1;
      t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      try {
        await t.runAsync(() async {
          await session.restart();
        });
        expect(session.view['mode'], 'offline');
        await t.pumpWidget(
          MaterialApp(
            theme: appTheme(),
            home: Home(session: session),
          ),
        );
        await t.pumpAndSettle();
        await t.enterText(key('nickname'), '小禾');
        await tap(key('create'));
        expect(session.view['profile']['grade'], 6);
        await tap(key('nav-settings'));
        await tap(key('record'));
        await tap(find.text('从新会话开始记录'));
        expect(session.view['recording'], true);
        await tap(key('example-4'));
        await tap(key('send'));
        final first = rows(session.view['turns']).single;
        expect(first['diagram']['id'], 'triangle');
        expect(find.byType(Chart), findsOneWidget);
        final calls = session.view['cost']['calls'];
        await tap(find.text('试试移动顶点'));
        await tap(find.text('移到外侧'));
        await tap(find.text('减半到 2 格'));
        await tap(find.text('带着这一步问'));
        expect(session.view['cost']['calls'], calls);
        await ask('和最初相比，面积变了吗？');
        final response = rows(session.view['turns']).last;
        expect(response['reference']['state'], 't8-2');
        expect(response['answer'], contains('平方格'));
        await tap(find.text('回看这一步'));
        expect(find.byType(Chart), findsAtLeastNWidgets(2));
        final samples = session.view['examples'] as List;
        await ask(samples[5]);
        await tap(find.text('试试逐步查找'));
        await tap(find.text('下一步'));
        expect(find.text('已比较 1 次'), findsOneWidget);
        await tap(find.text('上一步'));
        expect(find.text('尚未比较'), findsOneWidget);
        await ask(samples[6]);
        expect(rows(session.view['turns']).last['diagram']['id'], 'dissolve');
        await tap(key('fork'));
        await ask(samples[3]);
        expect(session.view['depth'], 1);
        await tap(key('back'));
        expect(session.view['depth'], 0);
        for (final q in samples.take(3)) {
          await ask(q);
        }
        await tap(key('nav-map'));
        expect(rows(session.view['graph']), isNotEmpty);
        await tap(key('nav-history'));
        final records = rows(session.view['history']);
        expect(records.length, greaterThan(3));
        final id = records.first['id'];
        await tap(key('record-$id'));
        await tap(key('preview'));
        expect(session.view['deleting'], isList);
        await tap(key('delete'));
        expect(session.view['count'], records.length - 1);
        expect(session.view['recording'], false);
        await t.pumpWidget(const SizedBox.shrink());
      } finally {
        await t.runAsync(() async {
          await session.shutdown();
        });
        root.deleteSync(recursive: true);
      }
    },
    skip: !Platform.environment.containsKey('WXT_TEST_LIB'),
  );
}
