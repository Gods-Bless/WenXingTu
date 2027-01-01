import 'package:material_ui/material_ui.dart';

import 'chart.dart';
import 'design.dart';

Data? _exploration(Data turn, Data spec) {
  final e = turn['exploration'], source = turn['explorationId'];
  if (source is! int ||
      source < 1 ||
      e is! Data ||
      e['version'] != 1 ||
      e['topic'] != spec['id'] ||
      e['level'] != spec['level'] ||
      e['summary'] is! String ||
      e['states'] is! List)
    return null;
  final states = rows(e['states']);
  if (states.length != (e['states'] as List).length ||
      states.length > 20 ||
      states.any((s) => s['summary'] is! String || s['label'] is! String) ||
      states.map((s) => s['id']).toSet().length != states.length)
    return null;
  if (e['topic'] == 'dissolve' && states.isEmpty) return e;
  if (e['topic'] == 'triangle' &&
      states.length == 6 &&
      states.every(
        (s) =>
            [3, 5, 8].contains(s['x']) &&
            [4, 2].contains(s['h']) &&
            [6, 12].contains(s['area']) &&
            s['id'] == 't${s['x']}-${s['h']}',
      ))
    return e;
  final n = e['numbers'];
  if (e['topic'] == 'binary-search' &&
      n is List &&
      n.length == 7 &&
      n.every((v) => v is int && v >= 0 && v < 100) &&
      states.any((s) => s['id'] == 'b10-0') &&
      states.every(
        (s) =>
            s['target'] is int &&
            s['step'] is int &&
            s['id'] == 'b${s['target']}-${s['step']}' &&
            (s['mid'] == null ||
                s['mid'] is int && s['mid'] >= 0 && s['mid'] < 7) &&
            s['lo'] is int &&
            s['hi'] is int &&
            s['lo'] >= 0 &&
            s['lo'] <= s['hi'] &&
            s['hi'] <= 7 &&
            [
              'start',
              'left',
              'right',
              'found',
              'missing',
            ].contains(s['result']),
      ))
    return e;
  return null;
}

typedef LessonSnapshot = ({bool expanded, String state});

class Lesson extends StatefulWidget {
  const Lesson({
    super.key,
    required this.turn,
    required this.mode,
    this.quote,
    this.onQuote,
    this.onReading,
    this.review,
    this.onText,
    this.initial,
    this.interactive = false,
  });
  final Data turn;
  final String mode;
  final Data? quote;
  final ValueChanged<Data>? onQuote;
  final VoidCallback? onReading, onText;
  final Data? review;
  final bool interactive;
  final LessonSnapshot? initial;

  @override
  LessonState createState() => LessonState();
}

class LessonState extends State<Lesson> {
  late bool _open =
      widget.initial?.expanded ??
      (widget.review == null && widget.mode == 'auto');
  late String _id = widget.initial?.state ?? 'original';
  LessonSnapshot get snapshot => (expanded: _open, state: _id);
  @override
  void didUpdateWidget(Lesson oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.mode != widget.mode ||
        oldWidget.turn['explorationId'] != widget.turn['explorationId']) {
      _open = widget.review == null && widget.mode == 'auto';
      _id = 'original';
    }
  }

  void expand() {
    widget.onReading?.call();
    setState(() => _open = true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted)
        Scrollable.ensureVisible(
          context,
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOut,
        );
    });
  }

  void _select(String value) {
    widget.onReading?.call();
    setState(() => _id = value);
  }

  Widget _choices(
    String labelText,
    Map<String, Data?> options,
    String current,
  ) {
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 6,
        runSpacing: 3,
        children: [
          Text(labelText, style: small),
          for (final entry in options.entries)
            if (entry.value != null)
              ChoiceChip(
                showCheckmark: false,
                backgroundColor: paper,
                selectedColor: mist,
                side: BorderSide(
                  color: entry.value!['id'] == current ? teal : line,
                ),
                padding: const EdgeInsets.symmetric(horizontal: 4),
                label: Text(entry.key, style: label),
                selected: entry.value!['id'] == current,
                onSelected: (_) => _select(entry.value!['id']),
              ),
        ],
      ),
    );
  }

  Widget _controls(List<Data> states, Data step, bool triangle) {
    if (triangle) {
      Data? find(dynamic x, dynamic h) =>
          states.where((s) => s['x'] == x && s['h'] == h).firstOrNull;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _choices('顶点', {
            '居中': find(3, step['h']),
            '向右': find(5, step['h']),
            '移到外侧': find(8, step['h']),
          }, _id),
          _choices('高度', {
            '原高 4 格': find(step['x'], 4),
            '减半到 2 格': find(step['x'], 2),
          }, _id),
        ],
      );
    }
    Data? next(int delta) => states
        .where(
          (s) =>
              s['target'] == step['target'] &&
              s['step'] == step['step'] + delta,
        )
        .firstOrNull;
    VoidCallback? move(int delta) {
      final s = next(delta);
      return s == null ? null : () => _select(s['id']);
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _choices('目标', {
          for (final s in states)
            if (s['step'] == 0)
              '${s['target']}': s['target'] == step['target'] ? step : s,
        }, _id),
        gap(6),
        Row(
          children: [
            Expanded(
              child: OutlinedButton(
                onPressed: move(-1),
                child: const Text('上一步'),
              ),
            ),
            gap(8),
            Expanded(
              child: FilledButton(onPressed: move(1), child: const Text('下一步')),
            ),
          ],
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final d = widget.turn['diagram'];
    if (widget.mode == 'off' || d is! Data || !validDiagram(d))
      return const SizedBox.shrink();
    final e = _exploration(widget.turn, d);
    final replay = widget.review;
    final id = replay?['state'] ?? _id;
    final states = rows(e?['states']);
    final step = states.where((s) => s['id'] == id).firstOrNull;
    if (replay != null && (e == null || step == null && id != 'original'))
      return const SizedBox.shrink();
    final triangle = e?['topic'] == 'triangle';
    final first = triangle ? 't3-4' : 'b10-0';
    final source = widget.turn['explorationId'];
    final same =
        source == widget.quote?['source'] && id == widget.quote?['state'];
    final title = step == null
        ? d['title']
        : triangle
        ? '顶点挪了，面积变了吗？'
        : '一步步缩小查找范围';
    final caption = step?['label'] ?? d['caption'];
    final interactive = widget.interactive && e != null && replay == null;
    final quoteLabel = same
        ? '已引用'
        : widget.quote != null
        ? '更新引用'
        : step == null
        ? '引用这张图'
        : '带着这一步问';
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 9),
      child: Surface(
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            InkWell(
              borderRadius: BorderRadius.circular(10),
              onTap: () {
                if (!_open) {
                  expand();
                } else {
                  widget.onReading?.call();
                  setState(() => _open = false);
                }
              },
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 44),
                child: Row(
                  children: [
                    Icon(
                      replay != null
                          ? Icons.restore_rounded
                          : Icons.image_outlined,
                      size: 20,
                      color: teal,
                    ),
                    gap(8),
                    Expanded(
                      child: Text(replay?['summary'] ?? title, style: label),
                    ),
                    if (!_open || replay != null)
                      Text(
                        replay != null ? (_open ? '收起' : '回看这一步') : '看图解',
                        style: small,
                      ),
                    Icon(
                      _open ? Icons.expand_less : Icons.expand_more,
                      color: teal,
                    ),
                  ],
                ),
              ),
            ),
            if (_open) ...[
              const Divider(),
              gap(8),
              if (step != null)
                Wrap(
                  alignment: WrapAlignment.spaceBetween,
                  children: [
                    Text(
                      triangle ? '另举一例 · 灰线为原轮廓' : '另举一例 · 找 ${step['target']}',
                      style: small,
                    ),
                    Text(
                      triangle
                          ? '面积 ${step['area']} 平方格'
                          : step['step'] == 0
                          ? '尚未比较'
                          : '已比较 ${step['step']} 次',
                      style: label,
                    ),
                  ],
                ),
              Center(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 490),
                  child: Chart(d, step: step, numbers: e?['numbers']),
                ),
              ),
              Semantics(
                liveRegion: true,
                child: Text(
                  caption,
                  style: small.copyWith(color: ink, fontSize: 14),
                ),
              ),
              if (interactive && step != null)
                _controls(states, step, triangle),
              if (replay == null && widget.interactive)
                Wrap(
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (interactive && step == null && states.isNotEmpty)
                      TextButton(
                        onPressed: () {
                          _select(first);
                          expand();
                        },
                        child: Text(triangle ? '试试移动顶点' : '试试逐步查找'),
                      ),
                    if (interactive && step != null) ...[
                      TextButton(
                        onPressed: () => _select('original'),
                        child: const Text('回到原图'),
                      ),
                      TextButton(
                        onPressed: () => _select(first),
                        child: const Text('还原'),
                      ),
                    ],
                    if (interactive)
                      TextButton(
                        onPressed: same || widget.onQuote == null
                            ? null
                            : () => widget.onQuote!({
                                'source': source,
                                'state': id,
                                'summary': step?['summary'] ?? e['summary'],
                              }),
                        child: Text(quoteLabel),
                      ),
                    if (widget.onText != null)
                      TextButton(
                        onPressed: widget.onText,
                        child: const Text('回正文'),
                      ),
                  ],
                ),
            ],
          ],
        ),
        padding: 11,
      ),
    );
  }
}
