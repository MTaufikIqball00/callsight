"""python -m unittest discover research-first/tests   (offline, a few seconds)"""
import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import papers as p  # noqa: E402

LIST = ('Rank;Sourceid;Title;Type;Issn;Publisher;SJR;SJR Best Quartile;H index;Total Docs. (2024);Categories\n'
        '1;1;"Good Journal; Series A";journal;"00985589, 1939352X";X;12,5;Q1;300;10;"Software (Q1)"\n'
        '2;2;"Weak Journal";journal;"12345678";X;0,1;Q4;3;10;"Software (Q4)"\n'
        '3;3;"Some Conference";conference and proceedings;"-";X;0,2;-;3;10;"Software"\n'
        '4;4;"New Journal";journal;"87654321";X;0;-;3;10;"Software"\n')


def paper(issn="00985589", **kw):
    return {"doi": "", "title": "T", "year": 2020, "venue": "V", "issn": [issn], "type": "journal-article", "retracted": False,
            "hijacked": False, "open_access": None, **kw}


class Output(io.StringIO):
    def reconfigure(self, **_):
        pass


class Case(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.home = Path(t.name)
        e = mock.patch.dict(os.environ, {"RESEARCH_FIRST_HOME": t.name, "RESEARCH_FIRST": ""})
        e.start()
        self.addCleanup(e.stop)
        p._ranking = None

    def install(self):
        (self.home / "scimagojr.csv").write_text(LIST, encoding="utf-8")
        p._ranking = None

    def run_main(self, *args):
        out = Output()
        with mock.patch.object(sys, "argv", ["x", *args]), contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = p.main()
        return code, out.getvalue()


class Ranking(Case):
    def test_grades(self):
        self.assertEqual(p.grade(paper()), "UNKNOWN")
        self.install()
        self.assertEqual(p.ranking()[0], "2024")
        for want, rec in (("Q1", paper("1939-352x")), ("Q4", paper("12345678")), ("NO QUARTILE", paper("87654321")),
                          ("NOT IN LIST", paper("11111111")), ("NOT A JOURNAL ARTICLE", paper(type="proceedings-article")),
                          ("RETRACTED", paper(retracted=True)), ("SUSPECTED HIJACKED JOURNAL", paper(hijacked=True))):
            self.assertEqual(p.grade(rec), want)

    def test_import_refuses_other_files(self):
        bad = self.home / "x.csv"
        bad.write_text("a;b\n1;2\n", encoding="utf-8")
        code, out = self.run_main("import", str(bad))
        self.assertEqual(code, 1)
        self.assertIn("not a SCImago", out)
        bad.write_text(LIST, encoding="utf-8")
        code, out = self.run_main("import", str(bad))
        self.assertEqual(code, 0, out)
        self.assertIn("3 titles", out)


class Verify(Case):
    def verify(self, crossref, openalex, doi="10.1/Abc"):
        def fetch(url):
            return crossref if "crossref" in url else openalex if "openalex" in url else None
        with mock.patch.object(p, "fetch", fetch):
            return self.run_main("verify", doi.replace("10.1/", "10.1234/"))

    def test_article(self):
        self.install()
        code, out = self.verify({"message": {"title": ["Real <i>paper</i>"], "container-title": ["Good"], "ISSN": ["0098-5589"],
                                             "type": "journal-article", "issued": {"date-parts": [[2021]]}}},
                                {"abstract_inverted_index": {"works": [1], "It": [0]}})
        self.assertEqual(code, 0, out)
        self.assertIn("Real paper (2021)", out)
        self.assertIn("| Q1", out)
        self.assertIn("abstract: It works", out)
        self.assertEqual(p.grade(p.load()["papers"]["10.1234/abc"]), "Q1")

    def test_retraction_notice_from_crossref_alone(self):
        code, out = self.verify({"message": {"title": ["Nice"], "type": "journal-article", "updated-by": [{"type": "retraction"}]}}, None)
        self.assertEqual(code, 1)
        self.assertIn("RETRACTED", out)

    def test_invented_doi_is_forgotten(self):
        p.save({"papers": {"10.1234/abc": paper()}, "searches": []})
        code, out = self.verify(None, None)
        self.assertEqual(code, 1)
        self.assertIn("NOT FOUND", out)
        self.assertEqual(p.load()["papers"], {})

    def test_outage_is_not_a_verdict(self):
        with mock.patch.object(p, "fetch", side_effect=p.urllib.error.URLError("down")):
            code, out = self.run_main("verify", "10.1234/abc")
        self.assertEqual(code, 1)
        self.assertIn("NOT CHECKED", out)
        self.assertEqual(p.load()["papers"], {})


class Plans(Case):
    def why(self, plan, papers=None, searches=()):
        return " ".join(p.problems(plan, {"papers": papers or {}, "searches": [{"topic": s, "time": time.time()} for s in searches]}))

    def test_doi_forms(self):
        text = ("https://doi.org/10.1016/S0140-6736(97)11096-0, (10.1109/TSE.2011.52) [x](https://doi.org/10.1/no) "
                "[y](https://doi.org/10.1145/12.34). | 10.1007/s1-2 | `10.1002/a.b`")
        self.assertEqual(p.dois(text), ["10.1016/s0140-6736(97)11096-0", "10.1109/tse.2011.52", "10.1145/12.34", "10.1007/s1-2", "10.1002/a.b"])

    def test_gate(self):
        self.install()
        good, weak = {"10.1234/a": paper()}, {"10.1234/a": paper("12345678")}
        self.assertEqual(self.why("use 10.1234/a", good), "")
        self.assertIn("not verified: 10.1234/b", self.why("10.1234/a 10.1234/b", good))
        self.assertIn("no cited paper", self.why("use 10.1234/a", weak))
        self.assertIn("no cited paper", self.why("just build it"))
        self.assertIn("retracted", self.why("10.1234/a 10.1234/r", {**good, "10.1234/r": paper(retracted=True)}))

    def test_honest_exits(self):
        self.install()
        plan = "No qualifying paper found"
        self.assertIn("3 different searches", self.why(plan, searches=["a", "a", "b"]))
        self.assertEqual(self.why(plan, searches=["a", "b", "c"]), "")
        self.assertIn("not verified", self.why(plan + " 10.1234/x", searches=["a", "b", "c"]))

    def test_without_a_journal_list(self):
        one = {"10.1234/a": paper()}
        self.assertIn(p.NO_QUARTILE, self.why("10.1234/a", one))
        self.assertEqual(self.why("10.1234/a (quartile not verified)", one), "")
        self.assertIn("no cited paper", self.why("quartile not verified"))


class Hooks(Case):
    def hook(self, event, data, **env):
        r = subprocess.run([sys.executable, str(ROOT / "scripts/papers.py"), "hook", event], input=data if isinstance(data, str) else json.dumps(data),
                           capture_output=True, text=True, encoding="utf-8", env={**os.environ, **env})
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    def test_plan_is_returned_with_a_reason(self):
        ask = {"tool_name": "ExitPlanMode", "tool_input": {"plan": "# Rencana \u2713\nlangsung buat"}}
        out = json.loads(self.hook("plan", ask))["hookSpecificOutput"]
        self.assertEqual(out["permissionDecision"], "deny")
        self.assertEqual(self.hook("plan", ask, RESEARCH_FIRST="0"), "")
        file = self.home / "plan.md"
        file.write_text("langsung buat", encoding="utf-8")
        self.assertIn("deny", self.hook("plan", {"tool_input": {"planFilePath": str(file)}}))

    def test_speaks_only_in_plan_mode_and_survives_junk(self):
        self.assertIn("research-plan", self.hook("prompt", {"permission_mode": "plan"}))
        for data in ({"permission_mode": "default"}, {}, "junk", "[]"):
            self.assertEqual(self.hook("prompt", data), "")
            self.assertEqual(self.hook("plan", data), "")


if __name__ == "__main__":
    unittest.main()
