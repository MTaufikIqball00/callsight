---
name: security-audit
description: "Audits code and configuration the user owns for vulnerabilities in authentication, authorisation, input handling, secrets, cryptography, dependencies and infrastructure. Use when asked for a security review or threat model."
allowed-tools: Bash(engineering-intelligence *)
---

# Security audit

CLI: `engineering-intelligence` (on PATH in Bash; otherwise `"${CLAUDE_PLUGIN_ROOT}/bin/engineering-intelligence"`). If it is missing or fails, say so once and continue with Grep and targeted reads.

1. **Scope.** Which components, and static reading only or running tests too. Test only local or explicitly authorised systems. No live exploitation, no third-party hosts.
2. **Map the attack surface.** `INDEX.md` and `map` for entry points, then route definitions, message handlers, file parsers, webhooks, CLIs. List the assets and who may touch them.
3. **Trace untrusted input** from entry point to sink with `query callees` and targeted reads. Ask at each step who has checked identity, permission on this object, and shape.
4. **Check by area** with `${CLAUDE_PLUGIN_ROOT}/references/application-security.md`. For contracts also `blockchain-engineering.md` next to it.
5. **Dependencies.** Use the ecosystem's audit tool if installed (`cargo audit`, `npm audit`, `pip-audit`, `govulncheck`). These contact an advisory service, so tell the user. Without a tool, report versions as NOT_TESTED. Do not recall CVE numbers from memory.
6. **Try to disprove** each finding: a framework default, middleware or database constraint may already stop it.

The index skips secret-looking files by design. `stats` counts them. If one is tracked by Git (`git ls-files`), report its path and that it needs rotation. Never print the value.

## Report

State scope, method and what was not covered. For each finding: severity, `path:line`, how it is exploited and what the attacker needs first, impact, fix, and state (VERIFIED if demonstrated or evident from the code, else INFERRED). An audit that finds nothing shows only that nothing was found in that scope.
