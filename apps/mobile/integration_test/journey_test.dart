import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wenxingtu_mobile/main.dart';
import 'package:wenxingtu_mobile/session.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testWidgets(
    'Private storage, verified step, history after reopen and deletion',
    (t) async {
      const channel = MethodChannel('org.wenxingtu.mobile/storage');
      final path = await channel.invokeMethod<String>('root');
      expect(path, isNotNull);
      final parent = Directory(path!);
      expect(parent.isAbsolute, true);
      expect(await parent.exists(), true);
      final temp = await parent.createTemp('smoke-');
      final s = Session(directory: () async => temp.path);
      Future<void> settle() async {
        for (var i = 0; i < 140; i++) {
          await t.pump(const Duration(milliseconds: 90));
          if (!s.busy) {
            await t.pumpAndSettle();
            expect(s.error, isEmpty);
            return;
          }
        }
        fail('A mobile command timed out');
      }

      Finder key(String name) => find.byKey(ValueKey(name));
      Future<void> tap(Finder f) async {
        await t.ensureVisible(f);
        await t.pumpAndSettle();
        await t.tap(f);
        await settle();
      }

      try {
        await t.pumpWidget(WenXingTu(session: s));
        await settle();
        expect(s.view['mode'], 'offline');
        await t.enterText(key('nickname'), '小沐');
        await t.pumpAndSettle();
        expect(key('create'), findsOneWidget);
        await tap(key('create'));
        await tap(key('nav-settings'));
        await tap(key('record'));
        await tap(find.text('从新会话开始记录'));
        await tap(key('example-4'));
        await tap(key('send'));
        expect(s.view['turns'].last['diagram']['id'], 'triangle');
        final before = s.view['cost']['calls'];
        await tap(find.text('试试移动顶点'));
        await tap(find.text('移到外侧'));
        await tap(find.text('减半到 2 格'));
        await tap(find.text('带着这一步问'));
        expect(s.view['cost']['calls'], before);
        await t.enterText(key('question'), '比原来差多少平方格？');
        await tap(key('send'));
        expect(s.view['turns'].last['reference']['state'], 't8-2');
        expect(s.view['turns'].last['answer'], contains('平方格'));
        await tap(key('nav-map'));
        expect(s.view['graph'], isNotEmpty);
        await s.restart();
        await settle();
        await tap(key('profile-1'));
        await tap(key('nav-history'));
        expect(s.view['count'], 2);
        final id = s.view['history'].first['id'];
        await tap(key('record-$id'));
        await tap(key('preview'));
        await tap(key('delete'));
        expect(s.view['count'], 1);
        await s.restart();
        await settle();
        await tap(key('profile-1'));
        await tap(key('nav-history'));
        expect(s.view['count'], 1);
        expect(s.view['history'].first['id'], isNot(id));
      } finally {
        await t.pumpWidget(const SizedBox.shrink());
        await s.shutdown();
        await temp.delete(recursive: true);
      }
    },
  );
}
