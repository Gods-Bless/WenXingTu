import 'package:material_ui/material_ui.dart';

import 'design.dart';

class Offer extends StatelessWidget {
  const Offer(this.view, this.run, {super.key});
  final Data view;
  final Run run;
  @override
  Widget build(BuildContext context) {
    final o = view['offer'];
    final more = o != null;
    final q = more
        ? o['title']
        : view['page'] == 'ask'
        ? view['detour']
        : null;
    if (q == null) return const SizedBox.shrink();
    final allowed =
        view['mode'] == 'offline' ||
        view['mode'] == 'live' && view['consent'] == true;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: Surface(
        Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              more ? '可以顺着想一想' : '可选支线',
              style: label.copyWith(color: amber),
            ),
            gap(5),
            Text(q, style: paragraph.copyWith(fontWeight: FontWeight.w600)),
            if (more)
              ExpansionTile(
                tilePadding: EdgeInsets.zero,
                title: const Text('为什么想到这个？', style: small),
                children: [
                  Text(field(o['why']), style: small),
                  Wrap(
                    children: [
                      for (final id in o['sources'] as List)
                        TextButton(
                          onPressed: () => run('detail', id: id),
                          child: Text('依据 #$id'),
                        ),
                    ],
                  ),
                ],
              ),
            if (!more) gap(10),
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: 8,
              children: [
                if (allowed)
                  FilledButton.tonal(
                    onPressed: () => run(more ? 'open' : 'detour'),
                    child: Text(more ? '听听看' : '进入支线'),
                  ),
                if (more)
                  TextButton(
                    onPressed: () => run('discovery', text: 'skip'),
                    child: const Text('跳过这条'),
                  ),
              ],
            ),
            if (allowed && view['mode'] == 'live')
              const Text('点开讲解才会请求模型。', style: small),
          ],
        ),
        color: cream,
        border: const Color(0xffefdcb9),
      ),
    );
  }
}
