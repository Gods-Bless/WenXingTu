"""Negative controls for the offline release checks. Synthetic data only."""
import copy
import runpy
from pathlib import Path
import unittest

rules = runpy.run_path(str(Path(__file__).with_name('release.py')))
check_file = rules['check_file']
check_review = rules['check_review']


class PublicTree(unittest.TestCase):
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
