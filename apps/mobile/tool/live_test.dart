// Optional manual run on a development Mac or Linux host. Never in CI.
// The credential file is outside both the project and the app bundle.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:wenxingtu_mobile/session.dart';

void main() {
  final keyFile = Platform.environment['WXT_MOBILE_KEY_FILE'];
  final skip = keyFile == null || Platform.environment['CI'] != null;
  test(
    'DeepSeek via the mobile client and a disposable profile',
    () async {
      final temp = await Directory.systemTemp.createTemp('wxt-live-');
      final s = Session(directory: () async => temp.path);
      try {
        final key = (await File(keyFile!).readAsString()).trim();
        expect(
          await s.configure(
            online: true,
            key: key,
            maxRequests: 6,
            budgetFen: 10,
          ),
          isTrue,
        );
        await s.send('create', text: '春禾', grade: 8);
        expect(s.view['consent'], false);
        await s.send('consent');
        expect(s.view['consent'], true);
        s.addListener(() {
          final d = s.delivery;
          if (d != null) s.acknowledge(d);
        });
        Future<void> ask(String q, {Map<String, dynamic>? ref}) async {
          final count = (s.view['turns'] as List).length;
          await s.send('ask', text: q, reference: ref);
          expect(
            (s.view['turns'] as List).length == count + 1,
            isTrue,
            reason: 'Reviewed delivery missing. Check service availability and budget.',
          );
          final row = (s.view['turns'] as List).last as Map;
          expect((row['answer'] as String).length, greaterThan(8));
          expect(s.view.toString().contains(key), isFalse);
        }

        await ask('为什么三角形面积要除以二，歪一点的三角形也一样吗？');
        final row = (s.view['turns'] as List).last;
        expect(row['diagram']?['id'], 'triangle');
        await ask(
          '和最初相比，现在的面积少了几平方格？为什么？',
          ref: {'source': row['explorationId'], 'state': 't8-2'},
        );
        final answer = (s.view['turns'] as List).last['answer'] as String;
        expect(answer.replaceAll(' ', '').contains('6平方格'), isTrue);
        await ask('二分查找为什么会比挨个找省事，数据多一倍会怎样？');
        expect(
          (s.view['turns'] as List).last['diagram']?['id'],
          'binary-search',
        );
      } finally {
        await s.shutdown();
        await temp.delete(recursive: true);
      }
    },
    skip: skip,
    timeout: const Timeout(Duration(minutes: 3)),
  );
}
