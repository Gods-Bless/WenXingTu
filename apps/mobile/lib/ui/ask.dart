import 'package:material_ui/material_ui.dart';

import '../session.dart';
import 'design.dart';
import 'lesson.dart';
import 'offer.dart';
import 'profiles.dart';

class Ask extends StatefulWidget {
  const Ask({
    super.key,
    required this.session,
    required this.run,
    required this.submit,
    required this.pending,
    required this.keyboardVisible,
  });
  final Session session;
  final Run run;
  final String? pending;
  final bool keyboardVisible;
  final Future<bool> Function(String op, String text, Data? reference) submit;
  @override
  AskState createState() => AskState();
}

typedef _Reading = ({
  double position,
  TextEditingValue draft,
  bool fork,
  Data? quote,
  Map<int, LessonSnapshot> figures,
});

class AskState extends State<Ask> {
  final _draft = TextEditingController();
  final _focus = FocusNode();
  final _scroll = ScrollController(keepScrollOffset: false);
  final _anchors = <int, GlobalKey>{};
  final _figures = <int, GlobalKey<LessonState>>{};
  final _parents = <int, _Reading>{};
  Map<int, LessonSnapshot> _restored = {};
  bool _submittingBranch = false;
  double? _origin;
  final _waiting = GlobalKey();
  final _arriving = GlobalKey();
  final _delivered = GlobalKey();
  bool hasDeliveredBody(Data delivery) {
    final body = _delivered.currentWidget;
    return body is SelectableText &&
        body.data == delivery['answer'] &&
        field(body.data).trim().isNotEmpty &&
        _delivered.currentContext?.findRenderObject()?.attached == true;
  }

  final _notice = GlobalKey();
  final _end = GlobalKey();
  Data? _quote;
  bool _fork = false;
  bool _reading = false;
  bool _unread = false;
  bool _atEnd = true;
  bool _expandedQuote = false;
  late Data _last;
  Data? _lastDelivery;

  Data get v => widget.session.view;
  List<Data> get turns => rows(v['turns']);
  int get depth => v['depth'] ?? 0;
  bool get offline => v['mode'] == 'offline';
  bool get answering => widget.pending != null;
  bool get busy => widget.session.busy;
  bool get draft => _draft.text.trim().isNotEmpty || _quote != null;
  List<String> get examples =>
      (v['examples'] as List? ?? []).whereType<String>().toList();

  @override
  void initState() {
    super.initState();
    _last = v;
    _scroll.addListener(_track);
  }

  void _track() {
    if (!_scroll.hasClients || !mounted) return;
    final end = _scroll.position.extentAfter < 40;
    if (end != _atEnd)
      _after(() {
        final current = _scroll.position.extentAfter < 40;
        if (current != _atEnd) setState(() => _atEnd = current);
      });
  }

  void _after(VoidCallback action) =>
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _scroll.hasClients) action();
      });

  void _jump(GlobalKey? key) {
    final target = key?.currentContext;
    if (target != null) {
      Scrollable.ensureVisible(
        target,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      );
    }
  }

  void _latest() {
    setState(() {
      _reading = false;
      _unread = false;
    });
    if (widget.session.delivery != null) {
      _jump(_arriving);
    } else if (_unreadTurn != null) {
      _jump(_anchors[_unreadTurn]);
      _unreadTurn = null;
    } else {
      _jump(_end);
    }
  }

  int? _unreadTurn;

  // Once the first of the last 20 turns expires, its height (including
  // any expanded picture) disappears above the reader. Keep a surviving
  // turn in the same place, accounting for the newly shown history note.
  void _preservePosition(GlobalKey? anchor) {
    final box = anchor?.currentContext?.findRenderObject();
    if (box is! RenderBox || !box.attached || !box.hasSize) return;
    final before = box.localToGlobal(Offset.zero).dy;
    _after(() {
      if (!_reading || !box.attached || !box.hasSize) return;
      final delta = box.localToGlobal(Offset.zero).dy - before;
      if (delta.isFinite && delta.abs() > 0.5) {
        _scroll.jumpTo(
          (_scroll.offset + delta).clamp(0.0, _scroll.position.maxScrollExtent),
        );
      }
    });
  }

  void _reset({bool keepDraft = false}) {
    if (!keepDraft) _draft.clear();
    _fork = false;
    _quote = null;
    _expandedQuote = false;
    _unread = false;
    _unreadTurn = null;
    _anchors.clear();
    _figures.clear();
    _restored = {};
  }

  @override
  void didUpdateWidget(Ask oldWidget) {
    super.didUpdateWidget(oldWidget);
    final previous = _last;
    _last = v;
    final oldDepth = previous['depth'] ?? 0;
    final changed = previous['readingRevision'] != v['readingRevision'];
    final added =
        rows(previous['turns']).lastOrNull?['number'] !=
        turns.lastOrNull?['number'];
    if (previous['pictures'] != v['pictures']) {
      _restored.clear();
      for (final reading in _parents.values) {
        reading.figures.clear();
      }
      if (v['pictures'] == 'off') {
        _parents.updateAll(
          (_, p) => (
            position: p.position,
            draft: p.draft,
            fork: p.fork,
            quote: null,
            figures: p.figures,
          ),
        );
      }
    }
    if (oldWidget.pending == null && answering && _scroll.hasClients) {
      _origin = _scroll.offset;
    }
    if (changed || depth != oldDepth) {
      if (changed) {
        _parents.clear();
      } else if (depth > oldDepth) {
        // Entering a suggested branch does not submit the student's draft.
        _parents[oldDepth] = (
          position: _origin ?? (_scroll.hasClients ? _scroll.offset : 0),
          draft: _submittingBranch ? TextEditingValue.empty : _draft.value,
          fork: !_submittingBranch && _fork,
          quote: _submittingBranch ? null : _quote,
          figures: {
            for (final e in _figures.entries)
              if (e.value.currentState case final state?) e.key: state.snapshot,
          },
        );
      }
      _reset(keepDraft: v['keepDraft'] == true);
      final parent = _parents.remove(depth);
      _parents.removeWhere((d, _) => d > depth);
      if (parent != null) {
        _draft.value = parent.draft.copyWith(composing: TextRange.empty);
        _quote = parent.quote;
        _fork = parent.fork;
        _restored = parent.figures;
      }
      final position = parent?.position ?? 0;
      _after(() {
        _scroll.jumpTo(position.clamp(0.0, _scroll.position.maxScrollExtent));
        if (added && turns.isNotEmpty && (changed || depth > oldDepth))
          _jump(_anchors[turns.last['number']]);
      });
    }
    if (!answering) _origin = null;
    if (v['pictures'] == 'off') _quote = null;
    final numbers = turns.map((t) => t['number']).toSet();
    _anchors.removeWhere((n, _) => !numbers.contains(n));
    _figures.removeWhere((n, _) => !numbers.contains(n));
    _restored.removeWhere((n, _) => !numbers.contains(n));
    if (oldWidget.pending == null && answering) {
      _reading = false;
      _unread = false;
      _unreadTurn = null;
      _after(() {
        if (!_reading && answering && widget.session.delivery == null) {
          _jump(_waiting);
        }
      });
    }
    final delivery = widget.session.delivery;
    if (_lastDelivery != delivery) {
      _lastDelivery = delivery;
      if (delivery != null && !_reading)
        _after(() {
          if (!_reading) _jump(_arriving);
        });
    }
    if (added && turns.isNotEmpty && !changed && depth == oldDepth) {
      final number = turns.last['number'] as int;
      if (_reading) {
        if (rows(previous['turns']).firstOrNull?['number'] !=
            turns.first['number']) {
          _preservePosition(_anchors[turns.first['number']]);
        }
        _unread = true;
        _unreadTurn = number;
      } else {
        _after(() {
          if (!_reading) _jump(_anchors[number]);
        });
      }
    } else if (previous['notice'] != v['notice'] &&
        field(v['notice']).isNotEmpty &&
        v['page'] == 'ask' &&
        !_reading) {
      _after(() => _jump(_notice));
    }
    if (_quote != null &&
        !turns.any((t) => t['explorationId'] == _quote!['source']))
      _quote = null;
    if (v['page'] != 'ask' || v['detail'] != null) _focus.unfocus();
  }

  @override
  void dispose() {
    _scroll.dispose();
    _draft.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _inspect() {
    if (answering) {
      _reading = true;
      _origin = null;
    }
  }

  Future<void> back() async {
    if (busy || depth == 0) return;
    if (draft && !await confirm(context, '离开支线？', '支线中的草稿和引用会清空。', '返回上一级'))
      return;
    if (mounted) widget.run('back');
  }

  Future<void> _clear() async {
    if (await confirm(
          context,
          '开始新对话？',
          '当前对话和草稿会清空。临时问答无法找回，已保存的记录不受影响。',
          '新对话',
        ) &&
        mounted) {
      widget.run('clear');
    }
  }

  Future<void> _ask() async {
    final q = _draft.text.trim();
    if (q.isEmpty || busy) return;
    _focus.unfocus();
    final last = turns.lastOrNull?['number'];
    final oldDepth = depth;
    final ref = _quote;
    _submittingBranch = _fork;
    final bool ok;
    try {
      ok = await widget.submit(
        _fork ? 'branch' : 'ask',
        q,
        ref == null ? null : {'source': ref['source'], 'state': ref['state']},
      );
    } finally {
      _submittingBranch = false;
    }
    if (!mounted || !ok || v['referenceRejected'] == true) return;
    if (oldDepth != depth ||
        last != turns.lastOrNull?['number'] ||
        field(v['notice']).startsWith('本地提示')) {
      setState(() {
        _quote = null;
        _draft.clear();
        _fork = false;
      });
    }
  }

  Future<void> _example(String text) async {
    if (busy) return;
    if ((_quote != null || draft && !examples.contains(_draft.text)) &&
        !await confirm(context, '换成示例问题？', '将替换草稿并移除引用。', '使用示例'))
      return;
    if (!mounted) return;
    setState(() {
      _quote = null;
      _draft.value = TextEditingValue(
        text: text,
        selection: TextSelection.collapsed(offset: text.length),
      );
    });
  }

  Future<void> _pick(
    List<String> labels,
    ValueChanged<int> select, {
    int Function(int index)? numberAt,
  }) async {
    _inspect();
    _focus.unfocus();
    final n = await showModalBottomSheet<int>(
      isScrollControlled: true,
      context: context,
      useSafeArea: true,
      builder: (c) => SafeArea(
        child: ConstrainedBox(
          constraints: BoxConstraints(
            maxHeight: MediaQuery.sizeOf(c).height * .65,
          ),
          child: ListView.separated(
            shrinkWrap: true,
            itemCount: labels.length,
            separatorBuilder: (_, _) => const Divider(),
            itemBuilder: (context, i) => ListTile(
              leading: Text(
                '${numberAt?.call(i) ?? i + 1}'.padLeft(2, '0'),
                style: label,
              ),
              title: Text(
                labels[i],
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
                style: paragraph,
              ),
              onTap: () => Navigator.pop(c, i),
            ),
          ),
        ),
      ),
    );
    if (n != null && mounted) select(n);
  }

  Widget _header() {
    final list = turns;
    final range = list.isNotEmpty && list.first['number'] > 1
        ? "${list.first['number']}–${list.last['number']}"
        : '${list.length}';
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Flexible(
            child: TextButton(
              key: const ValueKey('directory'),
              onPressed: busy || list.isEmpty
                  ? null
                  : () => _pick(
                      list.map((t) => field(t['question'])).toList(),
                      (i) => _jump(_anchors[list[i]['number']]),
                      numberAt: (i) => list[i]['number'] as int,
                    ),
              child: Text(
                '${depth == 0 ? "问题目录" : "支线 $depth"} · $range',
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
          if (!_atEnd || _unread)
            Flexible(
              child: TextButton(
                onPressed: _latest,
                child: Text(
                  _unread ? '有新回答 ↓' : '回到最新 ↓',
                  style: label.copyWith(color: _unread ? amber : teal),
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ),
          if (depth > 0)
            TextButton(
              key: const ValueKey('back'),
              onPressed: busy ? null : back,
              child: Text(depth == 1 ? '回到原题' : '上一级'),
            )
          else
            IconButton(
              tooltip: '新对话',
              onPressed: busy ? null : _clear,
              icon: const Icon(Icons.add_comment_outlined, color: teal),
            ),
        ],
      ),
    );
  }

  Widget _intro() {
    final qs = examples;
    const topics = ['蓝光散射', '阳光的颜色', '傍晚的光路', '月光与影子', '移动顶点', '二分查找', '搅拌与溶解'];
    const icons = [
      Icons.wb_sunny_outlined,
      Icons.palette_outlined,
      Icons.wb_twilight,
      Icons.nightlight_outlined,
      Icons.change_history_rounded,
      Icons.view_week_outlined,
      Icons.water_drop_outlined,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        gap(16),
        Text('${v['profile']?['name']}，你好', style: label),
        gap(4),
        Text('今天想弄懂什么？', style: heading.copyWith(fontSize: 26)),
        gap(10),
        Text(
          offline
              ? '这里是离线演示。选一个问题试试，或在设置里接入大模型服务。'
              : '说说刚想到的事，或者你已经想明白的那一部分。请勿输入姓名、住址等私人信息。',
          style: small.copyWith(fontSize: 15),
        ),
        gap(18),
        if (qs.isNotEmpty) ...[
          Wrap(
            spacing: 8,
            runSpacing: 5,
            children: [
              for (final i in [4, 5, 6, 0, 1, 2, 3])
                if (i < qs.length)
                  ActionChip(
                    key: ValueKey('example-$i'),
                    backgroundColor: i < 4 ? Colors.white : mist,
                    side: const BorderSide(color: line),
                    avatar: Icon(icons[i], color: teal, size: 18),
                    label: Text(topics[i], style: label),
                    onPressed: () => _example(qs[i]),
                  ),
            ],
          ),
          gap(18),
          const Text(
            '想体验星图？开启本机记录和可选拓展后，依次提问「蓝光散射」「阳光的颜色」「傍晚的光路」。',
            style: small,
          ),
        ],
        TextButton(
          onPressed: () => widget.run('page', text: 'map'),
          child: const Text('查看我的星图 →'),
        ),
      ],
    );
  }

  Widget _consent() {
    final serviceInfo = v['service'] as Data?;
    final serviceName = field(serviceInfo?['name']).isEmpty
        ? 'DeepSeek'
        : field(serviceInfo?['name']);
    final host = field(serviceInfo?['host']);
    final localModel = serviceInfo?['localModel'] == true;
    final pricing = field(serviceInfo?['pricing']);
    final target = host.isEmpty
        ? '$serviceName（${v['model']}）'
        : '$serviceName（$host · ${v['model']}）';
    return ListView(
      padding: const EdgeInsets.all(18),
      children: [
        Icon(
          localModel ? Icons.memory_rounded : Icons.cloud_outlined,
          size: 42,
          color: teal,
        ),
        gap(14),
        Text(localModel ? '先确认本机模型连接范围' : '先确认问题会发往哪里', style: heading),
        gap(),
        Text(
          localModel
              ? '回答由$target生成。仅连接本机回环地址，不向外部云端发送数据，失败也不会回退到云端。提问时会发送问题、必要的上文、年级、语言和教学偏好。'
              : '回答由$target生成。提问时会发送问题、必要的上文、年级、语言和教学偏好。主动引用图解时会附上所选条件和相关事实。',
          style: paragraph,
        ),
        gap(),
        Text(
          localModel
              ? '本机模型无 API 费用。'
              : pricing == 'provider-billed'
              ? '临时模式也会联网。该模型无内置参考价表，实际费用以服务商账单为准，本机按次数与 Token 上限控制。请勿填写私人信息。'
              : '临时模式也会联网。服务商可能留存内容并收费。请勿填写私人信息。',
          style: paragraph,
        ),
        gap(),
        const Text('默认不根据星图调整讲解。另行同意后，主讲可收到一项相关知识名称和讲法建议。', style: small),
        Notice(field(v['notice'])),
        gap(12),
        FilledButton(
          key: const ValueKey('consent'),
          onPressed: busy ? null : () => widget.run('consent'),
          child: Text(localModel ? '同意本次会话使用本机模型' : '同意本次会话联网'),
        ),
        TextButton(
          onPressed: () => widget.run('page', text: 'map'),
          child: const Text('只看星图'),
        ),
      ],
    );
  }

  Widget _questionHeading(int n, String question) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Padding(
        padding: const EdgeInsets.only(top: 4),
        child: Text(
          n.toString().padLeft(2, '0'),
          style: label.copyWith(color: muted),
        ),
      ),
      gap(),
      Expanded(child: Text(question, style: heading.copyWith(fontSize: 19))),
    ],
  );

  Widget _turn(Data t, Map<int, Data> sources, {bool incoming = false}) {
    final n = t['number'] as int;
    final guides = (t['guides'] as List? ?? const []).join(' · ');
    final reference = t['reference'] as Data?;
    final referenced = sources[reference?['source']];
    final diagram = t['diagram'] != null;
    final anchor = incoming
        ? _arriving
        : _anchors.putIfAbsent(n, () => GlobalKey());
    final figure = diagram
        ? _figures.putIfAbsent(n, () => GlobalKey<LessonState>())
        : null;
    return Padding(
      key: anchor,
      padding: const EdgeInsets.only(top: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _questionHeading(n, field(t['question'])),
          gap(6),
          Wrap(
            spacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(guides.isEmpty ? '问星图指导者' : guides, style: label),
              if (diagram)
                TextButton(
                  onPressed: () => figure?.currentState?.expand(),
                  child: const Text('看图解 ↓'),
                ),
              if (t['source'] != null)
                TextButton(
                  onPressed: busy
                      ? null
                      : () => widget.run('detail', id: t['source']),
                  child: Text('记录 #${t['source']}'),
                ),
            ],
          ),
          gap(8),
          if (reference != null && referenced != null)
            Lesson(
              turn: referenced,
              mode: v['pictures'],
              review: reference,
              onReading: _inspect,
            ),
          SelectableText(
            field(t['answer']),
            key: incoming ? _delivered : null,
            style: paragraph.copyWith(fontSize: 17),
          ),
          if (diagram)
            Lesson(
              key: figure,
              initial: _restored[n],
              turn: t,
              mode: v['pictures'],
              quote: _quote,
              interactive: true,
              onReading: _inspect,
              onText: () {
                _inspect();
                _jump(anchor);
              },
              onQuote: busy || _fork
                  ? null
                  : (r) {
                      setState(() {
                        _quote = r;
                        _expandedQuote = false;
                      });
                      _focus.requestFocus();
                    },
            ),
          gap(20),
          const Divider(),
        ],
      ),
    );
  }

  Widget _body() {
    final list = turns;
    final sources = {
      for (final t in list)
        if (t['explorationId'] is int) t['explorationId'] as int: t,
    };
    final delivery = widget.session.delivery;
    return NotificationListener<ScrollNotification>(
      onNotification: (n) {
        if (n is ScrollStartNotification && n.dragDetails != null) _inspect();
        return false;
      },
      child: SingleChildScrollView(
        key: const ValueKey('reader'),
        controller: _scroll,
        keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
        padding: const EdgeInsets.fromLTRB(17, 0, 17, 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (list.isEmpty && !answering) _intro(),
            if (list.isNotEmpty && list.first['number'] > 1)
              const Text('这里显示最近 20 轮，已保存的问答可在学习记录中查看。', style: small),
            for (final t in list) _turn(t, sources),
            if (answering && delivery == null)
              Padding(
                key: _waiting,
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: _questionHeading(
                  (list.lastOrNull?['number'] ?? 0) + 1,
                  widget.pending!,
                ),
              ),
            if (delivery != null)
              _turn(
                {
                  ...delivery,
                  'question': widget.pending,
                  'number': (list.lastOrNull?['number'] ?? 0) + 1,
                },
                sources,
                incoming: true,
              ),
            if (!busy) Offer(v, widget.run),
            KeyedSubtree(key: _notice, child: Notice(field(v['notice']))),
            SizedBox(key: _end, height: 12),
          ],
        ),
      ),
    );
  }

  Widget _composer(bool compact) {
    final count = turns.length;
    final ref = _quote;
    final localModel = (v['service'] as Data?)?['localModel'] == true;
    final status = offline ? '离线' : (localModel ? '本机模型' : '联网');
    final privacy = v['recording'] == true ? '记录中' : '临时';
    return ColoredBox(
      color: Colors.white,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Divider(),
          if (answering)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 6),
              child: Row(
                children: [
                  const SizedBox.square(
                    dimension: 18,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                  gap(8),
                  const Expanded(child: Text('正在准备讲解…', style: small)),
                  TextButton(
                    key: const ValueKey('cancel'),
                    onPressed: widget.session.delivery == null
                        ? widget.session.cancel
                        : null,
                    child: const Text('停止回答'),
                  ),
                ],
              ),
            )
          else ...[
            if (ref != null && !compact)
              ColoredBox(
                color: mist,
                child: Padding(
                  padding: const EdgeInsets.only(left: 16, right: 8),
                  child: Row(
                    children: [
                      Expanded(
                        child: InkWell(
                          onTap: () =>
                              setState(() => _expandedQuote = !_expandedQuote),
                          child: Text(
                            '${offline ? "离线演示" : "随问题发送"} · ${ref['summary']}',
                            style: small,
                            maxLines: _expandedQuote ? 5 : 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                      TextButton(
                        onPressed: busy
                            ? null
                            : () => setState(() => _quote = null),
                        child: const Text('移除'),
                      ),
                    ],
                  ),
                ),
              ),
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 4, 10, 4),
              child: Row(
                children: [
                  if (compact && ref != null)
                    IconButton(
                      tooltip: '移除引用 · ${ref['summary']}',
                      onPressed: busy
                          ? null
                          : () => setState(() => _quote = null),
                      icon: const Icon(Icons.link_off_rounded, color: teal),
                    ),
                  if (compact && offline && ref == null)
                    IconButton(
                      tooltip: '预设问题',
                      icon: const Icon(Icons.lightbulb_outline),
                      onPressed: () =>
                          _pick(examples, (i) => _example(examples[i])),
                    ),
                  Expanded(
                    child: TextField(
                      key: const ValueKey('question'),
                      controller: _draft,
                      focusNode: _focus,
                      minLines: 1,
                      maxLines: compact ? 1 : 3,
                      maxLength: 4000,
                      readOnly: busy,
                      enableSuggestions: false,
                      autocorrect: false,
                      enableIMEPersonalizedLearning: false,
                      keyboardType: TextInputType.multiline,
                      decoration: InputDecoration(
                        counterText: '',
                        isDense: true,
                        enabledBorder: InputBorder.none,
                        border: InputBorder.none,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 10,
                        ),
                        hintText: _fork
                            ? '写下支线问题…'
                            : count > 0
                            ? '接着问，或换个问题…'
                            : offline
                            ? '选择示例问题…'
                            : '为什么……',
                      ),
                    ),
                  ),
                  if (widget.keyboardVisible)
                    IconButton(
                      tooltip: '收起键盘',
                      onPressed: _focus.unfocus,
                      icon: const Icon(
                        Icons.keyboard_hide_rounded,
                        color: teal,
                      ),
                    )
                  else
                    gap(6),
                  ValueListenableBuilder(
                    valueListenable: _draft,
                    builder: (context, value, _) => IconButton.filled(
                      key: const ValueKey('send'),
                      tooltip: _fork ? '支线提问' : '提问',
                      style: IconButton.styleFrom(
                        minimumSize: const Size(46, 46),
                      ),
                      onPressed: busy || value.text.trim().isEmpty
                          ? null
                          : _ask,
                      icon: const Icon(Icons.arrow_upward_rounded),
                    ),
                  ),
                ],
              ),
            ),
            if (!compact)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 6, 0),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        '$status · $privacy',
                        style: small,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                    if (offline && examples.isNotEmpty)
                      TextButton(
                        onPressed: busy
                            ? null
                            : () =>
                                  _pick(examples, (i) => _example(examples[i])),
                        child: const Text('预设问题'),
                      ),
                    if (count > 0 && depth < 6 && _quote == null)
                      TextButton(
                        key: const ValueKey('fork'),
                        onPressed: busy
                            ? null
                            : () => setState(() => _fork = !_fork),
                        child: Text(_fork ? '取消支线' : '另开支线'),
                      ),
                  ],
                ),
              ),
          ],
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (!offline && !widget.session.canAsk) {
      return ListView(
        padding: const EdgeInsets.all(18),
        children: [
          const Text('本机档案管理', style: heading),
          gap(),
          const Text('当前未填写密钥，无法联网提问。你仍可查看星图，管理或删除自己的学习记录。', style: paragraph),
          gap(16),
          FilledButton(
            onPressed: () => widget.run('page', text: 'history'),
            child: const Text('查看记录'),
          ),
          TextButton(
            onPressed: () => service(context, widget.session),
            child: const Text('配置大模型服务'),
          ),
        ],
      );
    }
    if (!offline && v['consent'] != true) return _consent();
    return LayoutBuilder(
      builder: (context, bounds) {
        final compact = bounds.maxHeight < 265;
        return Column(
          children: [
            if (!compact && (turns.isNotEmpty || depth > 0)) _header(),
            Expanded(child: _body()),
            _composer(compact),
          ],
        );
      },
    );
  }
}
