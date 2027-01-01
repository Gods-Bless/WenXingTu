import 'package:material_ui/material_ui.dart';

import 'design.dart';
import 'lesson.dart';

class Records extends StatelessWidget {
  const Records(this.view, this.run, {super.key});
  final Data view;
  final Run run;
  @override
  Widget build(BuildContext context) {
    final history = rows(view['history']);
    return ListView(
      key: const PageStorageKey('records'),
      padding: const EdgeInsets.all(16),
      children: [
        Text('本机档案 · 共 ${view['count']} 条', style: label),
        gap(),
        const Text('走过的探索', style: heading),
        gap(6),
        Text(
          history.isEmpty ? '这里还没有保存的问答。愿意时，可以在设置开启本机记录。' : '选择一条问答，回顾、更正或删除。',
          style: small,
        ),
        Notice(field(view['notice'])),
        if (history.isNotEmpty) ...[
          gap(),
          if (view['count'] > 128)
            const Text('仅列出最近 128 条记录。更早的记录可按编号查看。', style: small),
          _Lookup(run),
          gap(14),
          for (final row in history) ...[
            ListTile(
              key: ValueKey('record-${row['id']}'),
              title: Text(
                field(row['question']),
                style: paragraph,
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Text(
                '#${row['id']}${row['quoted'] == true ? ' · 已标注引用' : ''}',
                style: small,
              ),
              contentPadding: EdgeInsets.zero,
              trailing: const Icon(Icons.chevron_right, color: teal),
              onTap: () => run('detail', id: row['id']),
            ),
            const Divider(),
          ],
        ],
      ],
    );
  }
}

class _Lookup extends StatefulWidget {
  const _Lookup(this.run);
  final Run run;
  @override
  State<_Lookup> createState() => _LookupState();
}

class _LookupState extends State<_Lookup> {
  int? _id;

  void _lookup() {
    final id = _id;
    if (id == null || id <= 0) return;
    FocusScope.of(context).unfocus();
    widget.run('detail', id: id);
  }

  @override
  Widget build(BuildContext context) => TextField(
    key: const ValueKey('lookup'),
    keyboardType: TextInputType.number,
    textInputAction: TextInputAction.search,
    maxLength: 18,
    decoration: InputDecoration(
      hintText: '按编号查看',
      prefixIcon: const Icon(Icons.search),
      counterText: '',
      suffixIcon: TextButton(
        key: const ValueKey('lookup-submit'),
        onPressed: (_id ?? 0) > 0 ? _lookup : null,
        child: const Text('查询'),
      ),
    ),
    onChanged: (q) => setState(() => _id = int.tryParse(q.trim())),
    onSubmitted: (_) => _lookup(),
  );
}

class RecordDetail extends StatelessWidget {
  const RecordDetail(this.view, this.run, {super.key});
  final Data view;
  final Run run;

  Future<void> _edit(BuildContext context, int id, String original) async {
    final result = await showDialog<String>(
      context: context,
      builder: (c) {
        String text = original;
        return AlertDialog(
          scrollable: true,
          title: const Text('更正我的话', style: heading),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                key: const ValueKey('correction'),
                initialValue: original,
                maxLines: 5,
                minLines: 2,
                maxLength: 4000,
                onChanged: (t) => text = t,
                autocorrect: false,
                enableSuggestions: false,
                enableIMEPersonalizedLearning: false,
              ),
              const Text('会移除旧回答和相关判断，清空当前上文与草稿，保留已有的引用标记。', style: small),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(c),
              child: const Text('取消'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(c, text.trim()),
              child: const Text('确认更正'),
            ),
          ],
        );
      },
    );
    if (result != null && context.mounted) run('correct', id: id, text: result);
  }

  @override
  Widget build(BuildContext context) {
    final r = view['detail'] as Data;
    final id = r['id'] as int;
    final hidden = r['hidden'] == true;
    final suggested = r['suggested'] == true;
    final quoted = r['quoted'] == true;
    final deleting = view['deleting'] as List?;
    final restoring = view['resuming'] as List?;
    final live = view['mode'] == 'live';
    final explanation = hidden
        ? '正文已隐藏，仍可删除这条记录。'
        : suggested
        ? '这是系统提供的题干。'
        : quoted
        ? '这段话已标明来自引用。'
        : r['hint'] == true
        ? '提问时有上文或提示。'
        : '这段话来自学生。';
    final cancel = TextButton(
      onPressed: () => run('detail', id: id),
      child: const Text('取消'),
    );
    return Column(
      children: [
        Row(
          children: [
            IconButton(
              onPressed: () => run('close'),
              tooltip: '关闭记录',
              icon: const Icon(Icons.arrow_back_rounded),
            ),
            Expanded(
              child: Text('本机记录 #$id · 修订 ${r['revision']}', style: label),
            ),
          ],
        ),
        Expanded(
          child: ListView(
            // Actions are below the answer, but previews start at the top.
            // Don't carry the old scroll offset into a confirmation panel.
            key: ValueKey((id, deleting != null, restoring != null)),
            padding: const EdgeInsets.fromLTRB(18, 10, 18, 28),
            children: [
              Notice(field(view['notice'])),
              if (deleting != null) ...[
                Notice(
                  '将删除这条问答与对应依据。${deleting.isEmpty ? '' : '涉及 ${deleting.join('、')}。'}失去依据的联系会撤回，当前上文和草稿将清空并停止记录。已经产生的费用、备份及服务商留存不受影响。',
                ),
                Wrap(
                  spacing: 8,
                  children: [
                    cancel,
                    FilledButton(
                      key: const ValueKey('delete'),
                      style: FilledButton.styleFrom(backgroundColor: danger),
                      onPressed: () => run('delete', id: id),
                      child: const Text('确认删除'),
                    ),
                  ],
                ),
                gap(),
              ] else if (restoring != null) ...[
                Notice(
                  '${view['resumeTruncated'] == true ? '仅恢复此分支最近可用的' : '将恢复此分支的'} ${restoring.length} 轮。会替换当前对话并清空草稿，记录模式不变。${live ? '下次提问时，${field((view['service'] as Data?)?['name']).isEmpty ? '模型服务' : field((view['service'] as Data?)?['name'])} 可能收到这些记录的必要内容。' : ''}',
                ),
                for (final item in rows(restoring))
                  Text('#${item['id']} · ${item['question']}', style: small),
                gap(),
                Wrap(
                  spacing: 8,
                  children: [
                    cancel,
                    FilledButton(
                      key: const ValueKey('resume'),
                      onPressed: () => run('resume', id: id),
                      child: const Text('确认接着聊'),
                    ),
                  ],
                ),
                gap(),
              ],
              Text(field(r['question']), style: heading),
              gap(8),
              Text(explanation, style: small),
              gap(14),
              if (r['answer'] != null)
                SelectableText(field(r['answer']), style: paragraph),
              if (deleting == null && restoring == null) ...[
                if (r['diagram'] != null)
                  Lesson(turn: r, mode: view['pictures']),
                gap(18),
                if (!hidden &&
                    field(r['answer']).isNotEmpty &&
                    view['mode'] != 'local')
                  if (live && view['consent'] != true)
                    const Text('接着聊前，请先在探索页确认本次联网。', style: small)
                  else
                    FilledButton(
                      key: const ValueKey('resumePreview'),
                      onPressed: () => run('resumePreview', id: id),
                      child: const Text('接着这条继续聊'),
                    ),
                if (!hidden && !suggested) ...[
                  if (!quoted)
                    TextButton(
                      onPressed: () async {
                        if (await confirm(
                          context,
                          '这句话来自引用？',
                          '原话会保留。依赖独立表达的判断和邀请将撤回，当前上文和草稿会清空。',
                          '确认是引用',
                        )) {
                          run('quote', id: id);
                        }
                      },
                      child: const Text('这句话是我引用的'),
                    ),
                  TextButton(
                    onPressed: () => _edit(context, id, field(r['question'])),
                    child: const Text('更正我的话'),
                  ),
                ],
                TextButton(
                  key: const ValueKey('preview'),
                  onPressed: () => run('preview', id: id),
                  child: const Text('删除记录', style: TextStyle(color: danger)),
                ),
              ],
            ],
          ),
        ),
      ],
    );
  }
}
