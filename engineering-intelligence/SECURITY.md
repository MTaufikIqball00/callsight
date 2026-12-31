# Security and privacy

**Local only.** The engine contains no networking code and sends no telemetry. It runs one external program, `git`, with read-only commands, and disables the repository's `core.fsmonitor` setting for them because it can name a program to run. What Claude reads from the index becomes part of your conversation, like any file it reads.

**What is stored.** Paths, fingerprints, sizes, identifiers with line numbers, import specifiers, JavaScript test titles, manifest-derived names, facts you record, and the absolute repository path (in `index.db` only). No source text, comments or literal values.

**Secrets.** These are never opened: `.env*`, key and certificate files, keystores, wallet files, SSH keys, credential and token files, Terraform state and variables, and files in directories such as `.ssh`, `.aws` or `secrets`. Files that contain a private key block are read, recognised and skipped. The path and the reason are recorded, not the content. Facts and import specifiers that look like credentials are refused.

These rules work on names and one content pattern. A secret in an ordinary source file is not detected, though its value would not be stored either. This is not a secret scanner. A source file such as `secrets.py` is indexed on purpose.

**Boundaries.** Links and junctions are not followed. Paths outside the repository are rejected. If `.engineering-intelligence` itself is a link, the engine refuses to use it. SQL uses bound parameters.

**Your data.** Nothing outside `.engineering-intelligence/` is written. A damaged or outdated database is renamed, not deleted, and a damaged one is replaced only with `--rebuild`. Updates are one transaction. File permissions are inherited from the folder; the engine does not tighten them.

**Automatic indexing.** At session start the plugin may create `.engineering-intelligence/` in a Git repository without asking, under the same exclusions. Set `ENGINEERING_INTELLIGENCE_AUTO=0` to prevent it, for example before opening code you do not trust.

**Permissions.** The skills pre-approve `Bash(engineering-intelligence *)` while they are active, and nothing else.

**Untrusted repositories.** File names and identifiers in the output come from the repository and could be written to mislead. Parsers are C libraries reading untrusted input; keep them updated. Run `cargo audit` in `rust-engine/` to check dependencies. It has not been run for this release.

**Licences.** Dependencies use permissive licences (MIT, Apache-2.0, Unlicense, CC0, Zlib, Unicode-3.0). Include their notices if you distribute the binary.
