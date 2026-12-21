# Deployment

> **Milestone 1 implementation note.** This document describes the target
> deployment. The current development application is not deployed. It uses
> an in-memory session store, Toasty schema push instead of migrations, a file
> email sink and a development bot check; these must be replaced before
> production. Production cookie settings require HTTPS (`CONSOLE_COOKIE_SECURE=true`).

## Status

Design documentation only. No container, Helm chart, systemd unit, migration
tooling or deployment pipeline exists yet. The Console Topcoat web application
is intended to run at **`https://console.tikloud.org`**. The Ti Kloud REST API
services (Axum + Toasty/PostgreSQL) are a separate service/repository to be
created and deployed independently.

## Deployment split

| Component | Repository | Runtime | Persistence |
|---|---|---|---|
| Console web app | `tikloud/console` | Rust/Tokio + **Topcoat** | Browser session cookie/minimal session store (decision in spike); no domain DB |
| Ti Kloud REST API services | API repo TBD | Rust/Tokio + **Axum** + workers | Toasty → PostgreSQL; vault for OpenStack credentials |
| OpenStack | infrastructure | Existing OpenStack 2026.2 | — |

Topcoat and Axum do not need to share a process. Topcoat calls the API over
HTTPS with service authentication. The API is not exposed to browsers in the
first architecture.

## Console Topcoat web app deployment

### Artifact and topology

- One Rust binary with Topcoat assets serving HTML, form handlers, static assets
  and its own `/healthz`/`/readyz` (web/session health only).
- Stateless or near-stateless replicas behind a reverse proxy; if Topcoat uses a
  local session store, replicas share that store or use signed/encrypted cookies
  so no sticky sessions are required.
- Browser session cookie `__Host-` scoped to `console.tikloud.org`, `Secure`,
  `HttpOnly`, `SameSite=Lax`, over HTTPS.
- No direct database connection to the Axum/Toasty PostgreSQL.
- No OpenStack network access/credentials.

### Configuration

| Area | Examples | Notes |
|---|---|---|
| Public origin | `https://console.tikloud.org`, trusted proxies | Used for CSRF/Origin, cookie, links in pages/emails |
| Session | cookie name, idle/absolute timeouts, signing/encryption keys or minimal store | External key material; rotate |
| API client | Axum REST API base URL, mTLS cert/key or signed service credentials, timeout/retry | Service auth secret refs; never exposed to browser |
| UI/i18n | default locale `fr`, supported `fr`/`en`, asset settings | English repository docs; customer UI bilingual |
| Security headers | CSP, HSTS, frame-ancestors, limits | Set at app/proxy consistently |
| Observability | logging/metrics/tracing | Redaction; request IDs propagated to API |

### TLS, DNS and cookies

- `console.tikloud.org` TLS at load balancer/reverse proxy; HSTS production.
- No wildcard cookie across `*.tikloud.org` by default; landing page
  (`tikloud.org`) cannot read Console session cookies.
- Trust `X-Forwarded-*` only from configured proxies; never derive CSRF/origin
  or email links from untrusted Host headers.
- CSP/security headers; same-origin content-hashed assets.

## Axum REST API services deployment (separate repo)

- Internal API base URL reachable only from Console/worker network(s) or via
  authenticated gateway. Public automation API (future) may be exposed on a
  separate hostname with API-token auth; not required initially.
- Axum replicas behind internal load balancer; service-to-service mTLS or signed
  credentials verified.
- Toasty/PostgreSQL migrations explicit pre-deploy job with locking; expand/
  contract for rolling deployments. DB user has only API schema privileges.
- Provisioning/operation workers may run inside API deployment or as a separate
  worker deployment sharing the API domain code/DB. Lease-based jobs survive
  restarts; graceful shutdown releases/renews leases.
- Encrypted OpenStack service credentials in a vault/secret store; encryption
  keys external to DB/backups; rotation/re-encryption workflow.
- Outbound network access to OpenStack endpoints via Rust clients; no customer
  browser reaches OpenStack directly.

## Control-plane connectivity

- Console→API requests use TLS + service auth; propagate actor account ID and
  active organization/project context; API verifies roles/tenancy itself.
- API error contract codes/messages/request IDs map to localized Topcoat pages.
- API outage: Topcoat shows service-unavailable/degraded state with retry; no
  fake empty lists. API timeouts/retries bounded; mutating calls use idempotency
  keys.
- Login assertion/session protocol (Topcoat↔API) uses short-lived, constrained
  credentials; logout/revocation propagates.

## Database, backups and residency

- API owns PostgreSQL backups containing accounts, organizations, projects,
  operations, audit, usage and encrypted service credentials. Back up encryption
  keys separately; test restore.
- Console session store (if any) backed up separately or treated as disposable
  (users re-authenticate); keys/signing material protected.
- Production data/backups must remain in the approved La Réunion/EU environment;
  exact topology/DR requires legal/technical approval before launch.
- API DB restore requires reconciliation of in-flight operations with OpenStack;
  worker leases/state should recover safely.

## Email

Email sending is an Axum API/worker responsibility (verification/reset/
invitations/operations). API deployment configures SMTP/provider credentials,
sender domain SPF/DKIM/DMARC and bilingual templates. Links point to
`console.tikloud.org`. Console Topcoat does not send email directly.

## Health checks and observability

- **Console Topcoat:** `/healthz` liveness; `/readyz` checks required web config/
  session keys and optionally API reachability per policy. No direct DB check.
- **Axum API:** `/healthz`; `/readyz` DB migrations/reachability, vault/key
  config, worker health; OpenStack outages degrade features rather than always
  failing readiness.
- Structured logs in both with request/correlation ID, actor/org/project IDs,
  operation ID; no passwords/cookies/CSRF/invitation links/API service
  credentials/OpenStack tokens.
- Metrics: web latency/status/session errors, API latency/errors, operation
  outcomes, worker queue/lease health, email jobs, auth/rate-limit events.
- Alerts for API/DB/email failures, readiness, provisioning failure rates,
  auth anomalies.

## Capacity and scaling

- Topcoat scales horizontally for page/asset/form traffic; API scales
  independently for requests/workers. Avoid polling every active operation per
  Topcoat or API replica without coalescing via API rate limits/caching.
- DB cost dominated by accounts/organizations/projects/audit/operations/usage;
  worker concurrency tuned to OpenStack limits.
- Static assets cached immutably; HTML short cache.

## Upgrades and rollback

- Console and API deploy independently with versioned API contract; additive API
  changes within `/api/v1`, breaking changes coordinated via `/api/v2` or
  dual-read periods.
- Topcoat upgrades verified with UI/accessibility/JSON contract regression tests;
  roll back binary/assets independently of API DB.
- API migrations expand/contract; rollback binary where schema remains
  compatible.
- Bilingual public copy changes reviewed/published together; repository docs
  remain English.

## Not yet defined

- Axum API repository/name, hosting and public API gateway.
- Container/Helm/systemd packaging and CI/CD.
- La Réunion hosting partner/network/DR and exact RPO/RTO.
- Topcoat session storage mechanism and key management details.
- Billing/payment infrastructure (later phase).
- Organization SSO/custom-domain cookie architecture (later).
