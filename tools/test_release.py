"""Negative controls for the offline release checks. Synthetic data only."""
import copy
import runpy
from pathlib import Path
import unittest
import plistlib
import tempfile
from unittest.mock import patch

rules = runpy.run_path(str(Path(__file__).with_name('release.py')))
check_file = rules['check_file']
check_review = rules['check_review']


class IOSRelease(unittest.TestCase):
    def test_bundle_checks_use_dynamic_exports_and_filter_development_content(self):
        verify = runpy.run_path(str(Path(__file__).with_name('mobile.py')))['verify_iphone']
        with tempfile.TemporaryDirectory() as parent, patch('subprocess.check_output') as command:
            bundle = Path(parent) / 'Runner.app'
            for framework in ['App', 'Flutter']:
                directory = bundle / 'Frameworks' / (framework + '.framework')
                directory.mkdir(parents=True)
                (directory / framework).write_bytes(b'framework')
            info = bundle / 'Info.plist'
            metadata = {'CFBundleIdentifier': 'org.wenxingtu.mobile', 'DTPlatformName': 'iphoneos'}
            info.write_bytes(plistlib.dumps(metadata))
            binary = bundle / 'Runner'
            binary.write_bytes(b'production')
            command.return_value = '0x1  _wxt_call\n0x2  _wxt_free\n'
            verify(bundle)
            self.assertEqual(command.call_args.args[0][1:3], ['dyld_info', '-exports'])
            for path, content in [
                    ('Runner', b'IntegrationTestPlugin'),
                    ('Runner', b'plugins.flutter.io/integration_test'),
                    ('Runner', bytes(Path.home())),
                    ('kernel_blob.bin', b'debug'),
                    ('archive.wxt.json', b'{}'),
                    ('.env', b'fixture'),
                    ('profile.sqlite3-wal', b'data'),
                    ('cache.db-wal', b'data'),
                    ('renamed.bin', b'SQLite format 3\0'),
                    ('renamed.txt', b'{"format" : "wenxingtu.student"}'),
                    ('Info.plist', plistlib.dumps(dict(metadata, DTPlatformName='iphonesimulator')))]:
                with self.subTest(path=path):
                    file = bundle / path
                    original = file.read_bytes() if file.exists() else None
                    file.write_bytes(content)
                    with self.assertRaises(SystemExit):
                        verify(bundle)
                    if original is None:
                        file.unlink()
                    else:
                        file.write_bytes(original)
            command.return_value = '0x1  _wxt_call\n'
            with self.assertRaises(SystemExit):
                verify(bundle)


class PublicTree(unittest.TestCase):
    def test_mobile_source_allowlist_keeps_device_files_out(self):
        for filename in ['android/local.properties', 'android/key.properties',
                         'android/signing.jks','ios/Runner/credentials.plist',
                         'ios/Flutter/Generated.xcconfig', 'ios/Runner/secret.png',
                         'build/test.json', '.dart_tool/package_config.json',
                         'app.apk', 'ios/Native/credentials.json', 'key.mobileprovision']:
            with self.subTest(filename=filename), self.assertRaises(ValueError):
                check_file('apps/mobile/'+filename,b'{}')
        check_file('apps/mobile/ios/Runner/AppDelegate.swift', b'import Flutter')
        check_file('apps/mobile/lib/session.dart', b'// session')
        with self.assertRaises(ValueError):
            check_file('apps/mobile/lib/private.dart', b'sk-'+b'0'*30)

    def test_private_artifacts_and_renamed_files(self):
        for path, data in [
            ('old.wxt.json', b'{}'), ('docs/note.md', b'key: sk-'+b'x'*24),
            ('data/student.json', b'{}'), ('notes.json', b'{"format":"wenxingtu.student"}'),
            ('notes.md', b'/Users/'+b'example/.config/secret'),
            ('notes.md', b'https://my.'+b'feishu.cn/wiki/example'),
            ('log.jsonl', b'{}'), ('docs/config.json', b'SQLite format 3\0'),
            ('docs/images/test.png', b'bad magic'),
        ]:
            with self.subTest(path=path):
                with self.assertRaises(ValueError):
                    check_file(path, data)
        check_file('apps/demo.rs',b'// synthetic example')

    def test_no_approval_by_missing_or_old_record(self):
        review = dict(version='1.0.0', tree_sha256='abc', reviewer='independent-agent',
                      scope='developer-preview', decision='pass', blockers=[],
                      fixed_cases=2, fixed_cases_passed=2, fresh_cases=2, fresh_cases_passed=2,
                      method='CLI', findings='One incorrect result', retest='corrected',
                      limitations='Only offline responses')
        check_review(review, '1.0.0','abc')
        for key, bad in [('version','0.9.0'),('tree_sha256','old'),('reviewer','author'),
                         ('decision','hold'),('blockers',['pending']),('method',''),
                         ('fresh_cases',0),('fresh_cases_passed',1),('fixed_cases_passed',1),
                         ('limitations','')]:
            record = copy.copy(review)
            record[key] = bad
            with self.subTest(key=key):
                with self.assertRaises(ValueError):
                    check_review(record,'1.0.0','abc')


if __name__ == '__main__':
    unittest.main()
