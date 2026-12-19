# Authentication and security

## Security objectives

1. OpenStack credentials and tokens never reach browser JavaScript, HTML,
   logs, error pages or audit records.
2. Every request is scoped to an authenticated console session, one cloud and
   one Keystone scope.
3. OpenStack remains the authority for resource permissions. Local state cannot
   grant access to an OpenStack resource.
4. An attacker who obtains a database snapshot does not obtain plaintext
   credentials or reusable session tokens.
5. State-changing requests are protected against cross-site request forgery and
   cross-origin form submission.
6. The blast radius of a compromised cloud registration is limited by explicit
   administrator management and outbound-network controls.

## Keystone authentication

### Initial methods

- **Password authentication** with user name or ID, password, optional user
  domain and requested project/domain scope. This is the first implemented flow.
- **Application credentials** as a second method after the password flow is
  stable. Application credentials are already scoped; project switching does
  not apply to them.

### Flow

1. The sign-in page submits `cloud_id`, credentials and requested scope to the
   server over HTTPS.
2. `console-core::identity` calls Keystone through the `openstack-keystone`
   client and validates:
   - the token response contains `X-Subject-Token`;
   - the token's project/domain scope matches the requested scope;
   - the token expiry is in the future;
   - the service catalog contains the services needed for the requested page.
3. The console creates a local session and stores an encrypted credential
   record needed to refresh or re-authenticate.
4. The browser receives only an opaque session cookie.
5. The sign-in result is audited with cloud, Keystone user ID, project ID and
   outcome; the password and token are never written to the audit record.

Unscoped tokens are accepted only for flows that intentionally need them (for
example, discovering projects available to a user). They cannot access
project-scoped services.

### Project switching

A user can switch to another project authorized by Keystone without creating a
new local console login. The domain layer re-authenticates or re-scopes through
Keystone, then replaces the session's token context and rotates the session ID.
Cached inventory is keyed by project, so switching projects must never show the
previous project's rows.

### Sign-out

Sign-out must:

- delete the local session record;
- clear the session cookie;
- drop the in-memory token cache for that session;
- attempt Keystone token revocation if a revocation endpoint is available;
- remove encrypted credentials when they are no longer needed for another
  active session, unless the user explicitly enabled persistent sign-in;
- write an audit event.

If Keystone revocation fails, the local session is still invalidated and the
failure is recorded for operators.

## Session design

Topcoat provides session primitives with bring-your-own storage; the console
owns authentication policy. The session store is backed by Toasty.

### Cookie and identifier rules

- Cookie name uses the `__Host-` prefix in production (for example
  `__Host-console_session`), with `Secure`, `Path=/`, no `Domain` attribute and
  `HttpOnly`.
- `SameSite=Lax` for normal navigation; state-changing requests additionally
  require a CSRF token.
- The cookie value is a random 256-bit session identifier. The database stores
  only a SHA-256 hash of that identifier, so a database leak does not yield
  usable cookies.
- Session IDs rotate on successful sign-in, project switch and privilege
  change. The old ID is invalidated immediately.
- Idle and absolute timeouts are configurable. The planned defaults are 12
  hours idle and 7 days absolute; expired sessions are rejected and purged by a
  worker.

### Session contents

The local session record stores references and metadata, not raw secrets:

- hashed session ID and CSRF secret;
- Keystone user ID, project ID and domain ID (when scoped);
- cloud connection ID and selected region/interface;
- encrypted credential reference;
- created, last-seen, idle-expiry and absolute-expiry timestamps;
- authentication method and token expiry metadata.

The session token is the session identifier itself; it has no meaning outside
this console.

## CSRF and browser protections

- All state-changing HTML forms carry a synchronizer CSRF token bound to the
  session and verified server-side before the domain call.
- JSON endpoints require the session cookie plus either a CSRF header or an
  authenticated non-browser client token, according to the API authentication
  model chosen for automation. Cookie-authenticated JSON is protected the same
  way as forms.
- Mutating requests check `Origin`/`Referer` against the configured public base
  URL and reject cross-site `Sec-Fetch-Site` values where present.
- Responses set Content-Security-Policy, X-Content-Type-Options, Referrer-Policy,
  frame-ancestors restrictions and HSTS when served over HTTPS.
- Topcoat/asset responses do not allow inline third-party scripts. Assets are
  served from the application origin with content-hashed URLs.
- Login and sensitive action endpoints are rate-limited per source and session
  to slow credential stuffing and brute force.

## Credential and token storage

### Encryption

- Secrets are encrypted with an AEAD cipher (planned: XChaCha20-Poly1305 with
  256-bit keys). Key identifiers are stored alongside ciphertext to support
  rotation.
- The data encryption key is supplied by the environment or a secret manager
  through a dedicated configuration value, never committed to the database or
  source tree. A future deployment guide covers key rotation and re-encryption.
- Additional authenticated data binds ciphertext to its purpose, cloud ID and
  user/session scope so records cannot be transplanted between contexts.
- If a deployment requires FIPS-approved cryptography, AES-256-GCM is the
  alternative; algorithm choice is part of deployment review.

### Retention

- By default, credentials needed to refresh a token are retained only while
  the session is active and deleted at logout or expiry.
- Optional persistent sign-in retains encrypted credentials across browser
  sessions until the user signs out, an administrator revokes access or the
  credential expires.
- Access tokens are cached only in memory for the active session process.
  They are not persisted to disk or browser storage.
- Application-credential secrets follow the same rules as passwords and are
  redacted everywhere.

### Token provider

`console-core` supplies a session-scoped implementation of
`openstack_core::TokenProvider`:

- resolves the cloud connection, region and interface;
- loads/decrypts credentials only when a refresh is required;
- uses `KeystoneAuth` (or its successor) to obtain and cache a token;
- invalidates the cache on a rejected token and retries authentication once
  through the normal domain path;
- never logs the token or includes it in error displays.

## Cloud registration and outbound requests

- Only console administrators may create or modify cloud connections.
- Auth URLs are validated as HTTPS (HTTP allowed only for explicit local
  development), and administrators should be able to restrict allowed hosts
  and ports to reduce SSRF risk from a malicious registration.
- TLS certificate verification is enabled by default. A per-cloud custom CA
  bundle can be configured. Insecure TLS verification is a development-only
  setting and must be refused in production mode.
- Redirects on authenticated OpenStack requests are not followed blindly;
  redirect handling must not forward `X-Auth-Token` to a different host.
- Outbound connections use bounded timeouts and connection pools per cloud.

## Authorization model

| Layer | Responsibility |
|---|---|
| Keystone/OpenStack policy | Authoritative decision for every resource read or action |
| Console access policy | Who may sign in, register clouds and use administrative views |
| Session binding | Restricts every domain call to the session's cloud and project |
| UI affordances | Hide actions that are obviously unavailable; never a security boundary |

The console does not copy OpenStack policy files or attempt to evaluate them
locally. If OpenStack denies an action, the console displays the failure with
its request ID.

## Audit and logging

Audit events include:

- actor (local user/session and Keystone user ID);
- cloud, project and scope;
- action name and target resource identifiers;
- timestamp, outcome and OpenStack request ID;
- sanitized error summary.

Audit events never include passwords, application-credential secrets, bearer
tokens, raw auth headers, private keys or full request bodies for secret-bearing
endpoints. Structured logs use redaction wrappers and tests assert that known
canary secrets never appear in rendered logs.

## Threat summary

| Threat | Mitigation |
|---|---|
| Stolen session cookie | HttpOnly/Secure cookie, hashed server-side ID, rotation, expiry, logout invalidation |
| Database snapshot leak | AEAD-encrypted credentials, hashed session IDs, tokens not persisted |
| CSRF | Synchronizer tokens, Origin checks, SameSite=Lax |
| XSS | Server-rendered escaping, strict CSP, no secret material in browser |
| Credential stuffing | Login throttling, generic sign-in errors, audit of failed attempts |
| SSRF through cloud registration | Admin-only registration, HTTPS validation, optional host allowlist, redirect controls |
| Token leak to logs | Redacted secret types, tracing exclusions, canary tests |
| Cross-project data exposure | Project-keyed cache predicates, project-switch session rotation, isolation tests |
| Privilege escalation through console | No local RBAC mirror of OpenStack; every action checked by Keystone |

## Deferred security work

- External identity provider login (OIDC/SAML) for the console itself.
- Hardware-backed key management and automated envelope-key rotation.
- Fine-grained local console roles beyond administrator/member.
- Multi-factor authentication support beyond what Keystone offers.
