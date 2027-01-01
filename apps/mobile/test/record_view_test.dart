import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wenxingtu_mobile/ui/design.dart';
import 'package:wenxingtu_mobile/ui/records.dart';

void main() {
  for (final (action, confirm) in [
    ('resumePreview', 'resume'),
    ('preview', 'delete'),
  ]) {
    testWidgets('Long answer opens $action with visible confirmation', (
      t,
    ) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(375, 667);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      final detail = {
        'id': 17,
        'revision': 1,
        'question': '为什么会下雨？',
        'answer': '水蒸气冷却后凝结成小水滴。' * 65,
      };
      final operations = <String>[];
      await t.pumpWidget(
        MaterialApp(
          theme: appTheme(),
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, update) => RecordDetail(
                {
                  'detail': detail,
                  'mode': 'live',
                  'consent': true,
                  if (operations.lastOrNull == 'preview') 'deleting': ['凝结'],
                  if (operations.lastOrNull == 'resumePreview')
                    'resuming': [detail],
                },
                (op, {text = '', id = 0, grade = 0}) {
                  expect(id, 17);
                  update(() => operations.add(op));
                },
                key: const ValueKey(17),
              ),
            ),
          ),
        ),
      );
      final button = find.byKey(ValueKey(action));
      await t.scrollUntilVisible(
        button,
        380,
        scrollable: find.byType(Scrollable).first,
      );
      await t.pumpAndSettle();
      await t.tap(button);
      await t.pumpAndSettle();
      expect(operations, [action]);
      // A student should see the new panel without scrolling back up.
      expect(find.byKey(ValueKey(confirm)).hitTestable(), findsOneWidget);
      expect(find.text('取消').hitTestable(), findsOneWidget);
      await t.tap(find.text('取消'));
      await t.pumpAndSettle();
      expect(operations, [action, 'detail']);
    });
  }
}
