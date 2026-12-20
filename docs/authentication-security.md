# Authentication and security

## Security objectives

1. Customers authenticate to Ti Kloud with a **Ti Kloud account**. They never
   receive or handle Keystone credentials, OpenStack tokens or infrastructure
   secrets.
2. Every Console request is scoped to an account and (where applicable) an
   organization/project; authorization is enforced server-side by the control
   plane/domain layer.
3. An attacker with a Console database snapshot does not obtain plaintext
   passwords, reusable session tokens, invitation tokens or OpenStack service
   credentials.
4. State-changing requests are protected against CSRF and cross-origin form
   submission.
5. Provisioning and provider calls happen only in the control plane with
   least-privilege, encrypted, rotated service credentials.
6. Audit logs explain who changed what without storing secrets.
7. Customer-facing security communication is bilingual French/English and never
   overstates certifications or guarantees.

## Ti Kloud accounts

### Sign-up and verification

- Sign-up collects email, password, display name and locale preference (`fr`
  default, `en`).
- Account is unusable for sensitive actions until email is verified through a
  single-use, expiring verification token.
- Responses avoid account enumeration: sign-up/login/reset return generic
  responses for existing/non-existing emails as appropriate; rate limits apply
  per IP/account.
- Passwords are hashed with an adaptive password hash (planned Argon2id or
  equivalent reviewed library) with per-password salt and configuration
  parameters stored with the hash. Passwords never appear in logs.
- Password policy follows current guidance (minimum length, breached-password
  checks if available) rather than arbitrary composition rules.
- Password reset tokens are single-use, short-lived, stored hashed and invalidate
  other sessions as decided/communicated.

### Alternatives and extensions

- **Passkeys/WebAuthn or TOTP MFA**: planned security enhancements; design
  account recovery carefully before enabling.
- **Organization SSO (OIDC/SAML)** and SCIM provisioning: later phase. Accounts
  still map to Ti Kloud users/organization memberships.
- An external OIDC identity provider may replace local password storage as long
  as the product/UX remains Ti Kloud accounts; the auth adapter is a domain
  boundary, not hardcoded into Topcoat views.
- **No Keystone login in the Console.** Keystone exists only behind the control
  plane as the infrastructure identity layer.

## Sessions

Topcoat provides session primitives with bring-your-own storage; Ti Kloud owns
the authentication policy. Sessions are persisted through Toasty.

- Cookie: `__Host-console_session` (or equivalent `__Host-` name) with `Secure`,
  `HttpOnly`, `Path=/`, no `Domain`, `SameSite=Lax`; set on
  `console.tikloud.org` over HTTPS.
- Session identifier: at least 256 bits random; database stores only a SHA-256
  hash so DB leaks do not yield usable cookies.
- Rotate session ID on sign-in, email verification, password change and
  privilege change; invalidate old ID.
- Idle and absolute timeouts configurable (initial planned defaults: 12 hours
  idle, 7 days absolute); expired sessions rejected and cleaned by worker.
- Session stores account ID, active organization/project IDs, roles snapshot or
  reference, locale, CSRF secret/reference and timestamps. Roles are
  re-evaluated from current membership/control plane on sensitive actions, not
  trusted solely from stale session data.
- Sign-out deletes session, clears cookie and drops CSRF/session state.
- Session listing/revocation ("sign out other sessions") is a planned account
  security feature.

## CSRF and browser protections

- HTML forms include a synchronizer CSRF token bound to the session and checked
  server-side before any domain mutation.
- JSON Console endpoints authenticated by cookie require CSRF header/token and
  origin checks. CORS is disabled by default; cross-origin use requires an
  explicit allowlist.
- Mutating requests validate `Origin`/`Referer` against the configured public
  origin (`https://console.tikloud.org`) and reject cross-site
  `Sec-Fetch-Site` values.
- Responses set Content-Security-Policy, `X-Content-Type-Options: nosniff`,
  Referrer-Policy, frame-ancestors restrictions and HSTS in production.
- Login, sign-up, password reset and invitation endpoints are rate-limited per
  source/account/email with generic responses and audit of failures.
- Topcoat views escape untrusted text by default; no raw HTML insertion of
  user/provider-supplied names/descriptions. Rich content/email templates are
  rendered from reviewed templates with context escaping.

## Authorization model

| Layer | Responsibility |
|---|---|
| Ti Kloud account/session | Who is authenticated |
| Organization roles | Manage organization, members, invitations, projects, settings |
| Project roles | Access/manage resources and operations within one project |
| Control plane | Authoritative enforcement of tenancy, quotas and provisioning decisions |
| UI | Hides unavailable actions for clarity; never the security boundary |

Detailed role matrix is in
[global tenancy documentation](https://github.com/tikloud/tikloud/blob/main/docs/tenancy.md).
Cross-organization and cross-project access tests are mandatory for every
query/action.

## OpenStack and service credentials

- Customers do not possess OpenStack credentials or tokens.
- The **control plane** holds OpenStack authentication:
  - per Ti Kloud project, isolated Keystone project/tenant and scoped service
    credentials where possible;
  - service credentials are encrypted at rest and stored in a secret vault
    separate from browser/Console data;
  - tokens are cached only in control-plane memory and never returned in API
    responses;
  - credentials are rotated, revoked on project deletion and never logged.
- Console does not import OpenStack service clients for customer actions; it
  calls the control-plane API using a service-to-service credential/identity
  (mTLS, signed service token or equivalent decided in architecture). The
  control-plane API must validate both the calling Console service and the
  acting user's tenant/role context.
- A compromised Console process must not yield arbitrary cross-tenant access:
  control-plane calls carry explicit constrained context/authorization, not a
  superuser token that can be replayed for any tenant.

## Credential and secret storage

- Ti Kloud passwords: adaptive password hash only, never reversible storage.
- Session IDs and invitation/verification/reset tokens: hashed at rest where
  verification permits; token values only in the delivered link/email.
- Application secrets persisted by Console (if any control-plane/service
  credentials are needed): AEAD encryption (planned XChaCha20-Poly1305, or
  AES-256-GCM for FIPS requirements) with key IDs, external key material and
  associated data binding purpose/tenant.
- Access tokens/service credentials never stored in browser storage or page
  markup.
- Retention: expired sessions/tokens purged; account deletion and organization
  deletion follow documented retention rules.
- Encryption keys are supplied via environment/secret manager, rotated
  separately; DB backups and keys protected independently.

## Cloud/control-plane boundary security

- Console reaches the control plane over TLS with service authentication and
  request context; no direct browser-to-control-plane privileged calls.
- Control-plane URLs/credentials are deployment configuration, not user input;
  customers do not register arbitrary provider/auth URLs, so the Console does
  not expose an SSRF surface through cloud registration.
- Outbound requests from the control plane to OpenStack use allow-listed
  internal endpoints, verified TLS, bounded timeouts and no token forwarding
  across redirects/hosts.
- Provider error messages shown to customers are sanitized; diagnostic details
  with sensitive topology/provider info stay in protected logs.

## Audit and logging

Audit events include actor account ID, organization, project, action, target,
outcome, timestamp, Console request ID and relevant control-plane/provider
request ID. Events cover sign-in/out, password/email changes, invitations and
role/membership changes, project changes, resource actions, support/staff
access and settings changes.

Never log: passwords, password-reset/verification/invitation tokens, session
IDs, CSRF tokens, OpenStack service credentials/tokens, payment data (later), or
raw secret-bearing request bodies. Use structured redaction and canary-secret
tests.

## Email and notifications

- Transactional emails (verification, password reset, invitations, operation
  notices) are bilingual and use configured public URLs (`console.tikloud.org`).
- Links use single-use/expiring tokens; avoid leaking account existence.
- Email provider credentials are deployment secrets; bounce/complaint handling
  is planned before production.

## Threat summary

| Threat | Mitigation |
|---|---|
| Credential stuffing/brute force | Rate limiting, generic errors, MFA later, breach-password checks, audit |
| Session theft | HttpOnly/Secure `__Host-` cookie, hashed IDs, rotation, expiry, revocation |
| CSRF/XSS | Synchronizer tokens, Origin checks, CSP, escaping, no secret data in browser |
| Cross-tenant access | Tenant-scoped queries, control-plane enforcement, isolation tests |
| Console compromise leading to infrastructure access | No OpenStack creds in Console, constrained control-plane auth, least privilege, audit |
| Database/backup leak | Password hashing, hashed tokens/session IDs, encrypted service credentials, separated keys |
| Invitation abuse | Expiring single-use tokens bound to target email, rate limits, audit |
| Secret leak in logs/errors | Redaction by construction, canary tests, safe error mapping |
| Malicious/compromised email link | Single-use expiring tokens, HTTPS, no sensitive data in query beyond token |

## Deferred security work

- Organization SSO, SCIM and domain verification.
- MFA/passkeys and account recovery policy.
- Staff impersonation/support access design (audited, ideally consent-based).
- Billing/payment data security (PCI scope) when billing is designed.
- Automated key rotation/envelope encryption via secret manager.
- External penetration test and compliance audits before launch.
