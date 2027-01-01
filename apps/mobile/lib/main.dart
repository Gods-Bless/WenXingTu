import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'ui/design.dart' show appTheme;
import 'ui/home.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const WenXingTu());
}

class WenXingTu extends StatefulWidget {
  const WenXingTu({super.key, this.session});
  final Session? session;
  @override
  State<WenXingTu> createState() => _WenXingTuState();
}

class _WenXingTuState extends State<WenXingTu> with WidgetsBindingObserver {
  late final Session session = widget.session ?? Session();
  bool covered = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(session.restart());
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    session.setForeground(state == AppLifecycleState.resumed);
    if (mounted) setState(() => covered = state != AppLifecycleState.resumed);
    // A detached Flutter engine can acquire a new view. Only dispose ends
    // ownership of the session. A background turn is cancelled above.
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    if (widget.session == null) session.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: '问星图',
    debugShowCheckedModeBanner: false,
    theme: appTheme(),
    locale: const Locale('zh', 'CN'),
    supportedLocales: const [Locale('zh', 'CN')],
    localizationsDelegates: GlobalMaterialLocalizations.delegates,
    builder: (context, child) => Stack(
      fit: StackFit.expand,
      children: [
        if (child != null) child,
        if (covered)
          const ColoredBox(
            color: Color(0xfffffcf5),
            child: Center(
              child: Icon(
                Icons.auto_awesome,
                color: Color(0xff006b64),
                size: 42,
              ),
            ),
          ),
      ],
    ),
    home: Home(session: session),
  );
}
