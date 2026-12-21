# Authentication and security

> **Milestone 1 implementation note.** For the current milestone the Topcoat
> app authenticates users directly against Keystone with username, password
> and user domain, and holds the Keystone token only in an in-memory
> server-side session. The target boundary in this document (Ti Kloud accounts
> via Axum, no Keystone credentials for customers) still applies to production
> and supersedes this temporary direct flow.

## Architecture boundary

- **Topcoat (Console web app, `console.tikloud.org`)** owns the browser
  experience: login/sign-up pages, opaque browser session cookie, CSRF/Origin
  protection, localized UI and server-side calls to the REST API.
- **Axum REST API services** own customer identity data (accounts, password
  hashes, verification/reset tokens), organizations, memberships, roles,
  projects, resources, operations, audit and encrypted OpenStack service
  credentials. They persist through Toasty/PostgreSQL and authenticate Topcoat
  via service-to-service credentials.
- **OpenStack credentials/tokens** exist only inside the Axum control-plane
  layer; they never reach Topcoat or the browser.

## Security objectives

1. Customers authenticate with a **Ti Kloud account**; they never receive
   Keystone credentials, OpenStack tokens or Axum API bearer tokens.
2. Every request is authorized server-side by Axum using current organization/
   project membership and roles. Topcoat only reflects available actions.
3. A database snapshot of Axum/Toasty does not yield plaintext passwords,
   reusable verification/reset tokens, API tokens or OpenStack service
   credentials.
4. A stolen Topcoat browser session is mitigated by HttpOnly/Secure cookies,
   hashed/signed session identifiers, rotation, expiry and revocation.
5. State-changing web requests are protected against CSRF and cross-origin
   submission; Topcoat↔Axum service calls are authenticated and encrypted.
6. Provisioning happens only in Axum workers with least-privilege, encrypted,
   rotatable OpenStack service credentials.
7. Audit logs record who changed what without secrets; customer-facing security
   copy is bilingual French/English and makes no unearned certification claims.

## Ti Kloud accounts (owned by Axum identity API)

- Topcoat presents sign-up/login/verification/reset forms and calls Axum REST
  identity endpoints server-side with service authentication.
- Axum stores accounts and password hashes in Toasty/PostgreSQL:
  - adaptive password hash (planned Argon2id or equivalent reviewed library),
    per-password salt, parameters stored with hash;
  - passwords never logged or returned in API responses beyond validation;
  - minimum length/breached-password checks according to current guidance rather
    than arbitrary composition rules.
- Email verification and password reset use single-use, expiring, random tokens
  stored hashed in Axum; Axum workers send bilingual emails whose links point to
  Topcoat pages on `console.tikloud.org`, which submit the token back to Axum.
- Sign-up/login/reset API responses avoid account enumeration; rate limits apply
  in both Topcoat and Axum per IP/account/email.
- Password reset/change invalidates existing login sessions as defined in the
  API/auth design; Topcoat clears affected browser sessions on notification or
  next API rejection.
- MFA/passkeys, organization SSO/OIDC/SAML and SCIM are later phases; the
  identity boundary should allow an external IdP adapter without changing the
  Ti Kloud account UX.
- **No Keystone login in Topcoat or Axum customer APIs.** Keystone is internal
  infrastructure for OpenStack projects/service accounts.

## Browser sessions (Topcoat)

- Cookie: `__Host-console_session` (or equivalent) with `Secure`, `HttpOnly`,
  `Path=/`, no `Domain`, `SameSite=Lax`; host-only to `console.tikloud.org` over
  HTTPS.
- Session identifier: ≥256 bits random; if server-side storage is used, store
  only a hash/verifier, never the raw cookie value. If Topcoat uses a
  signed/encrypted cookie instead, use reviewed cryptography, rotation and
  minimal claims—no passwords/API tokens/role authority embedded.
- Storage choice (signed/encrypted cookie vs minimal Topcoat session store) is
  validated in the spike. Domain/tenancy tables are never duplicated in Topcoat.
- Rotate browser session ID on sign-in, email verification, password change and
  privilege change; invalidate old session.
- Idle/absolute timeouts configurable (initial targets 12h idle / 7 days
  absolute); expired sessions rejected.
- Session contains minimal UI context: account ID/display info, active
  organization/project IDs, locale and CSRF secret. Roles/authorization are
  revalidated by Axum on sensitive actions; Topcoat does not trust stale role
  claims.
- Sign-out deletes/clears the browser session and calls Axum to revoke the
  server-side login session/token associated with it.
- Account "sign out other sessions" in Axum should notify/invalidate Topcoat
  sessions via shared session version/revocation check or short expiry.

## Topcoat ↔ Axum service authentication

- Topcoat calls Axum server-side over TLS using mTLS or a signed service
  credential; credentials are deployment secrets, rotated and never exposed to
  the browser.
- Each user-initiated call carries explicit actor account ID and active
  organization/project context from the Topcoat session. Axum validates that
  context against its authoritative membership/role data before acting.
- A login/session assertion or token protocol between Topcoat and Axum is
  decided in the Console/API spike. Requirements:
  - browser never receives the Axum service credential or a directly usable API
    bearer token in the first design;
  - logout/revocation/timeout propagates;
  - token/assertion is short-lived, audience/issuer constrained and replay
    resistant;
  - Topcoat cannot assert an arbitrary account ID without a valid authenticated
    login result from Axum.
- CORS is disabled on Axum APIs for browser origins; only Topcoat's server makes
  credentialed calls. Future public API tokens are separate.

## CSRF and browser protections (Topcoat)

- All state-changing HTML forms carry synchronizer CSRF tokens bound to the
  browser session, checked before Topcoat calls Axum.
- Any JSON endpoints used by Topcoat itself require CSRF/origin checks; no
  publicly exposed Console BFF API is planned.
- Mutations validate `Origin`/`Referer` against `https://console.tikloud.org` and
  reject cross-site `Sec-Fetch-Site` values.
- Security headers: CSP, `X-Content-Type-Options: nosniff`, Referrer-Policy,
  frame-ancestors restrictions and HSTS in production.
- Login/sign-up/reset/invitation endpoints rate-limited; Topcoat forms escape
  user/API-supplied text; no raw HTML insertion of untrusted names/descriptions.
- Axum validates all inputs independently; Topcoat validation is only UX.

## Authorization model

| Layer | Responsibility |
|---|---|
| Topcoat browser session | Identifies the signed-in UI session and active context |
| Axum identity API | Authenticates credentials and issues login result/session assertion |
| Axum organization/project API | Authoritative role/tenancy enforcement and resource authorization |
| Topcoat UI | Hides unavailable actions; never a security boundary |

Detailed role matrix is in
[global tenancy documentation](https://github.com/tikloud/tikloud/blob/main/docs/tenancy.md).
Every API endpoint rechecks cross-organization/project access.

## OpenStack and service credentials (Axum only)

- Customers do not possess OpenStack credentials/tokens.
- Axum control-plane modules:
  - map each Ti Kloud project to an isolated Keystone project/tenant and scoped
    service credentials;
  - store service credentials encrypted in a vault/secret store, separate from
    Topcoat;
  - cache OpenStack tokens only in API/worker memory;
  - rotate/revoke credentials on project changes/deletion;
  - use the Rust OpenStack client foundation for all provider calls.
- Topcoat does not import OpenStack client crates or receive credentials.
- Provider errors shown to customers are sanitized; sensitive topology/provider
  details stay in protected Axum logs with request IDs.

## Credential and secret storage

- Axum/Toasty: password hashes, hashed single-use verification/reset tokens,
  hashed API tokens when public API exists, encrypted service credentials/secrets
  (AEAD XChaCha20-Poly1305 planned or AES-256-GCM for FIPS requirements), account
  locale/preferences, audit.
- Topcoat: browser session cookie/CSRF state and service-authentication secrets
  from deployment config; no domain password hashes or OpenStack credentials.
- Encryption key material supplied externally (environment/secret manager), not
  stored in DB/backups together; key IDs support rotation.
- Secrets/tokens never in logs, traces, audit, HTML, URLs (except single-use
  token in email link consumed immediately) or API list responses.

## Email and notifications

- Email sending belongs to Axum API/worker jobs (verification, password reset,
  invitations, operation notices), using bilingual templates and recipient
  locale.
- Links point to `https://console.tikloud.org` Topcoat pages with single-use,
  expiring tokens stored hashed in Axum.
- Rate limits/abuse prevention prevent email bombing; provider credentials are
  deployment secrets; bounce/complaint handling designed before production.

## Audit and logging

Audit events (Axum): actor account ID, organization/project, action, target,
outcome, timestamp, Console request ID, API/control-plane request ID and provider
request ID where relevant. Topcoat logs request/correlation IDs and safe UI
errors but no secrets. Tests use canary secrets to ensure passwords, session
cookies, CSRF tokens, invitation/reset links, API tokens and OpenStack
credentials do not appear in logs/HTML/audit.

## Threat summary

| Threat | Mitigation |
|---|---|
| Credential stuffing/brute force | Rate limits in Topcoat and Axum, generic errors, strong password hashing, MFA later, audit |
| Browser session theft | HttpOnly/Secure `__Host-` cookie, rotation/expiry, revocation, CSRF tokens, minimal session claims |
| CSRF/XSS | Synchronizer tokens, Origin checks, CSP, escaping, no secrets in browser |
| Cross-tenant access | Axum authoritative authorization, explicit tenant context, isolation tests |
| Console web compromise | No OpenStack creds/domain DB in Topcoat; limited service auth; Axum revalidates actor/role context |
| Axum DB/backup leak | Password hashing, hashed tokens, encrypted service creds, separated keys |
| Service-auth credential leak | Secrets in deployment secret manager, mTLS/short-lived/signed service creds, rotation, network restriction |
| Invitation/email link abuse | Single-use expiring hashed tokens bound to email, rate limits, audit |
| Secret leak in logs/errors | Redaction by construction, safe error mapping, canary tests |

## Deferred security work

- Organization SSO/SCIM/domain verification.
- MFA/passkeys and account recovery policy.
- Staff impersonation/support access design (audited, consent-based where
  feasible).
- Billing/payment data security (PCI scope) when billing is designed.
- External penetration test/compliance audits before launch.
- Public API token management/OAuth scopes.
