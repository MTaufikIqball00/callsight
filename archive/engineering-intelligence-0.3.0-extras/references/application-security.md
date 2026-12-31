# Application security checklist

**Authentication.** Slow salted password hashing (Argon2id, scrypt, bcrypt). Rate limits on login, reset and one-time codes. Single-use expiring reset tokens. No account enumeration. Multi-factor for privileged users.

**Sessions and tokens.** Rotate at login and privilege change. HttpOnly, Secure, SameSite cookies. JWT: fixed algorithm, verify issuer, audience and expiry, plan for revocation. CSRF protection for cookie-authenticated writes. OAuth: state, PKCE, exact redirect match.

**Authorisation.** Deny by default. Object-level check on every identifier from the client. Function-level check on admin routes. Mass assignment: allow-list writable fields. Tenant isolation in every query and cache key.

**Injection.** Parameterised SQL, including `ORDER BY` and identifiers through allow-lists. No shell with user input; pass argument arrays. Contextual output encoding for HTML. Templates never built from input. Path joins checked after resolution. Safe deserialisation only. Server-side requests: allow-list hosts, block internal addresses after DNS resolution and on redirects.

**Cryptography.** Established library, authenticated encryption, unique nonces, cryptographic randomness, constant-time comparison, TLS verification on, a way to rotate keys.

**Secrets.** Not in code, image layers, logs, client bundles, URLs or error reports. History counts: a removed secret still needs rotation.

**Files.** Size, count and type limits, generated names, stored outside the web root, archive traversal and decompression bombs.

**Dependencies.** Lock file committed, audit tool run, unmaintained or misspelled packages, install scripts, pinned CI actions.

**Infrastructure.** Debug off, restrictive CORS (never reflect the origin with credentials), security headers, private storage, least-privilege roles, containers not root, management ports closed.

**Logging.** Security events recorded with actor and target, no credentials or personal data, input neutralised.

**AI features.** Prompt injection through retrieved content, tool permissions, output used as code, SQL or HTML, data crossing tenants.

**Severity** combines impact with reachability: who can reach it, what they need first, how reliably it works. Explain it in words; a score without reasoning helps nobody.
