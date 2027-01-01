"""Offline simulator protocol tests. No credential, device or network required."""
import io
import json
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import Mock, patch

runner = runpy.run_path(str(Path(__file__).with_name("iphone_teaching.py")))
review = runner["review"]


class Dialogue(unittest.TestCase):
    def test_plan_and_limits(self):
        for grade, count in [(1, 1), (8, 23), (12, 42)]:
            payload, tags = runner["dialogue_plan"](grade, count)
            self.assertEqual(json.loads(payload), [
                {"id": "live", "grade": grade, "dialogue": True, "questions": [None] * count}
            ])
            self.assertEqual(tags[-1], f"live-{count}")
        for args in [(0, 1), (13, 1), (6, 0), (6, 43)]:
            with self.assertRaises(ValueError):
                runner["dialogue_plan"](*args)

    def test_batch_fixtures_still_use_static_questions(self):
        for fixture in ["core", "independent", "additional", "judgment", "transfer", "followup"]:
            payload, tags = runner["fixture"](fixture)
            groups = json.loads(payload)
            self.assertFalse(any(group.get("dialogue") for group in groups))
            self.assertFalse(any("criteria" in group or "name" in group for group in groups))
            self.assertEqual(len(tags), sum(len(group["questions"]) for group in groups))

    def test_judgment_rubrics_match_the_replay(self):
        for group, suffix, count in [
            ("judgment", "", 42), ("transfer", "-transfer", 42), ("followup", "-followup", 12),
        ]:
            path = runner["ROOT"] / "evals" / f"iphone-judgment{suffix}.json"
            original = json.loads(path.read_bytes())
            payload, tags = runner["fixture"](group)
            self.assertEqual(len(tags), count)
            plan = json.loads(payload)
            self.assertEqual(len(original), len(plan))
            for item, sent in zip(original, plan):
                self.assertEqual(sent, {k: item[k] for k in ("id", "grade", "questions")})
                self.assertEqual(len(item["criteria"]), len(item["questions"]))
                self.assertTrue(all(text.strip() for text in item["criteria"]))

    def test_follow_up_and_interruption(self):
        for follow_up in ["换个话题", "", "sk-" + "x" * 24]:
            with self.subTest(follow_up=bool(follow_up)), tempfile.TemporaryDirectory() as root:
                directory = Path(root)
                output = directory / "out"
                output.mkdir()
                payload, tags = runner["dialogue_plan"](8, 2)
                process = Mock()
                process.wait.return_value = 0
                (directory / "waiting-live-1").touch()
                (directory / "snap").write_text("draft")
                screen = io.StringIO()

                turns = iter(enumerate(["第一问", follow_up]))

                def advance(delay):
                    self.assertFalse((directory / "snap").exists())
                    i, expected = next(turns)
                    question = (directory / ("next-" + tags[i])).read_text()
                    self.assertEqual(question, expected)
                    if i:
                        self.assertIn("回答1", screen.getvalue())
                    row = {"tag": tags[i], "answer": f"回答{i+1}\x1b[31m", "http": [200],
                           "topVisible": True, "pending": False}
                    with (directory / "answers").open("a") as file:
                        file.write(json.dumps(row) + "\n")
                    (directory / ("done" if i else "waiting-live-2")).touch()

                process.poll.side_effect = [None, None, None]
                env = dict(handshake=Mock(return_value=directory), provide=Mock(), sim=Mock())
                with patch.dict(review.__globals__, env), patch("sys.stdout", screen), \
                        patch("sys.stdin", io.StringIO("第一问\n" + follow_up)), \
                        patch("time.sleep", side_effect=advance):
                    def run():
                        review(process, "", "", output, payload, tags, b"", dialogue=True)

                    if follow_up == "换个话题":
                        run()
                        self.assertIn("回答2", screen.getvalue())
                        self.assertTrue((directory / "saved").is_file())
                    else:
                        with self.assertRaises(ValueError if follow_up else RuntimeError):
                            run()
                        self.assertFalse((directory / "next-live-2").exists())
                    self.assertNotIn("\x1b", screen.getvalue())
                    self.assertEqual((directory / "answers").read_bytes(),
                                     (output / "answers").read_bytes())


if __name__ == "__main__":
    unittest.main()
