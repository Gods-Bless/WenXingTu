// Reuse the app's own Orbit painter for every launcher and launch image.
// Run manually with flutter test --no-pub tool/icons.dart.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart' show RenderRepaintBoundary;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wenxingtu_mobile/ui/design.dart';

// iOS app icons must be opaque, including the 1024px marketing icon.
// Write lossless PNG colour type 2 using only the Dart SDK.
Future<Uint8List> rgbIcon(ui.Image image) async {
  final pixels = (await image.toByteData(format: ui.ImageByteFormat.rawRgba))!
      .buffer
      .asUint8List();
  final rows = Uint8List((1 + image.width * 3) * image.height);
  var src = 0;
  var dst = 0;
  for (var y = 0; y < image.height; y++) {
    dst++; // Filter type 0
    for (var x = 0; x < image.width; x++) {
      rows[dst++] = pixels[src++];
      rows[dst++] = pixels[src++];
      rows[dst++] = pixels[src++];
      if (pixels[src++] != 255) throw StateError('Transparent app icon');
    }
  }
  Uint8List u32(int n) => (ByteData(4)..setUint32(0, n)).buffer.asUint8List();
  final png = BytesBuilder()..add([137, 80, 78, 71, 13, 10, 26, 10]);
  void chunk(String name, List<int> data) {
    final block = [...ascii.encode(name), ...data];
    var crc = 0xffffffff;
    for (final byte in block) {
      crc ^= byte;
      for (var i = 0; i < 8; i++) {
        crc = (crc >> 1) ^ ((crc & 1) != 0 ? 0xedb88320 : 0);
      }
    }
    png
      ..add(u32(data.length))
      ..add(block)
      ..add(u32(crc ^ 0xffffffff));
  }

  chunk('IHDR', [...u32(image.width), ...u32(image.height), 8, 2, 0, 0, 0]);
  chunk('IDAT', zlib.encode(rows));
  chunk('IEND', []);
  return png.takeBytes();
}

void main() {
  testWidgets('render the local application mark', (t) async {
    final capture = GlobalKey();
    Future<void> paint(String name, int size, {bool launch = false}) async {
      final span = launch ? 96.0 : 80.0;
      await t.pumpWidget(
        RepaintBoundary(
          key: capture,
          child: ColoredBox(
            color: launch ? paper : ink,
            child: Center(child: Orbit(size: span)),
          ),
        ),
      );
      final object =
          capture.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await t.runAsync(() async {
        final ui.Image image = await object.toImage(pixelRatio: size / 100);
        try {
          final png = name.contains('AppIcon.appiconset/')
              ? await rgbIcon(image)
              : (await image.toByteData(format: ui.ImageByteFormat.png))!.buffer
                    .asUint8List();
          await File(name).writeAsBytes(png);
        } finally {
          image.dispose();
        }
      });
    }

    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size.square(100);
    addTearDown(t.view.resetPhysicalSize);
    addTearDown(t.view.resetDevicePixelRatio);
    const res = 'android/app/src/main/res';
    for (final entry in {
      'mdpi': 48,
      'hdpi': 72,
      'xhdpi': 96,
      'xxhdpi': 144,
      'xxxhdpi': 192,
    }.entries) {
      await paint('$res/mipmap-${entry.key}/ic_launcher.png', entry.value);
    }
    const assets = 'ios/Runner/Assets.xcassets';
    for (final section in ['LaunchImage.imageset', 'AppIcon.appiconset']) {
      final root = '$assets/$section';
      final config = jsonDecode(File('$root/Contents.json').readAsStringSync());
      for (final icon in config['images']) {
        final scale = int.parse(icon['scale'][0]);
        final launch = section.startsWith('Launch');
        final span = launch ? 88 : double.parse(icon['size'].split('x').first);
        await paint(
          '$root/${icon['filename']}',
          (span * scale).round(),
          launch: launch,
        );
      }
    }
  });
}
