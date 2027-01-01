# Research First

A Claude Code plugin that bases implementation plans on research papers that were actually checked, preferring journals ranked Q1 to Q3, before any code is written.

## How it works

1. In plan mode a short reminder points Claude to the `research-plan` skill. Outside plan mode Claude can pick the skill itself, or call `/research-first:research-plan <what to build>`.
2. Claude searches for papers, verifies each DOI, reads at least the abstract, and writes a *Research basis* table that links decisions to findings.
3. When Claude presents a plan for approval, a hook checks it. The plan is returned if it cites an unverified DOI, a retracted paper, or no paper from a Q1 to Q3 journal.

Two honest ways past the last rule: `NO QUALIFYING PAPER FOUND`, accepted after three different searches, and `QUARTILE NOT VERIFIED`, accepted only while no journal list is installed.

## Journal quartiles: one manual step a year

Scopus gives quartiles only to subscribers. SCImago publishes free quartiles computed from Scopus data, but its site does not serve programs. So:

1. Open <https://www.scimagojr.com/journalrank.php> in a browser and choose **Download data**.
2. Tell Claude to run `research-papers import`. It takes the newest `scimagojr*.csv` from your Downloads folder, or a path you give.

Until then quartiles are UNKNOWN. Claude still checks that papers exist, are not retracted, and that their journal is in the public Scopus title list.

## Command

```bash
research-papers search "code clone detection" --from 2018
research-papers verify 10.1109/tse.2007.70725
research-papers import
research-papers status
```

Needs Python 3.8 or newer, no packages. `OPENALEX_API_KEY` is optional and raises the free daily limit. `RESEARCH_FIRST=0` switches the hooks off, for one project under `env` in its `.claude/settings.json`.

## Privacy

Search words and DOIs go to OpenAlex and Crossref, and ISSNs to Elsevier's public title list. The skill tells Claude to search in general terms without project details. Checked papers and the journal list are kept in `~/.research-first`.

## Limits

- The hook can check that a paper is real, not retracted and where its journal ranks. It cannot check that the paper supports the decision. Read the table.
- A quartile belongs to a journal, not to a paper. The list uses the journal's best category, and the ranking year of the file, not the year of the paper. Scopus's own CiteScore quartiles can differ.
- Much computing research appears in conferences, which mostly have no quartile. They count as supporting evidence only.
- Abstracts are missing for some publishers.
- The hook guards plan mode. Work started without a plan relies on Claude choosing the skill.

## What has been checked

- `python -m unittest discover tests`: 12 offline tests.
- Live on 2027-01-01 against the real services: an invented DOI, a retracted paper and a preprint were all recognised.
- Two real plan-mode sessions (claude-sonnet-5-6). From an ordinary request Claude used the skill and verified 9 papers, and the claims in the plan matched the abstracts. A plan without papers was returned. About 0.31 and 0.08 USD.
- The real SCImago 2025 file: 32,193 rows read without errors, and a plan resting only on a Q4 journal was returned while Q1 and Q3 passed.
- NOT EXECUTED: Linux, macOS, and whether plans become better.

License: [MIT](../engineering-intelligence/LICENSE).
