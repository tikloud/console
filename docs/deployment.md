# Deployment

## Status

Design documentation only. No container, Helm chart, systemd unit, migration
tooling or deployment pipeline exists yet. The Console is intended to run at
**`https://console.tikloud.org`**; the landing page at `https://tikloud.org` is
a separate repository/product.

## Artifact and process model

The Console is expected to ship as a single Rust binary with Topcoat assets,
serving:

- Ti Kloud Console HTML pages and assets on `console.tikloud.org`;
- Axum `/api/v1` Console BFF endpoints;
- `/healthz` and `/readyz`;
- Console-local background workers (email jobs, operation polling, cleanup).

The actual provisioning and OpenStack access happen in the **Ti Kloud control
plane**, reached over a private/service-authenticated connection. Console does
not hold OpenStack service credentials.

SQLite runs one process (local/test). Production uses PostgreSQL and may run
multiple identical replicas behind a load balancer; sessions and jobs live in
the database, so sticky sessions are not required for correctness. Operation
polling must be leased/coalesced to avoid duplicate work across replicas.

## Supported topology

- One or more Console replicas (Rust binary) in a private network segment.
- PostgreSQL (managed/HA preferred) with backups.
- Ti Kloud control plane endpoint reachable over TLS/mTLS/service auth.
- Transactional email provider/SMTP reachable with scoped credentials.
- Reverse proxy/load balancer terminating TLS for `console.tikloud.org` and
  forwarding trusted headers.
- Outbound access only to required services; no direct customer browser access
  to the control plane or OpenStack.

## Configuration

Provided via environment variables or mounted config, with secrets supplied by
the deployment secret manager. Names are illustrative until scaffold exists.

| Area | Examples | Notes |
|---|---|---|
| Public origin | `https://console.tikloud.org`, trusted proxy CIDRs | Used for CSRF/origin, cookie, email links |
| Bind/listener | listen address, request limits, timeouts | Behind reverse proxy |
| Database | PostgreSQL URL, pool size, migration lock | Separate DB/user from control plane if separate |
| Encryption/signing | active key ID + secret material, retired keys | For persisted secrets/tokens where applicable |
| Session | cookie name/domain, idle/absolute timeouts | `__Host-` cookie scoped to console.tikloud.org; HTTPS required |
| Control plane | base URL, service auth credentials/certs, timeout/retry policy | Secret refs; never exposed to browser |
| Email | provider/SMTP endpoint, sender domain, credentials, public base URL | SPF/DKIM/DMARC configured before launch |
| Workers | poll intervals, concurrency, lease duration | Tuned to control-plane limits |
| Observability | log level/format, metrics bind, tracing exporter | Redaction; internal endpoints restricted |

No customer-supplied auth URLs or arbitrary provider endpoints are configured;
the platform/control-plane endpoints are deployment configuration.

## DNS, TLS and cookies

- Production canonical origin: `https://console.tikloud.org`. Landing page and
  docs use separate hostnames; cookie scope is host-only (no parent-domain
  wildcard unless explicitly required for SSO later).
- TLS terminated at the load balancer/reverse proxy; HSTS enabled in production.
- `__Host-` session cookie requires `Secure`, `Path=/`, no `Domain`; set over
  HTTPS. `SameSite=Lax`, `HttpOnly` always.
- Trust `X-Forwarded-*` only from configured proxies; never derive CSRF/origin
  or email links from an untrusted Host header.
- CSP/security headers set consistently at app/proxy; asset pipeline uses
  content-hashed same-origin assets.
- If organization SSO/custom domains are added later, cookie/domain isolation
  must be redesigned and reviewed—do not broaden cookies casually.

## Control-plane connectivity

- Base URL and service authentication (mTLS or signed service credential) are
  configured per environment; secrets rotated and never logged.
- Console forwards actor account ID and organization/project context for every
  customer operation; control plane verifies authorization against its
  authoritative data—Console assertions are not blindly trusted.
- Timeouts/retries are bounded; idempotency keys prevent duplicate provisioning
  on retry. Health checks must not cause mutation.
- A control-plane outage degrades Console data/actions honestly (503/stale
  badges), not by showing empty/fake resource lists.
- Network policy should restrict Console egress/ingress to DB, control plane,
  email provider, observability and package/asset needs.

## Database lifecycle

- Migrations ship with the Console and run as an explicit pre-deploy job/
  controlled startup with a DB lock; replicas do not race migrations.
- Expand/contract migrations for zero-downtime upgrades.
- DB user owns only the Console database/schema, not superuser.
- Back up Console authoritative data (accounts if local identity, sessions
  optional, org/project data if Console-owned, invitations, preferences,
  operations/audit as retained). Control-plane DB has its own backup/DR
  ownership; do not rely on Console backup for platform tenancy/resources.
- Restoring Console DB while control plane has newer state requires refresh/
  reconciliation; projections are disposable.

## Encryption and keys

- Secrets stored by Console (if any) use AEAD with external key material; losing
  keys means those secrets must be recreated/sessions re-authenticated.
- Key rotation: add new active key, decrypt old with retired keys, re-encrypt in
  maintenance worker, remove retired key only when unused.
- Password hashes need no encryption key but require stable hash parameters.
- Keep DB backups and encryption keys separated; readiness fails closed if
  required keys are unavailable.
- Control-plane/OpenStack credentials are not stored in Console; key management
  for them belongs to the control plane.

## Email deliverability and transactional sends

- Configure sender domain authentication (SPF/DKIM/DMARC) for
  `console.tikloud.org`/configured mail domain before production.
- Verification/reset/invitation emails use HTTPS links on the public origin,
  expiring single-use tokens and bilingual templates.
- Bounces/complaints handled with provider webhooks or monitored mailbox;
  avoid sending to unverified/undeliverable addresses repeatedly.
- Rate-limit sends per account/IP and monitor failures; email outage must not
  block sign-in for already verified users unless verification is required.

## Background workers and scaling

- All replicas may run workers; lease-based claiming in Toasty coordinates them.
- Polling/refresh work is coalesced per operation/project to avoid thundering
  herd on control plane.
- Graceful shutdown stops claiming, finishes/releases leases within termination
  grace period.
- Replica clocks synchronized for lease/freshness deadlines.
- Scale web/worker roles together initially; can split entry points later if
  polling/email load requires separate workers.

## Health checks

| Endpoint | Use | Behavior |
|---|---|---|
| `/healthz` | Liveness | `200` if process running; no dependency calls |
| `/readyz` | Readiness/deploy gates | `200` when DB reachable/migrated and required encryption/config valid; optionally critical control-plane reachability as configured; `503` with sanitized reason |

## Observability

- Structured JSON logs with console request ID, account/org/project IDs,
  operation ID, control-plane request ID; no passwords/tokens/email content/
  invitation links/OpenStack credentials.
- Metrics: HTTP latency/status, sign-up/login/reset outcomes, invitation flow,
  operation polling/results, control-plane errors/timeouts, email job outcomes,
  queue/lease counts.
- Optional OpenTelemetry tracing with redaction. Audit events stored in DB and
  queryable; SIEM export later.
- Alerts: control-plane error spikes, email failures, readiness failures,
  provisioning failure rates, auth anomalies/rate limits.

## Capacity and performance

Dominant costs: DB rows for sessions/operations/audit, control-plane polling
frequency, email sends, Topcoat asset/rendering. Start conservative with
worker concurrency and poll rates; scale replicas with DB/control-plane limits.
Avoid polling every active operation per replica without coalescing. Static
assets served with immutable caching where possible.

## Backup and disaster recovery

- Back up Console DB and encryption keys together; test restore and `/readyz`.
- Define RPO/RTO before launch with Ti Kloud business/legal input.
- Restore validation includes account login/session behavior, pending
  operations reconciliation with control plane, email jobs deduplication.
- Customer data/backups must stay within approved La Réunion/EU boundary; DR
  region must be explicitly approved and documented to customers.

## Upgrades and rollback

- Release binary and migrations together; destructive migrations deferred for
  rollback compatibility.
- Topcoat/Toasty/Axum upgrades verified by UI/persistence regression tests;
  rollback binary where schema remains compatible.
- Control-plane API version changes coordinate with Console deployments;
  feature flags can disable unavailable catalog features.
- Bilingual content changes reviewed/published together; broken translations
  are defects.

## Not yet defined

- Container/Helm/systemd packaging and CI/CD pipeline.
- Hosting provider/data-center in La Réunion, network topology and exact DR.
- Payment/billing infrastructure (later phase).
- Public API gateway/token management for Ti Kloud automation (separate from
  Console).
- Organization SSO/custom-domain cookie architecture (later).
