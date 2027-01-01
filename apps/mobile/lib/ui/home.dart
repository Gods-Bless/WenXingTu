import 'package:material_ui/material_ui.dart';

import '../session.dart';
import 'ask.dart';
import 'design.dart';
import 'knowledge.dart';
import 'profiles.dart';
import 'records.dart';
import 'settings.dart';

class Home extends StatefulWidget {
  const Home({super.key, required this.session});
  final Session session;
  @override
  State<Home> createState() => _HomeState();
}

class _HomeState extends State<Home> with WidgetsBindingObserver {
  static const _pages = ['ask', 'map', 'history', 'settings'];
  Session get session => widget.session;
  final _reader = GlobalKey<AskState>();
  String? _pending;
  Data? _scheduled;
  Data? _acknowledged;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed && mounted) setState(() {});
  }

  // Only confirm the exact reviewed body after it was mounted on screen.
  void _afterFrame(Data? delivery) {
    if (delivery == null) {
      _acknowledged = null;
      return;
    }
    if (identical(_scheduled, delivery) || identical(_acknowledged, delivery))
      return;
    _scheduled = delivery;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _scheduled = null;
      if (!mounted ||
          !identical(delivery, session.delivery) ||
          ModalRoute.of(context)?.isCurrent != true ||
          WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed)
        return;
      if (_reader.currentState?.hasDeliveredBody(delivery) != true) return;
      _acknowledged = delivery;
      session.acknowledge(delivery);
    });
  }

  void _run(String op, {String text = '', int id = 0, int grade = 0}) {
    _command(op, text: text, id: id, grade: grade);
  }

  Future<bool> _command(
    String op, {
    String text = '',
    int id = 0,
    int grade = 0,
    Data? reference,
  }) async {
    if (session.busy) return false;
    final v = session.view;
    final answering = const {'ask', 'branch', 'open', 'detour'}.contains(op);
    if (answering) {
      final title = switch (op) {
        'open' => field(v['offer']?['title']),
        'detour' => field(v['detour']),
        _ => text,
      };
      setState(() => _pending = title);
    }
    try {
      return await session.send(
        op,
        text: text,
        id: id,
        grade: grade,
        reference: reference,
      );
    } finally {
      if (mounted && answering) setState(() => _pending = null);
    }
  }

  Future<void> _switchProfile() async {
    if (session.busy) return;
    final ok = await confirm(
      context,
      '切换档案？',
      '当前会话和草稿会清空。临时问答无法找回，已保存的学习记录不受影响。',
      '切换档案',
    );
    if (mounted && ok) _run('profiles');
  }

  Widget _bar(Data v, String page) {
    final p = v['profile'];
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 5),
      child: Row(
        children: [
          const Orbit(size: 30),
          gap(9),
          Expanded(
            child: Text(switch (page) {
              'map' => '我的星图',
              'history' => '学习记录',
              'settings' => '偏好设置',
              _ => '问星图',
            }, style: heading.copyWith(fontSize: 19)),
          ),
          Flexible(
            child: TextButton(
              key: const ValueKey('switch-profile'),
              onPressed: session.busy ? null : _switchProfile,
              child: Text(
                '${p['name']} · ${p['grade']} 年级',
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _body(Data v) {
    if (v.isEmpty)
      return Center(
        child: session.error.isEmpty
            ? const CircularProgressIndicator()
            : TextButton(onPressed: session.restart, child: const Text('重新连接')),
      );
    if (v['profile'] == null)
      return Profiles(key: ValueKey(v['mode']), session: session, run: _run);
    final page = _pending == null ? field(v['page']) : 'ask';
    final detail = _pending == null && v['detail'] != null;
    final showAsk = page == 'ask' && !detail;
    // Subscribe to route changes so an answer received under a dialog
    // gets another opportunity to be confirmed when it is dismissed.
    if (showAsk && ModalRoute.isCurrentOf(context) == true) {
      _afterFrame(session.delivery);
    }
    final compact =
        MediaQuery.sizeOf(context).height -
            MediaQuery.viewInsetsOf(context).bottom <
        380;
    return Column(
      children: [
        if (!detail && !compact) _bar(v, page),
        if (session.busy && _pending == null)
          const LinearProgressIndicator(minHeight: 2),
        Expanded(
          child: Stack(
            fit: StackFit.expand,
            children: [
              // Keep the reading position and any draft while visiting another tab.
              Offstage(
                offstage: !showAsk,
                child: Ask(
                  key: _reader,
                  session: session,
                  run: _run,
                  pending: _pending,
                  keyboardVisible: MediaQuery.viewInsetsOf(context).bottom > 0,
                  submit: (op, text, reference) =>
                      _command(op, text: text, reference: reference),
                ),
              ),
              if (!showAsk)
                AbsorbPointer(
                  absorbing: session.busy,
                  child: detail
                      ? RecordDetail(v, _run, key: ValueKey(v['detail']['id']))
                      : switch (page) {
                          'map' => Knowledge(v, _run),
                          'history' => Records(v, _run),
                          _ => Settings(
                            session,
                            _run,
                            onProfiles: _switchProfile,
                          ),
                        },
                ),
            ],
          ),
        ),
        if (!detail && MediaQuery.viewInsetsOf(context).bottom == 0)
          NavigationBar(
            selectedIndex: _pages.indexOf(page).clamp(0, 3),
            height: compact ? 53 : null,
            onDestinationSelected: (i) {
              if (!session.busy && _pages[i] != page)
                _run('page', text: _pages[i]);
            },
            destinations: const [
              NavigationDestination(
                key: ValueKey('nav-ask'),
                icon: Icon(Icons.explore_outlined),
                selectedIcon: Icon(Icons.explore_rounded),
                label: '探索',
              ),
              NavigationDestination(
                key: ValueKey('nav-map'),
                icon: Icon(Icons.hub_outlined),
                selectedIcon: Icon(Icons.hub_rounded),
                label: '星图',
              ),
              NavigationDestination(
                key: ValueKey('nav-history'),
                icon: Icon(Icons.history_rounded),
                label: '记录',
              ),
              NavigationDestination(
                key: ValueKey('nav-settings'),
                icon: Icon(Icons.tune_rounded),
                label: '设置',
              ),
            ],
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: session,
    builder: (context, _) {
      final v = session.view;
      final back =
          v['profile'] != null &&
          (v['detail'] != null || v['page'] != 'ask' || (v['depth'] ?? 0) > 0);
      return PopScope(
        canPop: !session.busy && !back,
        onPopInvokedWithResult: (didPop, result) {
          if (didPop || session.busy) return;
          if (v['detail'] != null) {
            _run('close');
          } else if (v['page'] != 'ask') {
            _run('page', text: 'ask');
          } else {
            _reader.currentState?.back();
          }
        },
        child: Scaffold(
          body: SafeArea(
            child: Align(
              alignment: Alignment.topCenter,
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 760),
                child: Column(
                  children: [
                    if (session.error.isNotEmpty)
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 14),
                        child: Notice(session.error),
                      ),
                    Expanded(child: _body(v)),
                  ],
                ),
              ),
            ),
          ),
        ),
      );
    },
  );
}
