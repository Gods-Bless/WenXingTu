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
    'Inactive view blocks actions and switching students isolates private data',
    (t) async {
      const storage = MethodChannel('org.wenxingtu.mobile/storage');
      final parent = Directory((await storage.invokeMethod<String>('root'))!);
      final temp = await parent.createTemp('profiles-');
      final session = Session(directory: () async => temp.path);
      Finder key(String name) => find.byKey(ValueKey(name));
      String draft() => t.widget<TextField>(key('question')).controller!.text;

      Future<void> settle() async {
        for (var i = 0; i < 140; i++) {
          await t.pump(const Duration(milliseconds: 90));
          if (!session.busy) {
            await t.pumpAndSettle();
            expect(session.error, isEmpty);
            return;
          }
        }
        fail('Local profile command timed out');
      }

      Future<void> tap(Finder finder) async {
        await t.ensureVisible(finder);
        await t.pumpAndSettle();
        expect(finder.hitTestable(), findsOneWidget);
        await t.tap(finder);
        await settle();
      }

      Future<void> create(String name) async {
        // A second profile pushes the form below the fold on smaller phones.
        for (final id in ['nickname', 'create']) {
          await t.scrollUntilVisible(
            key(id),
            160,
            scrollable: find.byType(Scrollable).first,
          );
          await t.pumpAndSettle();
          if (id == 'nickname') {
            await t.enterText(key(id), name);
            FocusManager.instance.primaryFocus?.unfocus();
            await t.pumpAndSettle();
          }
        }
        await tap(key('create'));
        expect(session.view['profile']['name'], name);
        expect(session.view['recording'], isFalse);
        expect(session.view['turns'], isEmpty);
        expect(draft(), isEmpty);
      }

      try {
        await t.pumpWidget(WenXingTu(session: session));
        await settle();
        expect(session.view['mode'], 'offline');
        await create('小禾');
        await tap(key('nav-settings'));
        await tap(key('record'));
        await tap(find.text('从新会话开始记录'));
        final question = session.view['examples'][4] as String;
        await t.enterText(key('question'), question);
        await tap(key('send'));
        expect(session.view['turns'], hasLength(1));
        final calls = session.view['cost']['calls'];
        const unsent = '如果只移动顶点，面积会变吗？';
        await t.enterText(key('question'), unsent);
        FocusManager.instance.primaryFocus?.unfocus();
        await t.pumpAndSettle();
        expect(key('switch-profile').hitTestable(), findsOneWidget);

        // Dispatch Flutter lifecycle events. Native task-switcher snapshots
        // still require a separate system-level exercise.
        try {
          t.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
          await t.pump();
          expect(find.byIcon(Icons.auto_awesome), findsOneWidget);
          expect(key('switch-profile').hitTestable(), findsNothing);
          expect(await session.send('profiles'), isFalse);
        } finally {
          t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
          await t.pumpAndSettle();
        }
        expect(find.byIcon(Icons.auto_awesome), findsNothing);
        expect(draft(), unsent);
        await tap(key('switch-profile'));
        await tap(find.text('取消'));
        expect(draft(), unsent);
        expect(session.view['cost']['calls'], calls);
        await tap(key('switch-profile'));
        await tap(find.text('切换档案'));
        expect(session.view['profile'], isNull);

        await create('小溪');
        expect(find.text(unsent, skipOffstage: false), findsNothing);
        await tap(key('nav-map'));
        expect(session.view['graph'], isEmpty);
        await tap(key('nav-history'));
        expect(session.view['count'], 0);
        expect(session.view['history'], isEmpty);

        await session.restart();
        await settle();
        final first = (session.view['profiles'] as List).singleWhere(
          (profile) => profile['name'] == '小禾',
        );
        await tap(key('profile-${first['id']}'));
        expect(draft(), isEmpty);
        expect(session.view['recording'], isFalse);
        await tap(key('nav-history'));
        expect(session.view['count'], 1);
        expect(session.view['history'].single['question'], question);
        await tap(key('nav-map'));
        expect(session.view['graph'], isNotEmpty);
      } finally {
        await t.pumpWidget(const SizedBox.shrink());
        await session.shutdown();
        await temp.delete(recursive: true);
      }
    },
  );
}
