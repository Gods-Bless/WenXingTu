import 'package:material_ui/material_ui.dart';

import '../session.dart';
import '../transport.dart' show ModelProviderType, ServiceConfig;
import 'design.dart';

Future<void> service(BuildContext context, Session session) async {
  await showDialog<void>(context: context, builder: (_) => _Service(session));
}

class _Service extends StatefulWidget {
  const _Service(this.session);
  final Session session;
  @override
  State<_Service> createState() => _ServiceState();
}

class _ServiceState extends State<_Service> {
  late ModelProviderType _provider;
  late final TextEditingController _model;
  late final TextEditingController _baseUrl;
  final _key = TextEditingController();
  final _requests = TextEditingController();
  final _budget = TextEditingController();
  String _error = '';

  @override
  void initState() {
    super.initState();
    final current = widget.session.service;
    _provider = current.provider;
    _model = TextEditingController(text: current.effectiveModel);
    _baseUrl = TextEditingController(
      text: current.provider.usesBaseUrl ? current.effectiveBaseUrl : '',
    );
  }

  @override
  void dispose() {
    _model.dispose();
    _baseUrl.dispose();
    _key.dispose();
    _requests.dispose();
    _budget.dispose();
    super.dispose();
  }

  void _selectProvider(ModelProviderType next) {
    if (next == _provider) return;
    setState(() {
      _provider = next;
      _model.text = next.defaultModel;
      _baseUrl.text = next == ModelProviderType.local
          ? 'http://127.0.0.1:11434/v1'
          : '';
      _key.clear();
      _error = '';
    });
  }

  void _save(bool online) {
    final config = ServiceConfig(
      provider: _provider,
      model: _model.text.trim(),
      baseUrl: _provider.usesBaseUrl ? _baseUrl.text.trim() : '',
    );
    final text = _key.text.trim();
    if (online) {
      if (!config.validModel) {
        setState(
          () => _error = _provider == ModelProviderType.deepseek
              ? 'DeepSeek 模型请选择 deepseek-flash 或 deepseek-v4-pro。'
              : '请填写有效的模型名称。',
        );
        return;
      }
      if (config.endpointUri() == null) {
        setState(
          () => _error = _provider == ModelProviderType.local
              ? '本机模型仅允许 127.0.0.1、localhost 或 [::1] 回环地址。'
              : '请填写有效的 https:// 接口地址。',
        );
        return;
      }
      if (text.isNotEmpty && !config.validKey(text)) {
        setState(() => _error = '密钥格式不正确，请检查是否粘贴完整。');
        return;
      }
    }
    final count = int.tryParse(_requests.text.trim());
    final budget = int.tryParse(_budget.text.trim());
    if (online &&
        _requests.text.trim().isNotEmpty &&
        (count == null || count < 1 || count > 1000)) {
      setState(() => _error = '请求上限请填写 1 到 1000 的整数。');
      return;
    }
    if (online &&
        _budget.text.trim().isNotEmpty &&
        (budget == null || budget < 1 || budget > 10000)) {
      setState(() => _error = '费用上限请填写 1 到 10000 的整数。');
      return;
    }
    if (online && ((count == null) != (budget == null))) {
      setState(() => _error = '次数和金额须同时填写，或全部留空。');
      return;
    }
    _key.clear();
    Navigator.of(context).pop();
    widget.session.configure(
      online: online,
      service: online ? config : null,
      key: online && text.isNotEmpty ? text : null,
      maxRequests: online ? count : null,
      budgetFen: online ? budget : null,
    );
  }

  @override
  Widget build(BuildContext context) {
    final isLocal = _provider == ModelProviderType.local;
    final sameProvider = _provider == widget.session.service.provider;
    return AlertDialog(
      scrollable: true,
      title: const Text('讲解服务', style: heading),
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            isLocal
                ? '连接本机回环模型（Ollama / LM Studio），无需 API 密钥，不向云端发送数据，失败也不会回退云端。'
                : (widget.session.hasKey && sameProvider
                      ? '留空沿用本次密钥。切到离线或更换服务商会清除旧密钥。'
                      : '密钥留空可管理正式档案（查看和删除记录）。要提问，请家长协助选择服务并配置密钥。'),
            style: paragraph,
          ),
          gap(),
          DropdownButtonFormField<ModelProviderType>(
            key: const ValueKey('provider'),
            initialValue: _provider,
            isExpanded: true,
            decoration: const InputDecoration(labelText: '模型服务商'),
            items: ModelProviderType.values
                .map(
                  (p) => DropdownMenuItem(
                    value: p,
                    child: Text(
                      p.label,
                      style: label,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                )
                .toList(),
            onChanged: (next) {
              if (next != null) _selectProvider(next);
            },
          ),
          gap(10),
          TextField(
            key: const ValueKey('model-id'),
            controller: _model,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: '模型名称',
              hintText: _provider.defaultModel.isEmpty
                  ? '例如 qwen-plus / glm-4-plus'
                  : _provider.defaultModel,
            ),
          ),
          if (_provider.presets.isNotEmpty) ...[
            gap(6),
            SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: [
                  for (final (i, preset) in _provider.presets.indexed) ...[
                    if (i > 0) const SizedBox(width: 6),
                    ActionChip(
                      visualDensity: VisualDensity.compact,
                      label: Text(preset, style: small),
                      onPressed: () => setState(() {
                        _model.text = preset;
                        _error = '';
                      }),
                    ),
                  ],
                ],
              ),
            ),
          ],
          if (_provider.usesBaseUrl) ...[
            gap(10),
            TextField(
              key: const ValueKey('base-url'),
              controller: _baseUrl,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              keyboardType: TextInputType.url,
              decoration: InputDecoration(
                labelText: isLocal ? '本机回环地址' : '兼容接口地址（HTTPS）',
                hintText: isLocal
                    ? 'http://127.0.0.1:11434/v1'
                    : 'https://dashscope.aliyuncs.com/compatible-mode/v1',
              ),
            ),
          ],
          gap(10),
          if (!isLocal) ...[
            const Text(
              '提问可能收费。密钥只留在本次运行的内存中，不会写入本机存储或传给底层引擎。交给他人前请切回离线。',
              style: small,
            ),
            gap(8),
          ],
          TextField(
            key: const ValueKey('api-key'),
            controller: _key,
            obscureText: true,
            enableSuggestions: false,
            autocorrect: false,
            enableIMEPersonalizedLearning: false,
            autofillHints: null,
            keyboardType: TextInputType.visiblePassword,
            decoration: InputDecoration(
              labelText: isLocal
                  ? '本机服务令牌（可选）'
                  : '${_provider.shortLabel} API Key',
              hintText: _provider.keyHint,
              errorText: _error.isEmpty ? null : _error,
            ),
          ),
          if (_error.isNotEmpty && isLocal) ...[
            gap(4),
            Text(_error, style: small.copyWith(color: danger)),
          ],
          ExpansionTile(
            tilePadding: EdgeInsets.zero,
            title: const Text('累计用量上限', style: label),
            children: [
              Text(
                widget.session.online
                    ? '当前上限 ${widget.session.view['limits']?['maxRequests']} 次、${widget.session.view['limits']?['budgetFen']} 分。留空沿用上限。'
                    : '同时填写次数和金额，或留空沿用原上限。首次默认为 60 次、100 分（1 元）。无内置单价的模型按次数与 Token 上限控制。',
                style: small,
              ),
              gap(10),
              TextField(
                controller: _requests,
                key: const ValueKey('max-requests'),
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: '请求次数',
                  hintText: '1 至 1000',
                ),
              ),
              gap(10),
              TextField(
                controller: _budget,
                key: const ValueKey('budget-fen'),
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: '费用上限（分）',
                  hintText: '1 至 10000',
                ),
              ),
              gap(8),
              const Text('累计计算，重启或更换密钥不会清零。实际费用以服务商账单为准。', style: small),
            ],
          ),
          gap(),
          const Text(
            '每次启动默认为离线演示。切换服务会结束当前会话并清空草稿。演示与正式档案分别保存在本机，互不混用。',
            style: small,
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('取消'),
        ),
        if (widget.session.online)
          TextButton(onPressed: () => _save(false), child: const Text('切回离线')),
        FilledButton(
          key: const ValueKey('configure'),
          onPressed: () => _save(true),
          child: Text(widget.session.online ? '重新打开' : '打开正式档案'),
        ),
      ],
    );
  }
}

class Profiles extends StatefulWidget {
  const Profiles({super.key, required this.session, required this.run});
  final Session session;
  final Run run;
  @override
  State<Profiles> createState() => _ProfilesState();
}

class _ProfilesState extends State<Profiles> {
  int _grade = 6;
  final _name = TextEditingController();
  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _create() {
    if (!widget.session.busy) {
      FocusScope.of(context).unfocus();
      widget.run('create', text: _name.text.trim(), grade: _grade);
    }
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final profiles = rows(session.view['profiles']);
    final online = session.online;
    final serviceInfo = session.view['service'] as Data?;
    final serviceName = field(serviceInfo?['name']).isEmpty
        ? session.service.provider.shortLabel
        : field(serviceInfo?['name']);
    final isLocalModel = serviceInfo?['localModel'] == true;
    return ListView(
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      padding: const EdgeInsets.fromLTRB(20, 12, 20, 28),
      children: [
        Row(
          children: [
            const Orbit(),
            gap(10),
            const Expanded(child: Text('问星图', style: heading)),
            TextButton(
              key: const ValueKey('service'),
              onPressed: session.busy ? null : () => service(context, session),
              child: Text(
                online
                    ? (session.canAsk ? '$serviceName · 设置' : '档案管理 · 设置')
                    : '离线演示 · 设置',
              ),
            ),
          ],
        ),
        gap(22),
        ClipRRect(
          borderRadius: BorderRadius.circular(24),
          child: ColoredBox(
            color: ink,
            child: CustomPaint(
              painter: const Sky(),
              child: Padding(
                padding: const EdgeInsets.all(22),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Icon(
                      Icons.auto_awesome_rounded,
                      color: bright,
                      size: 26,
                    ),
                    gap(26),
                    Text(
                      profiles.isEmpty ? '好奇，从一个问题开始' : '今天，谁来探索？',
                      style: heading.copyWith(
                        color: Colors.white,
                        fontSize: 23,
                      ),
                    ),
                    gap(5),
                    Text(
                      online
                          ? (session.canAsk
                                ? (isLocalModel
                                      ? '选择档案后，确认本次会话连接本机模型。'
                                      : '选择档案后，确认本次会话是否联网。')
                                : '未配置密钥，仅可管理正式档案。')
                          : '先用预设问题试一试，无需密钥。',
                      style: small.copyWith(color: mist, fontSize: 14),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        Notice(field(session.view['notice'])),
        if (profiles.isNotEmpty) ...[
          gap(18),
          const Text('本机档案', style: label),
          gap(6),
          for (final p in profiles)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Surface(
                ListTile(
                  key: ValueKey('profile-${p['id']}'),
                  leading: CircleAvatar(
                    backgroundColor: mist,
                    child: Text('${p['grade']}', style: label),
                  ),
                  title: Text(p['name'], style: paragraph),
                  subtitle: Text('${p['grade']} 年级', style: small),
                  trailing: const Icon(Icons.chevron_right, color: teal),
                  onTap: session.busy
                      ? null
                      : () => widget.run('choose', id: p['id']),
                ),
                padding: 0,
              ),
            ),
        ],
        gap(20),
        Text(profiles.isEmpty ? '创建你的探索档案' : '新建档案', style: heading),
        gap(6),
        const Text('年级只决定最初的讲法，随时可以调整。请用昵称，别填真名。', style: small),
        gap(18),
        // Mount the whole form together so an animating iOS keyboard
        // cannot evict the submit button from the scrollable.
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const ValueKey('nickname'),
              controller: _name,
              maxLength: 12,
              scrollPadding: const EdgeInsets.fromLTRB(20, 20, 20, 192),
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: const InputDecoration(
                labelText: '昵称',
                hintText: '例如 小禾',
                counterText: '',
              ),
              onSubmitted: (_) => _create(),
            ),
            gap(),
            Surface(
              Row(
                children: [
                  const Expanded(child: Text('所在年级', style: paragraph)),
                  GradePicker(
                    value: _grade,
                    onChange: (n) => setState(() => _grade = n),
                  ),
                ],
              ),
              padding: 10,
            ),
            gap(16),
            FilledButton(
              key: const ValueKey('create'),
              onPressed: session.busy ? null : _create,
              child: const Text('开始探索'),
            ),
          ],
        ),
        gap(14),
        const Text('档案不是密码保护的账号。共用设备的人也能进入本机档案。', style: small),
      ],
    );
  }
}
