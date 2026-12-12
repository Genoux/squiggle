import json
import pathlib
import subprocess
import sys
import tempfile
import unittest


class Report(unittest.TestCase):
    def check(self, lab, browsers=None):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            steps = "lab\t0\t1\n"
            if lab is not None:
                (root / "lab.json").write_text(lab)
            if browsers is not None:
                steps += "browsers\t0\t1\n"
                (root / "browsers.json").write_text(json.dumps(browsers))
            (root / "steps.tsv").write_text(steps)
            script = pathlib.Path(__file__).with_name("sandbox-report.py")
            run = subprocess.run([sys.executable, script, folder, ""], text=True, capture_output=True)
            self.assertEqual(run.stderr, "")
            return run.returncode

    def test_ready_needs_evidence(self):
        row = dict(app="lab window", label="field", cases=1, placed=1, unplaced=0,
                   exact=1, refused=0, wrong=0, lost=0, broken=0, misplaced=0, p50_ms=5)
        good = json.dumps([row])
        self.assertEqual(self.check(good), 0)
        for invalid in (None, "{}", "[]", "[{}]", "{", json.dumps([dict(row, wrong="0")]),
                        json.dumps([dict(row, placed=0)]), json.dumps([dict(row, unplaced=1)])):
            self.assertEqual(self.check(invalid), 1)
        browsers = [dict(row, app=name) for name in ("Google Chrome", "Zen", "Safari")]
        self.assertEqual(self.check(good, browsers), 0)
        self.assertEqual(self.check(good, browsers[:-1]), 1)


if __name__ == "__main__":
    unittest.main()
