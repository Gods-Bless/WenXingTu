import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'design.dart';

const _palette = {
  'ink': Color(0xff163c40),
  'gray': Color(0xff526665),
  'teal': Color(0xff097366),
  'blue': Color(0xff245b99),
  'gold': Color(0xff995804),
  'red': Color(0xffaa3b24),
  'white': Colors.white,
  'mint': Color(0xffc7ebdf),
  'sky': Color(0xffd2e6fa),
  'sand': Color(0xffffe5ae),
  'rose': Color(0xffffdad1),
  'none': Colors.transparent,
};

// Keep this decoder in lockstep with wxt-engine/src/visual.rs. Unknown versions,
// colors and primitives must not affect the rest of the answer.
bool validDiagram(Data d) {
  final height = d['height'], items = d['shapes'];
  if (d['version'] != 1 ||
      d['width'] != 360 ||
      height is! int ||
      height < 140 ||
      height > 360 ||
      items is! List ||
      items.isEmpty ||
      items.length > 160 ||
      d['title'] is! String ||
      d['caption'] is! String)
    return false;
  bool point(dynamic p) =>
      p is List &&
      p.length == 2 &&
      p[0] is int &&
      p[1] is int &&
      p[0] >= 0 &&
      p[0] <= 360 &&
      p[1] >= 0 &&
      p[1] <= height;
  return items.every((s) {
    if (s is! Data) return false;
    final stroke = _palette.containsKey(s['stroke']),
        fill = _palette.containsKey(s['fill']);
    return switch (s['kind']) {
      'line' => stroke && point(s['from']) && point(s['to']),
      'rect' =>
        stroke &&
            fill &&
            point(s['at']) &&
            s['width'] is int &&
            s['height'] is int &&
            s['width'] > 0 &&
            s['height'] > 0 &&
            s['at'][0] + s['width'] <= 360 &&
            s['at'][1] + s['height'] <= height,
      'polygon' =>
        stroke &&
            fill &&
            s['points'] is List &&
            s['points'].length >= 3 &&
            s['points'].length <= 32 &&
            (s['points'] as List).every(point),
      'circle' =>
        stroke &&
            fill &&
            point(s['center']) &&
            s['radius'] is int &&
            s['radius'] > 0 &&
            s['radius'] <= 180,
      'text' =>
        fill &&
            point(s['at']) &&
            s['label'] is String &&
            s['label'].length <= 128,
      _ => false,
    };
  });
}

class Chart extends StatelessWidget {
  const Chart(this.spec, {super.key, this.step, this.numbers});
  final Data spec;
  final Data? step;
  final List? numbers;
  @override
  Widget build(BuildContext context) {
    final painter = _Lesson(
      spec,
      step,
      numbers,
      Theme.of(context).textTheme.bodyMedium?.fontFamily,
    );
    return Semantics(
      image: true,
      label: step?['summary'] ?? spec['title'],
      child: AspectRatio(
        aspectRatio: 360 / painter.height,
        child: CustomPaint(painter: painter),
      ),
    );
  }
}

class _Lesson extends CustomPainter {
  _Lesson(this.diagram, this.step, this.numbers, this.fontFamily);
  final String? fontFamily;
  final Data diagram;
  final Data? step;
  final List? numbers;
  double get height => step == null
      ? (diagram['height'] as int).toDouble()
      : numbers == null
      ? 184
      : 124;
  Color color(String key) => _palette[key]!;
  Paint _stroke(String key, [double width = 1.6]) => Paint()
    ..color = color(key)
    ..style = PaintingStyle.stroke
    ..strokeWidth = width
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  Paint _fill(String key) => Paint()..color = color(key);
  Offset _point(List p) =>
      Offset((p[0] as int).toDouble(), (p[1] as int).toDouble());

  void _line(
    Canvas c,
    Offset a,
    Offset b,
    String key, {
    bool arrow = false,
    bool dash = false,
  }) {
    final delta = b - a;
    final length = delta.distance;
    if (length == 0) return;
    final axis = delta / length;
    final p = _stroke(
      key,
      arrow
          ? 2.6
          : dash
          ? 1.5
          : 2,
    );
    if (dash) {
      for (double d = 0; d < length; d += 8) {
        c.drawLine(a + axis * d, a + axis * math.min(length, d + 4), p);
      }
    } else {
      c.drawLine(a, b, p);
    }
    if (arrow) {
      final size = math.min(9.0, length * .45);
      final base = b - axis * size;
      final wing = Offset(-axis.dy, axis.dx) * (size * .55);
      c.drawPath(
        Path()..addPolygon([b + axis, base + wing, base - wing], true),
        _fill(key),
      );
    }
  }

  void _label(
    Canvas c,
    Offset at,
    String text,
    String shade, [
    double size = 16,
  ]) {
    final painter = TextPainter(
      text: TextSpan(
        text: text,
        style: TextStyle(
          color: color(shade),
          fontFamily: fontFamily,
          fontSize: size,
          fontWeight: size >= 16 ? FontWeight.w600 : FontWeight.w500,
          height: 1,
        ),
      ),
      textDirection: TextDirection.ltr,
      maxLines: 1,
    )..layout();
    painter.paint(c, at - Offset(painter.width / 2, painter.height / 2));
    painter.dispose();
  }

  void _static(Canvas c) {
    for (final s in rows(diagram['shapes'])) {
      final path = Path();
      switch (s['kind']) {
        case 'line':
          _line(
            c,
            _point(s['from']),
            _point(s['to']),
            s['stroke'],
            arrow: s['arrow'] == true,
            dash: s['dash'] == true,
          );
          continue;
        case 'text':
          _label(
            c,
            _point(s['at']),
            s['label'],
            s['fill'],
            s['size'] == 16 ? 16 : 14,
          );
          continue;
        case 'circle':
          path.addOval(
            Rect.fromCircle(
              center: _point(s['center']),
              radius: s['radius'].toDouble(),
            ),
          );
        case 'rect':
          path.addRect(
            _point(s['at']) &
                Size(s['width'].toDouble(), s['height'].toDouble()),
          );
        case 'polygon':
          path.addPolygon(
            (s['points'] as List).cast<List>().map(_point).toList(),
            true,
          );
      }
      c.drawPath(path, _fill(s['fill']));
      c.drawPath(path, _stroke(s['stroke']));
    }
  }

  void _triangle(Canvas c, Data t) {
    const a = Offset(24, 152), b = Offset(216, 152), first = Offset(120, 24);
    final vertex = Offset(
      24 + 32.0 * (t['x'] as int),
      152 - 32.0 * (t['h'] as int),
    );
    final foot = Offset(vertex.dx, 152);
    final grid = Paint()..color = const Color(0x33526665);
    for (double i = 24; i <= 280; i += 32) {
      c.drawLine(Offset(i, 24), Offset(i, 152), grid);
    }
    for (double i = 24; i <= 152; i += 32) {
      c.drawLine(Offset(24, i), Offset(280, i), grid);
    }
    if (foot.dx > b.dx)
      _line(c, b, foot + const Offset(10, 0), 'gray', dash: true);
    final outline = Path()..addPolygon([a, b, vertex], true);
    c.drawPath(outline, Paint()..color = const Color(0xc4c7ebdf));
    c.drawPath(outline, _stroke('teal', 2.5));
    if (first != vertex) {
      _line(c, a, first, 'gray', dash: true);
      _line(c, first, b, 'gray', dash: true);
    }
    _line(c, vertex, foot, 'blue', dash: true);
    c.drawPath(
      Path()..addPolygon([
        foot - const Offset(0, 10),
        foot - const Offset(10, 10),
        foot - const Offset(10, 0),
      ], false),
      _stroke('blue'),
    );
    c.drawCircle(foot, 3, _fill('blue'));
    c.drawCircle(vertex, 5, _fill('teal'));
    _label(c, const Offset(120, 172), '底 6 格', 'teal');
    _label(c, Offset(319, (vertex.dy + 152) / 2), '高 ${t['h']} 格', 'blue');
  }

  void _search(Canvas c, Data t, List values) {
    final found = t['result'] == 'found', missing = t['result'] == 'missing';
    for (var i = 0; i < values.length; i++) {
      final middle = i == t['mid'];
      final keep = i >= t['lo'] && i < t['hi'];
      final x = 30 + 50.0 * i;
      final cell = RRect.fromRectAndRadius(
        Rect.fromLTWH(x - 22, 31, 44, 44),
        const Radius.circular(6),
      );
      final key = middle
          ? 'gold'
          : keep
          ? 'teal'
          : 'gray';
      c.drawRRect(
        cell,
        _fill(
          middle
              ? 'sand'
              : keep
              ? 'mint'
              : 'white',
        ),
      );
      c.drawRRect(cell, _stroke(key, middle ? 2.5 : 1));
      _label(c, Offset(x, 53), values[i].toString(), key, 20);
      if (middle) _label(c, Offset(x, 14), found ? '命中' : '比较', 'gold');
      if (keep) c.drawCircle(Offset(x, 86), 3, _fill('teal'));
    }
    _label(
      c,
      const Offset(180, 106),
      missing
          ? '已排除全部数字'
          : found
          ? '已找到目标'
          : '有圆点的格子还在查找范围内',
      'teal',
      15,
    );
  }

  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.scale(size.width / 360);
    if (step == null) {
      _static(canvas);
    } else if (numbers == null) {
      _triangle(canvas, step!);
    } else {
      _search(canvas, step!, numbers!);
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_Lesson old) =>
      old.diagram != diagram ||
      old.step != step ||
      old.numbers != numbers ||
      old.fontFamily != fontFamily;
}
