import 'package:material_ui/material_ui.dart';

import 'design.dart';
import 'offer.dart';

class Knowledge extends StatefulWidget {
  const Knowledge(this.view, this.run, {super.key});
  final Data view;
  final Run run;
  @override
  State<Knowledge> createState() => _KnowledgeState();
}

class _KnowledgeState extends State<Knowledge> {
  String? _selected;
  final _scroll = ScrollController();
  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _choose(String key) {
    setState(() => _selected = key);
    widget.run('graph', text: key);
    _scroll.animateTo(
      0,
      duration: const Duration(milliseconds: 200),
      curve: Curves.easeOut,
    );
  }

  Widget _list(String title, List<Data> items, String current) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      gap(20),
      Text('$title · ${items.length}', style: label),
      gap(6),
      if (items.isEmpty) const Text('暂时没有记录', style: small),
      Wrap(
        spacing: 8,
        runSpacing: 3,
        children: [
          for (final item in items)
            ChoiceChip(
              showCheckmark: false,
              selected: item['key'] == current,
              selectedColor: mist,
              side: const BorderSide(color: line),
              onSelected: (_) => _choose(item['key']),
              label: Text(item['name'], style: small.copyWith(color: ink)),
            ),
        ],
      ),
    ],
  );

  @override
  Widget build(BuildContext context) {
    final v = widget.view;
    final all = rows(v['graph']);
    final links = all.where((x) => x['relation'] == true).toList();
    final points = all.where((x) => x['relation'] != true).toList();
    final byKey = {for (final x in all) x['key']: x};
    final selected =
        byKey[_selected] ?? links.firstOrNull ?? points.firstOrNull;
    if (selected == null)
      return ListView(
        padding: const EdgeInsets.all(20),
        children: [
          Notice(field(v['notice'])),
          gap(24),
          const Center(child: Orbit(size: 86)),
          gap(22),
          const Text('第一颗星，从提问开始', style: heading, textAlign: TextAlign.center),
          gap(10),
          const Text(
            '开启本机记录后，星图会逐渐显示从问答中发现的知识和联系。没显示的知识，不代表你不会。',
            style: paragraph,
          ),
          gap(18),
          FilledButton(
            onPressed: () => widget.run(
              'page',
              text: v['recording'] == true ? 'ask' : 'settings',
            ),
            child: Text(v['recording'] == true ? '去提问' : '查看记录设置'),
          ),
        ],
      );
    final relation = selected['relation'] == true;
    final members = rows(selected['members']);
    final nearby = relation
        ? members
        : links
              .where(
                (x) =>
                    rows(x['members']).any((m) => m['key'] == selected['key']),
              )
              .toList();
    final traces = rows(selected['traces']);
    // One answer can contribute several distinct observations to a concept.
    final evidence = <int, Set<String>>{};
    for (final trace in traces) {
      (evidence[trace['id']] ??= <String>{}).add(trace['label']);
    }
    final key = selected['key'] as String;
    return ListView(
      controller: _scroll,
      padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
      children: [
        Notice(field(v['notice'])),
        Row(
          children: [
            Expanded(
              child: Text(
                '${points.length} 个知识点 · ${links.length} 条联系',
                style: small,
              ),
            ),
            if (v['prefs']['links'] == true && v['offer'] == null)
              TextButton(
                onPressed: () => widget.run('discovery'),
                child: const Text('发现一条新联系'),
              ),
          ],
        ),
        Offer(v, widget.run),
        _StarMap(
          node: selected,
          neighbors: nearby.take(6).toList(),
          known: byKey.keys.toSet(),
          select: _choose,
        ),
        gap(6),
        Text(
          '金色是当前选择。${nearby.any((x) => !byKey.containsKey(x['key'])) ? '空心星点还没有独立记录。' : ''}${nearby.length > 6 ? '图中显示 6 个相邻项，其他线索见下方。' : ''}',
          style: small,
        ),
        gap(),
        Surface(
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '${relation ? '知识联系' : '知识点'} · ${selected['summary']}',
                style: label,
              ),
              gap(5),
              Text(selected['name'], style: heading),
              gap(8),
              Text(field(selected['condition']), style: paragraph),
              if (relation)
                for (final m in members)
                  Text('${m['role']} · ${m['name']}', style: small),
              if (nearby.length > 6)
                Wrap(
                  children: [
                    for (final n in nearby.skip(6))
                      if (byKey.containsKey(n['key']))
                        TextButton(
                          onPressed: () => _choose(n['key']),
                          child: Text(n['name']),
                        ),
                  ],
                ),
              gap(14),
              for (final t in evidence.entries) ...[
                const Divider(),
                ListTile(
                  key: ValueKey('trace-${t.key}'),
                  contentPadding: EdgeInsets.zero,
                  title: Text(t.value.join(' · '), style: small),
                  subtitle: Text('依据 #${t.key}', style: label),
                  trailing: const Icon(Icons.chevron_right, color: teal),
                  onTap: () => widget.run('detail', id: t.key),
                ),
              ],
              if (selected['total'] > traces.length)
                TextButton(
                  onPressed: () => widget.run('more', text: key),
                  child: const Text('查看更多依据'),
                ),
            ],
          ),
        ),
        _list('知识联系', links, key),
        _list('知识点', points, key),
      ],
    );
  }
}

class _StarMap extends StatelessWidget {
  const _StarMap({
    required this.node,
    required this.neighbors,
    required this.known,
    required this.select,
  });
  final Data node;
  final List<Data> neighbors;
  final Set<dynamic> known;
  final ValueChanged<String> select;

  @override
  Widget build(BuildContext context) {
    final n = neighbors.length;
    final height = n == 0 ? 152.0 : 112.0 + ((n + 1) ~/ 2) * 82;
    return ClipRRect(
      borderRadius: BorderRadius.circular(24),
      child: ColoredBox(
        color: ink,
        child: CustomPaint(
          painter: const Sky(),
          child: SizedBox(
            height: height,
            child: LayoutBuilder(
              builder: (context, bounds) {
                final w = bounds.maxWidth;
                final origin = Offset(w / 2, n == 0 ? 62 : 32);
                final offsets = [
                  for (int i = 0; i < n; i++)
                    Offset(
                      i == n - 1 && n.isOdd
                          ? w / 2
                          : w * (i.isEven ? .25 : .75),
                      111 + (i ~/ 2) * 82.0,
                    ),
                ];
                return Stack(
                  children: [
                    Positioned.fill(
                      child: CustomPaint(painter: _Links(origin, offsets)),
                    ),
                    Positioned(
                      top: origin.dy - 11,
                      left: 10,
                      right: 10,
                      child: Column(
                        children: [
                          const Icon(
                            Icons.auto_awesome,
                            color: bright,
                            size: 24,
                          ),
                          ColoredBox(
                            color: ink,
                            child: Text(
                              node['name'],
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: label.copyWith(
                                color: bright,
                                fontSize: 16,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                    for (int i = 0; i < n; i++)
                      Positioned(
                        left: offsets[i].dx - w * .235,
                        width: w * .47,
                        top: offsets[i].dy - 12,
                        child: Semantics(
                          button: known.contains(neighbors[i]['key']),
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTap: known.contains(neighbors[i]['key'])
                                ? () => select(neighbors[i]['key'])
                                : null,
                            child: Column(
                              children: [
                                Icon(
                                  known.contains(neighbors[i]['key'])
                                      ? Icons.star_rounded
                                      : Icons.star_border_rounded,
                                  color: mist,
                                  size: 24,
                                ),
                                ColoredBox(
                                  color: ink,
                                  child: Text(
                                    neighbors[i]['name'] ?? '待探索',
                                    maxLines: 2,
                                    overflow: TextOverflow.ellipsis,
                                    textAlign: TextAlign.center,
                                    style: small.copyWith(color: Colors.white),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                  ],
                );
              },
            ),
          ),
        ),
      ),
    );
  }
}

class _Links extends CustomPainter {
  const _Links(this.origin, this.destinations);
  final Offset origin;
  final List<Offset> destinations;
  @override
  void paint(Canvas c, Size s) {
    final stroke = Paint()
      ..color = const Color(0x909bd4c7)
      ..strokeWidth = 1;
    for (final p in destinations) {
      c.drawLine(origin, p, stroke);
    }
  }

  @override
  bool shouldRepaint(_Links old) =>
      old.origin != origin || old.destinations != destinations;
}
