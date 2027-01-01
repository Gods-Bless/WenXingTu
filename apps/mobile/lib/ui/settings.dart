import 'package:material_ui/material_ui.dart';

import '../session.dart';
import 'design.dart';
import 'profiles.dart';

class Settings extends StatelessWidget {
  const Settings(this.session, this.run, {super.key, required this.onProfiles});
  final Session session;
  final Run run;
  final VoidCallback onProfiles;

  Widget _section(String title, List<Widget> children) => Padding(
    padding: const EdgeInsets.only(bottom: 18),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(title, style: label),
        gap(5),
        Surface(
          Column(
            children: [
              for (final (i, w) in children.indexed) ...[
                if (i > 0) const Divider(),
                w,
              ],
            ],
          ),
          padding: 4,
        ),
      ],
    ),
  );

  Widget _switch(
    String key,
    String title,
    String hint,
    bool value,
    VoidCallback? change,
  ) => SwitchListTile.adaptive(
    key: ValueKey(key),
    title: Text(title, style: paragraph),
    subtitle: Text(hint, style: small),
    value: value,
    onChanged: change == null ? null : (_) => change(),
    contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
  );

  Widget _choice(
    String title,
    String hint,
    String current,
    Map<String, String> options,
    String op,
  ) => Padding(
    padding: const EdgeInsets.all(12),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(title, style: paragraph),
        Text(hint, style: small),
        DropdownButtonHideUnderline(
          child: DropdownButton<String>(
            key: ValueKey(op),
            value: options.containsKey(current) ? current : null,
            borderRadius: BorderRadius.circular(14),
            isExpanded: true,
            items: options.entries
                .map(
                  (e) => DropdownMenuItem(
                    value: e.key,
                    child: Text(e.value, style: label),
                  ),
                )
                .toList(),
            onChanged: (n) {
              if (n != null && n != current) run(op, text: n);
            },
          ),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final v = session.view;
    final prefs = v['prefs'] as Data;
    final grade = v['profile']['grade'] as int;
    final c = v['cost'] as Data;
    final recording = v['recording'] == true;
    final adapting = v['adapt'] == true;
    final teachers = field(v['teachers'])
        .split('\n')
        .where((s) => s.trim().isNotEmpty);
    final online = v['mode'] == 'live';
    final serviceInfo = v['service'] as Data?;
    final serviceName = field(serviceInfo?['name']).isEmpty
        ? 'DeepSeek'
        : field(serviceInfo?['name']);
    final localModel = serviceInfo?['localModel'] == true;
    final pricing = field(c['pricing']).isEmpty
        ? (online ? 'estimated' : 'offline')
        : field(c['pricing']);
    return ListView(
      key: const ValueKey('settings-list'),
      padding: const EdgeInsets.all(16),
      children: [
        Notice(field(v['notice'])),
        _section('提问与隐私', [
          ListTile(
            key: const ValueKey('service'),
            title: Text(
              online ? '$serviceName · ${v['model']}' : '离线演示',
              style: paragraph,
            ),
            subtitle: Text(
              online
                  ? (localModel
                        ? '仅连接本机回环地址（${field(serviceInfo?['host'])}），无 API 费用，不回退云端。'
                        : (session.hasKey
                              ? '当前密钥仅在本次运行期间使用。'
                              : '未配置密钥，仅管理本机档案。'))
                  : '管理正式档案或配置大模型服务。',
              style: small,
            ),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => service(context, session),
          ),
          _switch('record', '本机记录', '保存之后的问答，供回看和整理星图。', recording, () async {
            if (recording) {
              if (await confirm(
                context,
                '停止记录？',
                '将清空当前上文并回到临时模式。已经保存的记录仍会保留。',
                '停止记录',
              ))
                run('private');
            } else if (await confirm(
              context,
              '开启本机记录？',
              '将清空当前对话和草稿。之后的完整问答和学习依据以明文保存在本机，共用设备的人可能看到。随时可以停止。',
              '从新会话开始记录',
            )) {
              run('record');
            }
          }),
          _switch(
            'adapt',
            '按星图调整讲解',
            recording ? '仅本次记录期间生效。' : '需先开启本机记录。',
            adapting,
            recording
                ? () async {
                    if (adapting) {
                      run('adapt', text: 'off');
                    } else if (await confirm(
                      context,
                      '按星图调整讲解？',
                      '联网时，主讲可能收到一项相关知识名称和讲法建议。不会附加原话、编号或完整星图。',
                      '同意开启',
                    )) {
                      run('adapt', text: 'on');
                    }
                  }
                : null,
          ),
        ]),
        _section('讲解方式', [
          ListTile(
            title: const Text('所在年级', style: paragraph),
            trailing: GradePicker(
              value: grade,
              onChange: (n) async {
                if (await confirm(
                  context,
                  '调整到 $n 年级？',
                  '将打开新的临时会话并清空草稿，已保存的学习记录不受影响。',
                  '确认调整',
                ))
                  run('grade', grade: n);
              },
            ),
          ),
          _switch(
            'brief',
            '简短讲解',
            '简答时不会主动邀请拓展。',
            prefs['brief'],
            () => run('setting', text: prefs['brief'] ? 'normal' : 'brief'),
          ),
          _switch(
            'extend',
            '允许可选拓展',
            '在合适时机邀请你了解新知识。',
            prefs['extend'],
            () => run('setting', text: prefs['extend'] ? 'focus' : 'extend'),
          ),
          _choice('教学配图', '操作图解不会请求模型。纯文字会清除图解引用。', v['pictures'], const {
            'auto': '智能配图',
            'manual': '按需配图',
            'off': '纯文字',
          }, 'pictures'),
          _choice('指导者协作', '仅本次会话有效。多次请求可能增加费用。', prefs['team'], const {
            'solo': '单独讲解 · 1 次',
            'joint': '联合讲解 · 1 次',
            'consult': '按需补充 · 最多 2 次',
            'review': '独立评议 · 最多 4 次',
          }, 'team'),
          if (teachers.isNotEmpty)
            ExpansionTile(
              title: const Text('认识学科指导者', style: paragraph),
              children: [
                for (final t in teachers)
                  ListTile(
                    title: Text(t.split('　').first, style: label),
                    subtitle: Text(
                      t.split('　').skip(1).join('　'),
                      style: small,
                    ),
                  ),
              ],
            ),
        ]),
        _section('星图与关联', [
          _switch(
            'discovery',
            '星图关联发现',
            '关闭后暂停发现新联系。',
            prefs['links'],
            () => run('discovery', text: prefs['links'] ? 'off' : 'on'),
          ),
          ListTile(
            title: const Text('重置已看与跳过', style: paragraph),
            trailing: const Icon(Icons.refresh_rounded),
            onTap: () async {
              if (await confirm(context, '重置主题选择？', '已看过和跳过的主题可能再次出现。', '确认重置'))
                run('discovery', text: 'reset');
            },
          ),
        ]),
        _section(
          !online
              ? '演示用量 · 不收费'
              : pricing == 'local-free'
              ? '本机模型用量 · 0 费用'
              : pricing == 'provider-billed'
              ? '用量统计 · 按服务商账单'
              : '用量与费用估算',
          [
            Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    pricing == 'estimated'
                        ? '本档案已确认 ${c['calls']} 次 · ${c['paid']}'
                        : online
                        ? '本档案已确认 ${c['calls']} 次 · ${c['tokens'] ?? 0} Token'
                        : '本档案已确认 ${c['calls']} 次',
                    style: paragraph,
                  ),
                  Text(
                    '待核对 ${c['pending']} 次，预留 ${c['reserved']} 次',
                    style: small,
                  ),
                  Text(
                    pricing == 'estimated'
                        ? '共享额度剩余 ${c['remaining']} 次 · ${c['left']}'
                        : (pricing == 'local-free' ||
                              pricing == 'provider-billed')
                        ? '共享剩余 ${c['remaining']} 次 · Token 上限剩余 ${c['tokensLeft'] ?? 0}'
                        : '共享额度剩余 ${c['remaining']} 次',
                    style: small,
                  ),
                  if (online)
                    Text(
                      localModel
                          ? '仅连接本机回环地址，不产生云端费用。'
                          : '实际费用以服务商账单为准。',
                      style: small,
                    ),
                ],
              ),
            ),
          ],
        ),
        OutlinedButton.icon(
          onPressed: onProfiles,
          icon: const Icon(Icons.switch_account_outlined),
          label: const Text('切换档案'),
        ),
      ],
    );
  }
}
