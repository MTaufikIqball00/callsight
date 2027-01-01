#!/usr/bin/env python3
"""Find papers and check that they exist, are not retracted, and where they rank.

  research-papers search "<topic>" [--from YEAR] [--limit N]
  research-papers verify <doi> [<doi> ...]
  research-papers import [scimagojr.csv]     default: newest scimagojr*.csv in Downloads
  research-papers status

Standard library only. Search words and DOIs go to OpenAlex, Crossref and the
Scopus title list; nothing else leaves the machine. Results are kept in
~/.research-first (change with RESEARCH_FIRST_HOME).
"""
import argparse
import csv
import json
import os
import re
import shutil
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

GOOD = ("Q1", "Q2", "Q3")
NO_QUARTILE = "QUARTILE NOT VERIFIED"
NO_PAPER = "NO QUALIFYING PAPER FOUND"
MIN_SEARCHES = 3
DAY = 86400


def home():
    return Path(os.environ.get("RESEARCH_FIRST_HOME") or Path.home() / ".research-first")


# --- network -----------------------------------------------------------------

def fetch(url):
    """JSON, or None when the record does not exist. Other failures raise."""
    req = urllib.request.Request(url, headers={"User-Agent": "research-papers/0.1", "Accept": "application/json"})
    for attempt in (0, 1, 2):
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            if e.code not in (429, 500, 502, 503, 504) or attempt == 2:
                raise
        except (urllib.error.URLError, TimeoutError):
            if attempt == 2:
                raise
        time.sleep(1 + 2 * attempt)


def openalex(path, **params):
    key = os.environ.get("OPENALEX_API_KEY")
    if key:
        params["api_key"] = key
    return fetch(f"https://api.openalex.org/{path}?{urllib.parse.urlencode(params)}")


# --- journal ranking ----------------------------------------------------------

def issn(text):
    return re.sub(r"[^0-9X]", "", str(text).upper()).zfill(8)


def read_ranking(path):
    """SCImago's CSV: semicolons, several ISSNs in one cell, decimal commas."""
    with open(path, encoding="utf-8-sig", newline="") as f:
        rows = csv.DictReader(f, delimiter=";")
        names = rows.fieldnames or []
        if not {"Title", "Issn", "SJR Best Quartile"} <= set(names):
            raise ValueError("not a SCImago journal list (columns Title, Issn and SJR Best Quartile expected)")
        year = next((m[1] for n in names if (m := re.search(r"\((\d{4})\)", n))), "?")
        table = {}
        for r in rows:
            entry = {"title": r["Title"], "quartile": (r["SJR Best Quartile"] or "-").strip() or "-",
                     "type": r.get("Type") or "", "categories": r.get("Categories") or ""}
            for i in (r["Issn"] or "").split(","):
                if i.strip(" -"):
                    table[issn(i)] = entry
    if not table:
        raise ValueError("the journal list is empty")
    return year, table


_ranking = None


def ranking():
    global _ranking
    if _ranking is None:
        p = home() / "scimagojr.csv"
        _ranking = read_ranking(p) if p.is_file() else ("", {})
    return _ranking


def journal(issns):
    table = ranking()[1]
    return next((table[i] for i in map(issn, issns) if i in table), None)


def grade(rec):
    """Q1..Q4, or why there is none. Computed on use, so a new list applies at once."""
    if rec["retracted"]:
        return "RETRACTED"
    if rec["type"] != "journal-article":
        return "NOT A JOURNAL ARTICLE"
    if rec.get("hijacked"):
        return "SUSPECTED HIJACKED JOURNAL"
    if not ranking()[1]:
        return "UNKNOWN"
    j = journal(rec["issn"])
    if j is None:
        return "NOT IN LIST"
    return j["quartile"] if re.fullmatch("Q[1-4]", j["quartile"]) else "NO QUARTILE"


# --- what has been checked -----------------------------------------------------

def load():
    try:
        d = json.loads((home() / "checked.json").read_text(encoding="utf-8"))
        return {"papers": dict(d["papers"]), "searches": list(d["searches"])}
    except (OSError, ValueError, KeyError, TypeError):
        return {"papers": {}, "searches": []}


def save(d):
    home().mkdir(parents=True, exist_ok=True)
    tmp = home() / f"checked.{os.getpid()}.tmp"
    tmp.write_text(json.dumps(d, ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(tmp, home() / "checked.json")


def dois(text):
    out = []
    for m in re.findall(r"10\.\d{4,9}/[^\s\"<>|`*\\]+", text):
        m = re.split(r"\]\(|\]", m)[0]
        while m and (m[-1] in ".,;:'" or (m[-1] == ")" and m.count("(") < m.count(")"))):
            m = m[:-1]
        m = urllib.parse.unquote(m).lower()
        if m not in out:
            out.append(m)
    return out


# --- commands -------------------------------------------------------------------

def plain(s):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", s or "")).strip()


def abstract_of(work):
    words = sorted((i, w) for w, at in ((work or {}).get("abstract_inverted_index") or {}).items() for i in at)
    return plain(" ".join(w for _, w in words))


def check(doi):
    q = urllib.parse.quote(doi, safe="/")
    with ThreadPoolExecutor(2) as pool:
        a = pool.submit(fetch, f"https://api.crossref.org/works/{q}")
        b = pool.submit(openalex, f"works/doi:{q}")
        cr = (a.result() or {}).get("message")
        try:
            oa = b.result()
        except (urllib.error.URLError, TimeoutError, ValueError):
            oa = None
    if cr is None:
        # Registered elsewhere (arXiv uses DataCite) or invented.
        if oa is None:
            return None
        return {"doi": doi, "title": plain(oa.get("title")), "year": oa.get("publication_year"), "venue": "", "issn": [],
                "type": "preprint or other", "retracted": bool(oa.get("is_retracted")), "abstract": abstract_of(oa),
                "open_access": (oa.get("open_access") or {}).get("oa_url")}
    title = plain((cr.get("title") or [""])[0])
    notices = [u.get("type", "") for u in cr.get("updated-by") or []]
    source = ((oa or {}).get("primary_location") or {}).get("source") or {}
    date = ((cr.get("issued") or {}).get("date-parts") or [[None]])[0][0]
    return {
        "doi": doi, "title": title, "year": date, "venue": plain((cr.get("container-title") or [""])[0]),
        "issn": [issn(i) for i in cr.get("ISSN") or []], "type": cr.get("type") or "",
        "retracted": bool((oa or {}).get("is_retracted")) or any("retract" in n or "withdraw" in n for n in notices)
        or title.upper().startswith(("RETRACTED", "WITHDRAWN")),
        "hijacked": bool(source.get("is_suspected_hijacked")),
        "abstract": plain(cr.get("abstract")) or abstract_of(oa),
        "open_access": ((oa or {}).get("open_access") or {}).get("oa_url"),
    }


def scopus_listed(issns):
    """True/False from the public Scopus title list; None if it cannot be asked."""
    try:
        for i in issns:
            d = fetch(f"https://api.elsevier.com/content/serial/title/issn/{i}")
            if ((d or {}).get("serial-metadata-response") or {}).get("entry"):
                return True
        return False
    except (urllib.error.URLError, TimeoutError, ValueError):
        return None


def note_missing_list():
    if not ranking()[1]:
        print("note: no journal list, so quartiles are UNKNOWN. Download the CSV from "
              "https://www.scimagojr.com/journalrank.php in a browser, then run: research-papers import")


def verify(args):
    failed = 0
    wanted = [d for a in args.doi for d in dois(a) or [a]]
    for doi in dict.fromkeys(wanted):
        if not dois(doi):
            print(f"{doi}\n  INVALID: not a DOI")
            failed = 1
            continue
        try:
            r = check(doi)
        except (urllib.error.URLError, TimeoutError, ValueError) as e:
            print(f"{doi}\n  NOT CHECKED: {e}")
            failed = 1
            continue
        d = load()
        if r is None:
            d["papers"].pop(doi, None)
            save(d)
            print(f"{doi}\n  NOT FOUND in Crossref or OpenAlex: do not cite it")
            failed = 1
            continue
        g = grade(r)
        if g in ("UNKNOWN", "NOT IN LIST") and r["issn"]:
            r["scopus_listed"] = scopus_listed(r["issn"])
        text = r.pop("abstract")
        r["checked"] = int(time.time())
        d["papers"][doi] = r
        save(d)
        print(f"{doi}\n  {r['title']} ({r['year']})\n  {r['venue'] or '-'} | {r['type']} | {g}"
              + {True: " | title listed in Scopus", False: " | title not listed in Scopus"}.get(r.get("scopus_listed"), ""))
        j = journal(r["issn"])
        if j and j["categories"]:
            print(f"  categories {ranking()[0]}: {j['categories'][:200]}")
        if r["open_access"]:
            print(f"  full text: {r['open_access']}")
        print(f"  abstract: {text[:1800] if text else 'not available; cite this only if you read the full text'}")
        failed |= r["retracted"]
    note_missing_list()
    return int(failed)


def search(args):
    words = re.sub(r"[,|:]", " ", args.topic).strip()
    if not words:
        raise ValueError("empty search")
    flt = f"title_and_abstract.search:{words},type:article|review,is_retracted:false,primary_location.source.type:journal"
    if args.year:
        flt += f",from_publication_date:{args.year}-01-01"
    res = openalex("works", filter=flt, sort="relevance_score:desc", **{"per-page": 50},
                   select="doi,title,publication_year,cited_by_count,primary_location,open_access") or {}
    d = load()
    d["searches"] = [s for s in d["searches"] if s["time"] > time.time() - DAY] + [{"topic": words.lower(), "time": int(time.time())}]
    save(d)
    rows = []
    for n, w in enumerate(res.get("results") or []):
        src = (w.get("primary_location") or {}).get("source") or {}
        if not w.get("doi") or src.get("is_suspected_hijacked"):
            continue
        j = journal(src.get("issn") or [])
        q = j["quartile"] if j else "?"
        rows.append((q if q in GOOD else "Q9", n, q, w, src))
    # Qualifying journals first, otherwise the order of relevance.
    rows.sort(key=lambda r: (r[0] == "Q9", r[1]))
    for _, _, q, w, src in rows[: args.limit]:
        free = " | free full text" if (w.get("open_access") or {}).get("oa_url") else ""
        print(f"{q:3} {w['doi'].replace('https://doi.org/', '')}\n    {plain(w['title'])} ({w['publication_year']}) | "
              f"{src.get('display_name')} | cited {w['cited_by_count']}{free}")
    if not rows:
        print("no journal articles found; try fewer or more general English words")
    else:
        print(f"{min(len(rows), args.limit)} of {(res.get('meta') or {}).get('count', len(rows))} shown. Run verify on the ones you will use.")
    note_missing_list()
    return 0


def import_list(args):
    if args.file:
        src = Path(args.file)
    else:
        found = sorted((Path.home() / "Downloads").glob("scimagojr*.csv"), key=lambda p: p.stat().st_mtime)
        if not found:
            raise ValueError("no scimagojr*.csv in Downloads; give the path")
        src = found[-1]
    year, table = read_ranking(src)
    home().mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, home() / "scimagojr.csv")
    print(f"imported {src.name}: {len({id(v) for v in table.values()})} titles with ISSN, ranking year {year}")
    return 0


def status(_):
    year, table = ranking()
    d = load()
    print(f"journal list: {f'SCImago {year}, {len(table)} ISSNs' if table else 'missing'}")
    print(f"checked papers: {len(d['papers'])}")
    for doi, r in d["papers"].items():
        print(f"  {grade(r):12} {doi} {r['title'][:80]}")
    note_missing_list()
    return 0


# --- hooks ------------------------------------------------------------------------

def problems(plan, d, now=None):
    """Why this plan may not be presented yet; empty when it may."""
    now = now or time.time()
    cited, out = dois(plan), []
    missing = [x for x in cited if x not in d["papers"]]
    if missing:
        out.append("not verified: " + ", ".join(missing) + ". Run `research-papers verify` on them and remove any that is NOT FOUND")
    grades = {x: grade(d["papers"][x]) for x in cited if x in d["papers"]}
    bad = [x for x, g in grades.items() if g in ("RETRACTED", "SUSPECTED HIJACKED JOURNAL")]
    if bad:
        out.append("retracted or hijacked, remove: " + ", ".join(bad))
    if missing or any(g in GOOD for g in grades.values()):
        return out
    upper = plan.upper()
    if "UNKNOWN" in grades.values():
        if NO_QUARTILE not in upper:
            out.append(f"no journal list is installed, so no quartile is known. Write `{NO_QUARTILE}` in the plan and tell the user how to install the list")
        return out
    recent = {s["topic"] for s in d["searches"] if s["time"] > now - DAY}
    if NO_PAPER in upper:
        if len(recent) < MIN_SEARCHES:
            out.append(f"`{NO_PAPER}` needs at least {MIN_SEARCHES} different searches first; {len(recent)} done")
        return out
    out.append("no cited paper is from a verified Q1, Q2 or Q3 journal. Use `research-papers search` and `verify`. "
               f"If honest searching finds none, write `{NO_PAPER}` with the searches made and label those decisions as engineering judgement")
    return out


def hook(args):
    """Never breaks a session: any surprise means saying nothing."""
    if os.environ.get("RESEARCH_FIRST", "").strip().lower() in ("0", "off", "false"):
        return 0
    try:
        data = json.loads(sys.stdin.buffer.read().decode("utf-8", "replace"))
        if args.event == "prompt":
            if data.get("permission_mode") == "plan":
                print("Plan mode: use the research-first:research-plan skill. Base the plan's design decisions on papers checked with "
                      "`research-papers` (Scopus Q1 to Q3 journals first). Plans with unchecked papers are returned.")
            return 0
        plan = (data.get("tool_input") or {}).get("plan") or ""
        file = (data.get("tool_input") or {}).get("planFilePath")
        if not plan and file:
            plan = Path(file).read_text(encoding="utf-8")
        why = problems(plan, load()) if plan.strip() else []
        if why:
            print(json.dumps({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": "research-first: " + "; ".join(why) + "."}}))
    except Exception as e:  # noqa: BLE001
        print(f"research-first hook skipped: {e}", file=sys.stderr)
    return 0


def main():
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8", errors="replace")
    p = argparse.ArgumentParser(prog="research-papers", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("search")
    s.add_argument("topic")
    s.add_argument("--from", dest="year", type=int)
    s.add_argument("--limit", type=int, default=10)
    s.set_defaults(run=search)
    s = sub.add_parser("verify")
    s.add_argument("doi", nargs="+")
    s.set_defaults(run=verify)
    s = sub.add_parser("import")
    s.add_argument("file", nargs="?")
    s.set_defaults(run=import_list)
    sub.add_parser("status").set_defaults(run=status)
    s = sub.add_parser("hook")
    s.add_argument("event", choices=["prompt", "plan"])
    s.set_defaults(run=hook)
    a = p.parse_args()
    try:
        return a.run(a)
    except (OSError, ValueError, csv.Error) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
