import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wenxingtu_mobile/session.dart';
import 'package:wenxingtu_mobile/transport.dart' show ServiceConfig;
import 'package:wenxingtu_mobile/ui/chart.dart';
import 'package:wenxingtu_mobile/ui/design.dart';
import 'package:wenxingtu_mobile/ui/home.dart';
import 'package:wenxingtu_mobile/ui/lesson.dart';

const _spec = <String, dynamic>{
  'version': 1,
  'width': 360,
  'height': 180,
  'id': 'triangle',
  'level': 'core',
  'title': '看一看三角形',
  'caption': '垂直测量',
  'shapes': [
    {
      'kind': 'line',
      'from': [12, 20],
      'to': [32, 72],
      'stroke': 'teal',
      'arrow': true,
    },
    {
      'kind': 'polygon',
      'points': [
        [30, 140],
        [100, 32],
        [200, 140],
      ],
      'stroke': 'blue',
      'fill': 'sky',
    },
    {
      'kind': 'text',
      'at': [122, 155],
      'fill': 'teal',
      'size': 16,
      'label': '底',
    },
    {
      'kind': 'circle',
      'center': [100, 32],
      'radius': 4,
      'fill': 'gold',
      'stroke': 'none',
    },
    {
      'kind': 'rect',
      'at': [90, 55],
      'width': 12,
      'height': 12,
      'fill': 'mint',
      'stroke': 'teal',
    },
  ],
};

Data _geometry() => {
  'number': 1,
  'question': '怎样算面积？',
  'answer': '先找底和高。',
  'diagram': _spec,
  'explorationId': 7,
  'exploration': {
    'version': 1,
    'topic': 'triangle',
    'level': 'core',
    'summary': '没有标数字的三角形',
    'states': [
      for (final x in [3, 5, 8])
        for (final h in [4, 2])
          {
            'id': 't$x-$h',
            'x': x,
            'h': h,
            'area': 3 * h,
            'label': '底不变',
            'summary': '示例 $x · $h',
          },
    ],
  },
};

Data _view() => {
  'profile': {'name': '小禾', 'grade': 6},
  'turns': <Data>[],
  'mode': 'offline',
  'consent': false,
  'prefs': {'extend': true, 'links': true, 'brief': false, 'team': 'joint'},
  'examples': List<String>.generate(7, (i) => '问题 $i'),
  'depth': 0,
  'readingRevision': 1,
  'page': 'ask',
  'pictures': 'auto',
  'cost': {'calls': 0, 'remaining': 60, 'reserved': 0, 'pending': 0},
  'history': [
    {'id': 1, 'question': '为什么？'},
  ],
  'count': 1,
  'recording': false,
};

class _Session extends ChangeNotifier implements Session {
  _Session(this.view);
  @override
  Data view;
  @override
  bool busy = false;
  @override
  bool online = false;
  @override
  bool hasKey = false;
  @override
  ServiceConfig service = const ServiceConfig.deepseek();
  @override
  bool get canAsk => !online || !service.provider.requiresKey || hasKey;
  @override
  String error = '';
  @override
  Data? delivery;
  final requests = <Data>[];
  int acknowledgements = 0;
  final _confirmed = Completer<void>();
  Completer<void>? delay;
  Data? configured;
  Data? parent;
  @override
  Future<bool> configure({
    required bool online,
    ServiceConfig? service,
    String? key,
    int? maxRequests,
    int? budgetFen,
  }) async {
    configured = {
      'online': online,
      'count': maxRequests,
      'budget': budgetFen,
      if (service != null) 'provider': service.provider.id,
      if (service != null) 'model': service.effectiveModel,
    };
    return true;
  }

  void emit(Data next) {
    view = next;
    notifyListeners();
  }

  @override
  void acknowledge(Data shown) {
    expect(shown, same(delivery));
    acknowledgements++;
    if (!_confirmed.isCompleted) _confirmed.complete();
  }

  @override
  Future<bool> send(
    String op, {
    String text = '',
    int id = 0,
    int grade = 0,
    Data? reference,
  }) async {
    requests.add({
      'op': op,
      'text': text,
      'id': id,
      'grade': grade,
      'reference': reference,
    });
    switch (op) {
      case 'create':
        emit(_view());
      case 'page':
        emit({...view, 'page': text});
      case 'detour':
      case 'open':
        parent = view;
        emit({
          ...view,
          'page': 'ask',
          'depth': 1,
          'offer': null,
          'detour': null,
          'turns': [
            {'number': 1, 'question': '支线问题', 'answer': '支线回复'},
          ],
        });
      case 'back':
        emit({...parent!, 'page': 'ask'});
      case 'ask':
        busy = true;
        if (delay != null) {
          notifyListeners();
          await delay!.future;
        }
        delivery = {
          'answer': '已准备好。',
          'guides': ['数学'],
        };
        notifyListeners();
        await _confirmed.future;
        delivery = null;
        busy = false;
        final previous = rows(view['turns']);
        emit({
          ...view,
          'turns': [
            ...previous.skip(previous.length == 20 ? 1 : 0),
            {
              'number': (previous.lastOrNull?['number'] ?? 0) + 1,
              'question': text,
              'answer': '已准备好。',
            },
          ],
        });
      case 'detail':
        emit({
          ...view,
          'detail': {
            'id': id,
            'question': '为什么？',
            'answer': '这是说明',
            'revision': 1,
          },
        });
      case 'preview':
        emit({
          ...view,
          'deleting': ['散射'],
        });
      case 'delete':
        emit({
          ..._view(),
          'page': 'history',
          'history': [],
          'count': 0,
          'readingRevision': 2,
        });
      case 'consent':
        emit({...view, 'consent': true});
      case 'clear':
        emit({..._view(), 'readingRevision': 2});
    }
    return true;
  }

  @override
  Future<void> restart() async {}
  @override
  Future<void> cancel() async {}
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

Finder _key(String name) => find.byKey(ValueKey(name));
Future<void> _tap(WidgetTester t, Finder f) async {
  await t.ensureVisible(f);
  await t.pumpAndSettle();
  await t.tap(f);
  await t.pumpAndSettle();
}

Future<void> _start(
  WidgetTester t,
  _Session s, {
  double width = 390,
  double height = 844,
}) async {
  t.view.physicalSize = Size(width, height);
  t.view.devicePixelRatio = 1;
  t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  addTearDown(t.view.resetPhysicalSize);
  addTearDown(t.view.resetDevicePixelRatio);
  await t.pumpWidget(
    MaterialApp(
      theme: appTheme(),
      home: Home(session: s),
    ),
  );
  await t.pumpAndSettle();
}

void main() {
  testWidgets('The cancellation notice points to mobile usage', (t) async {
    await _start(
      t,
      _Session({..._view(), 'notice': '已取消。已发送的请求仍可能计费，可稍后查看 /usage。'}),
    );
    expect(find.textContaining('/usage'), findsNothing);
    expect(find.textContaining('「设置」里的用量与费用估算'), findsOneWidget);
  });

  testWidgets(
    'Dismissing the keyboard preserves the draft and sending keeps the question in view',
    (t) async {
      final s = _Session({
        ..._view(),
        'turns': [
          {'number': 1, 'question': '上个问题', 'answer': '旧回答。' * 400},
        ],
      })..delay = Completer<void>();
      await _start(t, s, width: 320, height: 640);
      const text = '这次换个条件呢？';
      await t.enterText(_key('question'), text);
      t.view.viewInsets = const FakeViewPadding(bottom: 260);
      addTearDown(t.view.resetViewInsets);
      await t.pumpAndSettle();
      await t.tap(find.byTooltip('收起键盘'));
      t.view.resetViewInsets();
      await t.pumpAndSettle();
      expect(
        t.widget<TextField>(_key('question')).focusNode!.hasFocus,
        isFalse,
      );
      expect(t.widget<TextField>(_key('question')).controller!.text, text);
      await t.tap(_key('send'));
      await t.pump();
      await t.pump();
      await t.pump(const Duration(milliseconds: 250));
      expect(find.text(text).hitTestable(), findsOneWidget);
      expect(_key('cancel').hitTestable(), findsOneWidget);
      expect(find.text('上个问题'), findsOneWidget);
      s.delay!.complete();
      await t.pumpAndSettle();
      expect(find.text(text), findsOneWidget);
      expect(find.text('已准备好。'), findsOneWidget);
    },
  );

  for (final covered in [true, false]) {
    testWidgets(
      'Delivery waits for ${covered ? "dialog dismissal" : "foreground"}',
      (t) async {
        final s = _Session(_view())..delay = Completer<void>();
        await _start(t, s);
        await t.enterText(_key('question'), '还有其他原因吗？');
        await t.pump();
        await t.tap(_key('send'));
        await t.pump();
        if (covered) {
          unawaited(
            showDialog<void>(
              context: t.element(find.byType(Home)),
              builder: (_) => const AlertDialog(title: Text('稍后查看')),
            ),
          );
          await t.pump();
          await t.pump(const Duration(milliseconds: 300));
        } else {
          t.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
        }
        s.delay!.complete();
        await t.pump();
        await t.pump();
        expect(s.acknowledgements, 0);
        expect(s.delivery, isNotNull);
        if (covered) {
          Navigator.of(t.element(find.byType(AlertDialog))).pop();
        } else {
          t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        }
        await t.pumpAndSettle();
        expect(s.acknowledgements, 1);
        expect(find.text('已准备好。'), findsOneWidget);
      },
    );
  }

  testWidgets(
    'A lookup can be submitted from a numeric keyboard with no Enter key',
    (t) async {
      final s = _Session(_view());
      await _start(t, s, width: 320, height: 568);
      await _tap(t, _key('nav-history'));
      await t.enterText(_key('lookup'), '0');
      await t.pump();
      expect(t.widget<TextButton>(_key('lookup-submit')).onPressed, isNull);
      await t.enterText(_key('lookup'), '17');
      await _tap(t, _key('lookup-submit'));
      expect(s.requests.last['op'], 'detail');
      expect(s.requests.last['id'], 17);
    },
  );

  for (final map in [false, true]) {
    testWidgets(
      'Preserve main draft, quote and diagram across a ${map ? "map" : "question"} branch',
      (t) async {
        final s = _Session({
          ..._view(),
          'turns': [_geometry()],
          'graph': [
            {
              'key': 'side',
              'name': '边',
              'summary': '已接触',
              'relation': false,
              'traces': [],
              'total': 0,
            },
          ],
          if (map)
            'offer': {'title': '换一种想法', 'why': '边和高的关系', 'sources': []}
          else
            'detour': '为什么？',
        });
        await _start(t, s);
        await _tap(t, find.text('试试移动顶点'));
        await _tap(t, find.text('移到外侧'));
        await _tap(t, find.text('带着这一步问'));
        await t.enterText(_key('question'), '还可以再移吗？');
        if (map) await _tap(t, _key('nav-map'));
        await _tap(t, find.text(map ? '听听看' : '进入支线'));
        expect(t.widget<TextField>(_key('question')).controller!.text, isEmpty);
        await t.enterText(_key('question'), '支线草稿');
        await _tap(t, _key('back'));
        expect(find.text('离开支线？'), findsOneWidget);
        await _tap(t, find.text('返回上一级'));
        expect(
          t.widget<TextField>(_key('question')).controller!.text,
          '还可以再移吗？',
        );
        expect(t.widget<Chart>(find.byType(Chart)).step!['x'], 8);
        await _tap(t, _key('send'));
        expect(s.requests.last['reference'], {'source': 7, 'state': 't8-4'});
      },
    );
  }

  for (final offset in [0, 14]) {
    testWidgets('Keep a diagram in place when answer ${offset + 7} arrives', (
      t,
    ) async {
      final s = _Session({
        ..._view(),
        'turns': [
          for (int i = 1; i <= offset; i++)
            {'number': i, 'question': '原问题 $i', 'answer': '不同长度。' * i},
          {..._geometry(), 'number': offset + 1},
          for (int i = 2; i <= 6; i++)
            {'number': offset + i, 'question': '问题 $i', 'answer': '这是回答。' * 30},
        ],
      })..delay = Completer<void>();
      await _start(t, s);
      await t.enterText(_key('question'), '还有别的原因吗？');
      await t.pump();
      await t.tap(_key('send'));
      await t.pump();
      expect(_key('cancel'), findsOneWidget);
      final move = find.text('试试移动顶点');
      await t.ensureVisible(move);
      await t.pump();
      await t.tap(move);
      await t.pump();
      await t.pump();
      await t.pump(const Duration(milliseconds: 300));
      await t.pump();
      final control = find.text('移到外侧');
      await t.tap(control);
      await t.pump();
      expect(t.widget<Chart>(find.byType(Chart)).step!['x'], 8);
      final y = t.getTopLeft(control).dy;
      expect(s.acknowledgements, 0);
      s.delay!.complete();
      await t.pumpAndSettle();
      expect(s.acknowledgements, 1);
      expect(find.text('有新回答 ↓'), findsOneWidget);
      expect(t.getTopLeft(control).dy, closeTo(y, 1));
      await _tap(t, find.text('有新回答 ↓'));
      expect(t.getTopLeft(find.text('还有别的原因吗？')).dy, lessThan(700));
    });
  }

  testWidgets(
    'The bounded reading window drops the old question and follows a new one',
    (t) async {
      Data row(int n) => {
        'number': n,
        'question': '问题第$n轮',
        'answer': '这是回答。' * 15,
      };
      final s = _Session({
        ..._view(),
        'turns': [for (var i = 1; i <= 20; i++) row(i)],
      });
      await _start(t, s, width: 320, height: 568);
      s.emit({
        ...s.view,
        'turns': [for (var i = 2; i <= 21; i++) row(i)],
      });
      await t.pumpAndSettle();
      expect(find.text('问题第1轮'), findsNothing);
      expect(find.text('问题第2轮'), findsOneWidget);
      expect(t.getTopLeft(find.text('问题第21轮')).dy, lessThan(350));
      expect(find.text('问题目录 · 2–21'), findsOneWidget);
      Finder entry(int n) => find.widgetWithText(ListTile, '问题第$n轮');
      await _tap(t, _key('directory'));
      expect(
        find.descendant(of: entry(2), matching: find.text('02')),
        findsOneWidget,
      );
      await _tap(t, entry(2));
      expect(t.getTopLeft(find.text('问题第2轮')).dy, lessThan(350));

      await _tap(t, _key('directory'));
      await t.dragUntilVisible(
        entry(21),
        find.byType(ListView).last,
        const Offset(0, -180),
      );
      expect(
        find.descendant(of: entry(21), matching: find.text('21')),
        findsOneWidget,
      );
      await _tap(t, entry(21));
      expect(find.text('问题第21轮').hitTestable(), findsOneWidget);
    },
  );

  testWidgets(
    'Changing tabs preserves unfinished work, new session clears it',
    (t) async {
      final s = _Session({
        ..._view(),
        'turns': [_geometry()],
      });
      await _start(t, s, width: 320, height: 568);
      await t.enterText(_key('question'), '我想再想一想');
      await _tap(t, _key('nav-map'));
      await _tap(t, _key('nav-ask'));
      expect(t.widget<TextField>(_key('question')).controller!.text, '我想再想一想');
      await _tap(t, find.byTooltip('新对话'));
      await _tap(t, find.text('新对话'));
      expect(t.widget<TextField>(_key('question')).controller!.text, isEmpty);
    },
  );

  for (final size in [const Size(375, 667), const Size(402, 874)]) {
    testWidgets('Nickname and create action survive the keyboard at $size', (
      t,
    ) async {
      final s = _Session({'mode': 'offline', 'profiles': []});
      await _start(t, s, width: size.width, height: size.height);
      addTearDown(t.view.resetViewInsets);
      await t.enterText(_key('nickname'), '小禾');
      for (final height in [80.0, 215.0, 328.0]) {
        t.view.viewInsets = FakeViewPadding(bottom: height);
        await t.pump(const Duration(milliseconds: 65));
        expect(_key('create'), findsOneWidget);
      }
      await t.pumpAndSettle();
      // Deliberately skip ensureVisible to catch a covered action.
      expect(_key('nickname').hitTestable(), findsOneWidget);
      expect(_key('create').hitTestable(), findsOneWidget);
      await t.tap(_key('create'));
      await t.pumpAndSettle();
      expect(s.requests.single['text'], '小禾');
    });
  }

  testWidgets(
    'Small screens and landscape keyboards leave send and draft usable',
    (t) async {
      final s = _Session({
        ..._view(),
        'turns': [_geometry()],
      });
      await _start(t, s, width: 320, height: 568);
      await _tap(t, find.text('引用这张图'));
      await t.enterText(_key('question'), '这一条边指什么？');
      addTearDown(t.view.resetViewInsets);
      for (final (w, h, k) in [
        (320.0, 568.0, 248.0),
        (667.0, 375.0, 250.0),
        (430.0, 932.0, 380.0),
      ]) {
        t.view.physicalSize = Size(w, h);
        t.view.viewInsets = FakeViewPadding(bottom: k);
        await t.pumpAndSettle();
        expect(t.getBottomRight(_key('send')).dy, lessThanOrEqualTo(h - k));
        expect(t.getTopLeft(_key('question')).dy, greaterThanOrEqualTo(0));
        expect(t.getSize(_key('reader')).height, greaterThan(24));
        expect(s.requests, isEmpty);
      }
    },
  );

  testWidgets('Budget confirmation requires a complete valid pair', (t) async {
    final s = _Session({'mode': 'offline', 'profiles': []});
    await _start(t, s);
    await _tap(t, _key('service'));
    await _tap(t, find.text('累计用量上限'));
    await t.enterText(_key('max-requests'), '1001');
    await _tap(t, _key('configure'));
    expect(s.configured, isNull);
    await t.enterText(_key('max-requests'), '12');
    await _tap(t, _key('configure'));
    expect(s.configured, isNull);
    await t.enterText(_key('budget-fen'), '15');
    await _tap(t, _key('configure'));
    expect(s.configured, {
      'online': true,
      'count': 12,
      'budget': 15,
      'provider': 'deepseek',
      'model': 'deepseek-flash',
    });
  });

  testWidgets('Service dialog switches providers and allows keyless local model', (
    t,
  ) async {
    final s = _Session({'mode': 'offline', 'profiles': []});
    await _start(t, s);
    await _tap(t, _key('service'));
    await _tap(t, _key('provider'));
    await _tap(t, find.text('本机模型（Ollama / LM Studio）').last);
    expect(_key('base-url'), findsOneWidget);
    await _tap(t, _key('configure'));
    expect(s.configured, {
      'online': true,
      'count': null,
      'budget': null,
      'provider': 'local',
      'model': 'qwen2.5:7b',
    });
  });
  testWidgets(
    'A sample fills the draft and only a displayed answer is acknowledged',
    (t) async {
      final s = _Session({'mode': 'offline', 'profiles': []});
      await _start(t, s);
      await t.enterText(_key('nickname'), '小禾');
      await _tap(t, _key('create'));
      expect(s.requests.single['grade'], 6);
      await _tap(t, _key('example-4'));
      expect(s.requests.length, 1);
      expect(t.widget<TextField>(_key('question')).controller!.text, '问题 4');
      await _tap(t, _key('send'));
      expect(s.acknowledgements, 1);
      expect(s.requests.last['text'], '问题 4');
      expect(find.text('已准备好。'), findsOneWidget);
      expect(t.widget<TextField>(_key('question')).controller!.text, isEmpty);
    },
  );

  testWidgets(
    'Only source and frozen step cross the boundary, never the local summary',
    (t) async {
      final s = _Session({
        ..._view(),
        'turns': [_geometry()],
      });
      await _start(t, s);
      await _tap(t, find.text('试试移动顶点'));
      await _tap(t, find.text('移到外侧'));
      await _tap(t, find.text('减半到 2 格'));
      expect(find.text('面积 6 平方格'), findsOneWidget);
      await _tap(t, find.text('带着这一步问'));
      await _tap(t, find.text('原高 4 格'));
      expect(s.requests, isEmpty);
      expect(find.text('更新引用'), findsOneWidget);
      await t.enterText(_key('question'), '和最初相比呢？');
      await _tap(t, _key('send'));
      expect(s.requests.single['reference'], {'source': 7, 'state': 't8-2'});
      expect(s.acknowledgements, 1);
    },
  );

  testWidgets(
    'Invalid references keep their draft and are cleared by picture opt-out',
    (t) async {
      final s = _Session({
        ..._view(),
        'turns': [_geometry()],
      });
      await _start(t, s);
      await _tap(t, find.text('引用这张图'));
      await t.enterText(_key('question'), '原图呢？');
      s.emit({...s.view, 'referenceRejected': true, 'notice': '请重新选择图解'});
      await t.pumpAndSettle();
      expect(find.text('移除'), findsOneWidget);
      s.emit({...s.view, 'pictures': 'off'});
      await t.pumpAndSettle();
      expect(find.text('移除'), findsNothing);
      expect(t.widget<TextField>(_key('question')).controller!.text, '原图呢？');
      expect(find.byType(Chart), findsNothing);
    },
  );

  testWidgets(
    'A live account with no key can inspect and delete its own history',
    (t) async {
      final s = _Session({..._view(), 'mode': 'live', 'examples': []})
        ..online = true;
      await _start(t, s, width: 320, height: 568);
      expect(_key('consent'), findsNothing);
      await _tap(t, _key('nav-history'));
      await _tap(t, _key('record-1'));
      await _tap(t, _key('preview'));
      expect(find.textContaining('散射'), findsOneWidget);
      expect(s.requests.last['op'], 'preview');
      await _tap(t, _key('delete'));
      expect(s.requests.last['op'], 'delete');
      expect(_key('record-1'), findsNothing);
    },
  );
  testWidgets('Consent gates live questions independently of saving', (
    t,
  ) async {
    final s =
        _Session({..._view(), 'mode': 'live', 'examples': [], 'model': 'test'})
          ..online = true
          ..hasKey = true;
    await _start(t, s, width: 320, height: 568);
    expect(_key('question'), findsNothing);
    expect(s.requests, isEmpty);
    await _tap(t, _key('consent'));
    expect(_key('question'), findsOneWidget);
    expect(s.requests.single['op'], 'consent');
  });
  testWidgets('Current and related knowledge open actual evidence', (t) async {
    final s = _Session({
      ..._view(),
      'page': 'map',
      'graph': [
        {
          'key': 'a',
          'relation': true,
          'members': [
            {'name': '光', 'role': '来源', 'key': 'b'},
          ],
          'name': '日落',
          'condition': '同一地点',
          'summary': '提到过',
          'traces': [
            {'id': 1, 'label': '主动提问'},
          ],
          'total': 1,
        },
        {
          'key': 'b',
          'relation': false,
          'name': '光',
          'condition': '晴天',
          'summary': '接触过',
          'traces': [
            {'id': 2, 'label': '有上文'},
            {'id': 2, 'label': '更正过'},
          ],
          'total': 1,
        },
      ],
    });
    await _start(t, s, width: 320, height: 568);
    await _tap(t, find.text('光').first);
    expect(s.requests.last['text'], 'b');
    expect(find.text('有上文 · 更正过'), findsOneWidget);
    await _tap(t, _key('trace-2'));
    expect(s.requests.last['id'], 2);
    expect(s.requests.last['op'], 'detail');
  });
  testWidgets('Manual drawing waits for a tap and search resets the target', (
    t,
  ) async {
    final search = {
      'number': 1,
      'question': '如何查找？',
      'answer': '先比较中间的数。',
      'explorationId': 5,
      'diagram': {..._spec, 'id': 'binary-search'},
      'exploration': {
        'version': 1,
        'level': 'core',
        'topic': 'binary-search',
        'summary': '七个升序数',
        'numbers': [2, 4, 6, 8, 10, 12, 14],
        'states': [
          for (final target in [10, 8])
            for (final step in [0, 1])
              {
                'id': 'b$target-$step',
                'summary': '目标 $target',
                'target': target,
                'step': step,
                'mid': step == 0 ? null : 3,
                'lo': step == 0
                    ? 0
                    : target == 8
                    ? 3
                    : 4,
                'hi': step == 1 && target == 8 ? 4 : 7,
                'result': step == 0
                    ? 'start'
                    : target == 8
                    ? 'found'
                    : 'right',
                'label': '次数 $step',
              },
        ],
      },
    };
    final s = _Session({
      ..._view(),
      'pictures': 'manual',
      'turns': [search],
    });
    await _start(t, s, width: 320, height: 568);
    expect(find.byType(Chart), findsNothing);
    await _tap(t, find.text('看图解 ↓'));
    await _tap(t, find.text('试试逐步查找'));
    await _tap(t, find.text('下一步'));
    expect(find.text('已比较 1 次'), findsOneWidget);
    await _tap(t, find.text('8'));
    expect(find.text('尚未比较'), findsOneWidget);
    await _tap(t, find.text('下一步'));
    expect(t.widget<Chart>(find.byType(Chart)).step!['result'], 'found');
    expect(s.requests, isEmpty);
  });

  testWidgets('Unknown diagram types safely retain the explanation', (t) async {
    expect(validDiagram({..._spec, 'version': 2}), isFalse);
    expect(
      validDiagram({
        ..._spec,
        'shapes': [
          {'kind': 'image', 'url': 'invalid'},
        ],
      }),
      isFalse,
    );
    final s = _Session({
      ..._view(),
      'turns': [
        {
          ..._geometry(),
          'exploration': {'version': 2},
        },
      ],
    });
    await _start(t, s);
    expect(find.byType(Lesson), findsOneWidget);
    expect(find.byType(Chart), findsOneWidget);
    expect(find.text('试试移动顶点'), findsNothing);
  });
}
