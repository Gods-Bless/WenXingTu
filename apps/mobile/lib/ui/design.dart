import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

// Palette shared with the local teaching diagrams.
const paper = Color(0xfffaf9f4);
const ink = Color(0xff133c40);
const teal = Color(0xff076c61);
const muted = Color(0xff486563);
const line = Color(0xffd7e4de);
const mist = Color(0xffe3f1eb);
const cream = Color(0xffffefd0);
const amber = Color(0xff975504);
const bright = Color(0xffffbc58);
const danger = Color(0xffa73721);
const paragraph = TextStyle(fontSize: 16, height: 1.65, color: ink);
const small = TextStyle(color: muted, fontSize: 13, height: 1.55);
const heading = TextStyle(
  fontSize: 21,
  fontWeight: FontWeight.w700,
  height: 1.42,
  color: ink,
);
const label = TextStyle(
  fontSize: 14,
  fontWeight: FontWeight.w600,
  height: 1.5,
  color: teal,
);
typedef Data = Map<String, dynamic>;
typedef Run = void Function(String op, {String text, int id, int grade});
List<Data> rows(Object? value) =>
    value is List ? value.whereType<Data>().toList() : const [];
String field(Object? value) => value is String ? value : '';
Widget gap([double size = 12]) => SizedBox(width: size, height: size);

ThemeData appTheme() {
  final colors =
      ColorScheme.fromSeed(
        seedColor: teal,
        brightness: Brightness.light,
      ).copyWith(
        primary: teal,
        onPrimary: Colors.white,
        secondary: amber,
        surface: paper,
        onSurface: ink,
        primaryContainer: mist,
        onPrimaryContainer: ink,
        error: danger,
        outline: muted,
        surfaceContainerLow: Colors.white,
        outlineVariant: line,
      );
  return ThemeData(
    useMaterial3: true,
    colorScheme: colors,
    scaffoldBackgroundColor: paper,
    dividerTheme: const DividerThemeData(color: line, space: 1, thickness: 1),
    textTheme: ThemeData.light().textTheme.apply(
      bodyColor: ink,
      displayColor: ink,
    ),
    inputDecorationTheme: InputDecorationTheme(
      hintStyle: const TextStyle(color: muted),
      filled: true,
      fillColor: Colors.white,
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 14),
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(14)),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(14),
        borderSide: const BorderSide(color: line),
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        minimumSize: const Size(48, 48),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(minimumSize: const Size(44, 44)),
    ),
    dialogTheme: const DialogThemeData(
      backgroundColor: paper,
      surfaceTintColor: Colors.transparent,
    ),
    navigationBarTheme: const NavigationBarThemeData(
      elevation: 0,
      indicatorColor: mist,
      backgroundColor: Colors.white,
      height: 65,
      labelTextStyle: WidgetStatePropertyAll(
        TextStyle(fontSize: 12, color: ink, fontWeight: FontWeight.w600),
      ),
    ),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: paper,
      showDragHandle: true,
    ),
  );
}

class Surface extends StatelessWidget {
  const Surface(
    this.child, {
    super.key,
    this.color = Colors.white,
    this.border = line,
    this.padding = 16,
  });
  final Widget child;
  final Color color, border;
  final double padding;
  @override
  Widget build(BuildContext context) => Material(
    color: color,
    shape: RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(20),
      side: BorderSide(color: border),
    ),
    clipBehavior: Clip.antiAlias,
    child: Container(
      width: double.infinity,
      padding: EdgeInsets.all(padding + 1),
      child: child,
    ),
  );
}

// A small planet with a tilted orbit and a star. Also used as the empty-state icon.
class Orbit extends StatelessWidget {
  const Orbit({super.key, this.size = 34});
  final double size;
  @override
  Widget build(BuildContext context) =>
      CustomPaint(size: Size.square(size), painter: const _OrbitPainter());
}

class _OrbitPainter extends CustomPainter {
  const _OrbitPainter();
  @override
  void paint(Canvas c, Size size) {
    c.scale(size.width / 64);
    c.drawCircle(const Offset(32, 32), 31, Paint()..color = ink);
    final brush = Paint()
      ..color = const Color(0xff9be1cd)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.7;
    c.save();
    c.translate(32, 32);
    c.rotate(-.6);
    c.drawOval(
      Rect.fromCenter(center: Offset.zero, width: 59, height: 20),
      brush,
    );
    c.restore();
    c.drawPath(
      Path()
        ..moveTo(30, 11)
        ..quadraticBezierTo(32, 27, 47, 29)
        ..quadraticBezierTo(32, 31, 30, 47)
        ..quadraticBezierTo(28, 31, 13, 29)
        ..quadraticBezierTo(28, 27, 30, 11)
        ..close(),
      Paint()..color = paper,
    );
    c.drawCircle(const Offset(51, 14), 4.5, Paint()..color = bright);
  }

  @override
  bool shouldRepaint(_OrbitPainter oldDelegate) => false;
}

class Sky extends CustomPainter {
  const Sky();
  @override
  void paint(Canvas c, Size s) {
    final r = math.Random(26);
    for (var i = 0; i < 55; i++) {
      final at = Offset(s.width * r.nextDouble(), s.height * r.nextDouble());
      c.drawCircle(
        at,
        i % 9 == 0 ? 1.6 : .8,
        Paint()..color = i % 9 == 0 ? bright : const Color(0x99ccece6),
      );
    }
    final p = Paint()
      ..color = const Color(0x356cdabb)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    c.save();
    c.translate(s.width * .78, s.height * .32);
    c.rotate(-.44);
    for (final radius in [.39, .62, .92]) {
      c.drawOval(
        Rect.fromCenter(
          center: Offset.zero,
          width: s.width * radius * 1.7,
          height: s.width * radius,
        ),
        p,
      );
    }
    c.restore();
  }

  @override
  bool shouldRepaint(Sky oldDelegate) => false;
}

class Notice extends StatelessWidget {
  const Notice(this.message, {super.key});
  final String message;
  @override
  Widget build(BuildContext context) => message.isEmpty
      ? const SizedBox.shrink()
      : Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Semantics(
            liveRegion: true,
            child: Surface(
              Text(
                message.replaceAll(' /usage', '「设置」里的用量与费用估算'),
                style: small.copyWith(color: ink),
              ),
              color: cream,
              border: const Color(0xfff4dfb8),
              padding: 12,
            ),
          ),
        );
}

Future<bool> confirm(
  BuildContext context,
  String title,
  String reason,
  String ok, {
  bool caution = false,
}) async =>
    await showDialog<bool>(
      context: context,
      builder: (c) => AlertDialog(
        scrollable: true,
        title: Text(title, style: heading),
        content: Text(reason, style: paragraph),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(c, false),
            child: const Text('取消'),
          ),
          FilledButton(
            style: caution
                ? FilledButton.styleFrom(backgroundColor: danger)
                : null,
            onPressed: () => Navigator.pop(c, true),
            child: Text(ok),
          ),
        ],
      ),
    ) ??
    false;

class GradePicker extends StatelessWidget {
  const GradePicker({super.key, required this.value, required this.onChange});
  final int value;
  final ValueChanged<int> onChange;
  @override
  Widget build(BuildContext context) => DropdownButtonHideUnderline(
    child: DropdownButton<int>(
      value: value,
      menuMaxHeight: 360,
      borderRadius: BorderRadius.circular(16),
      items: [
        for (var i = 1; i <= 12; i++)
          DropdownMenuItem(
            value: i,
            child: Text('$i 年级', style: label),
          ),
      ],
      onChanged: (x) {
        if (x != null && x != value) onChange(x);
      },
    ),
  );
}
