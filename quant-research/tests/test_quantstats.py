"""python -m unittest discover quant-research/tests   (standard library, a few seconds)"""
import json
import math
import random
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import quantstats as q  # noqa: E402


def run(text, *args):
    return subprocess.run([sys.executable, str(ROOT / "scripts/quantstats.py"), "-", *args], input=text, capture_output=True, text=True)


class Statistics(unittest.TestCase):
    def setUp(self):
        self.r = random.Random(7)

    def noise(self, n, mean=0.0):
        return [self.r.gauss(mean, 0.01) for _ in range(n)]

    def test_known_values(self):
        m, sd, g, k = q.moments([1, 2, 3, 4])
        self.assertAlmostEqual(m, 2.5)
        self.assertAlmostEqual(sd, math.sqrt(5 / 3))
        self.assertAlmostEqual(g, 0)
        self.assertAlmostEqual(k, 1.64)
        self.assertAlmostEqual(q.max_drawdown([0.1, -0.5, 0.2, -0.1]), 0.5)
        self.assertAlmostEqual(q.newey_west_t([1, 2, 3, 4], 0), 2.5 / math.sqrt(5 / 16))

    def test_psr_rejects_five_percent_without_skill(self):
        hits = sum(q.analyse(self.noise(250))["psr"] > 0.95 for _ in range(2000))
        self.assertAlmostEqual(hits / 2000, 0.05, delta=0.015)

    def test_deflation_corrects_for_picking_the_best(self):
        raw = deflated = 0
        for _ in range(200):
            best = max((self.noise(120) for _ in range(20)), key=lambda x: sum(x) / q.moments(x)[1])
            raw += q.analyse(best)["psr"] > 0.95
            deflated += q.analyse(best, trials=20)["deflated_sharpe"] > 0.95
        self.assertGreater(raw / 200, 0.5)
        self.assertLess(deflated / 200, 0.06)

    def test_expected_best_matches_simulation(self):
        for n in (10, 100):
            sim = sum(max(self.r.gauss(0, 1) for _ in range(n)) for _ in range(4000)) / 4000
            self.assertAlmostEqual(q.expected_best(n, 1), sim, delta=0.06)

    def test_newey_west_handles_overlap(self):
        naive = robust = 0
        for _ in range(500):
            e = self.noise(404)
            x = [sum(e[i:i + 5]) for i in range(400)]
            naive += abs(q.newey_west_t(x, 0)) > 1.96
            robust += abs(q.newey_west_t(x, 10)) > 1.96
        self.assertGreater(naive / 500, 0.25)
        self.assertLess(robust / 500, 0.13)

    def test_min_track_record_is_where_psr_reaches_confidence(self):
        n = q.min_track_record(0.05, -0.5, 6)
        self.assertAlmostEqual(q.psr(0.05, n, -0.5, 6), 0.95, places=9)
        self.assertEqual(q.min_track_record(-0.1), math.inf)

    def test_purged_folds_never_share_a_label_period(self):
        for h, emb in ((1, 0), (5, 0), (5, 3)):
            seen = []
            for train, test in q.purged_folds(103, 4, h, emb):
                used = {j for i in test for j in range(i, i + h)}
                self.assertFalse(used & {j for i in train for j in range(i, i + h)})
                after = [i for i in train if i > test[-1]]
                if after:
                    self.assertEqual(after[0], test[-1] + h + emb)
                seen += test
            self.assertEqual(seen, list(range(103)))


class CommandLine(unittest.TestCase):
    def test_reads_header_and_column(self):
        self.assertEqual(json.loads(run("ret\n0.01\n-0.02\n0.03\n", "--json").stdout)["observations"], 3)
        r = run("date,ret\na,0.01\nb,-0.02\nc,0.03\n", "--column", "ret", "--json")
        self.assertEqual(json.loads(r.stdout)["observations"], 3)

    def test_refuses_bad_input(self):
        for text, args in (("", ()), ("0.01\nx\n0.02\n", ()), ("0.01\nnan\n0.02\n", ()), ("a,b\n1,2\n", ()),
                           ("0.01\n0.01\n0.01\n", ()), ("0.01\n0.02\n0.03\n", ("--trials", "0"))):
            r = run(text, *args)
            self.assertNotEqual(r.returncode, 0, text)
            self.assertNotIn("Traceback", r.stderr)


class Files(unittest.TestCase):
    def test_skills_point_to_existing_files_and_use_every_reference(self):
        skills = list(ROOT.glob("skills/*/SKILL.md"))
        text = "".join(p.read_text(encoding="utf-8") for p in skills)
        cited = set(re.findall(r"\$\{CLAUDE_PLUGIN_ROOT\}/([\w./-]+\w)", text))
        for c in cited:
            self.assertTrue((ROOT / c).exists(), c)
        for p in ROOT.glob("references/*.md"):
            self.assertIn(f"references/{p.name}", cited)
        for p in skills:
            self.assertIn(f"\nname: {p.parent.name}\n", p.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
