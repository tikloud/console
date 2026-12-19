# Deployment

## Status

This document describes the intended deployment model before implementation.
No container, Helm chart, systemd unit or migration tooling exists yet.

## Artifact and process model

The application is expected to ship as a single Rust binary with embedded or
packaged Topcoat assets. It serves:

- HTML pages and assets on the public origin;
- Axum `/api/v1` endpoints;
- `/healthz` and `/readyz`;
- background Tokio workers inside the same process.

Topcoat and Axum must share one HTTP listener in the final design (see
[`architecture.md`](architecture.md)). Running a second HTTP server for the API
is not the intended deployment.

SQLite deployments run one application process. PostgreSQL deployments may run
multiple identical replicas behind a load balancer. Sessions, credentials,
caches and jobs live in the database, so sticky sessions are not required for
correctness.

## Supported topologies

### Single-node / local

- One console process.
- SQLite database on a persistent local volume.
- TLS terminated by a reverse proxy in front of the process, or local HTTP for
  development only.
- Suitable for evaluation and small single-operator installations.

### Production with PostgreSQL

- One or more identical console replicas.
- PostgreSQL with backups and a connection pool sized per replica.
- All replicas run workers; database leases prevent duplicate execution.
- Reverse proxy/load balancer terminates TLS and forwards the public host,
  client address and request ID headers according to the trusted-proxy policy.
- Outbound HTTPS access is required to each registered Keystone/OpenStack
  endpoint (or through an operator-approved proxy).

## Configuration model

Configuration is provided through environment variables or a mounted config
file, with secrets referenced separately from committed values. Names are
illustrative and will be finalized with the scaffold.

| Area | Examples | Notes |
|---|---|---|
| Listener | bind address, public base URL | Public URL is used for cookie/origin checks |
| Database | driver, URL, pool size | SQLite path or PostgreSQL URL |
| Encryption | active key ID, key material/secret reference, retired keys | Never place key material in the database or logs |
| Sessions | cookie name, idle timeout, absolute timeout, secure flags | `__Host-` cookie requires HTTPS and Path=/ |
| Proxy | trusted proxy CIDRs, forwarded header mode | Only trust forwarded headers from configured proxies |
| Bootstrap admin | Keystone user IDs or initial bootstrap secret | Used to grant first console administrator |
| Workers | concurrency per cloud/service, poll intervals, lease duration | Safe defaults; tune after observing upstream load |
| Observability | log level/format, metrics address, tracing exporter | Secrets redacted; metrics/internal endpoints bound appropriately |

Per-cloud settings (auth URL, interface, region, CA bundle) live in the
database and are managed through the console, not in environment variables.

## TLS and reverse proxy

- Production requires HTTPS for the public origin. Session cookies are
  `Secure`, `HttpOnly` and `__Host-` prefixed.
- Set the public base URL explicitly; never derive it from an untrusted `Host`
  header for CSRF/origin checks or password-reset-style links.
- Trust `X-Forwarded-*` only when the immediate peer is in the configured
  trusted-proxy list. Otherwise use the socket peer address and scheme.
- Apply HSTS at the TLS-terminating proxy or the application, not both with
  conflicting policies.
- Request body limits must account for image upload streaming and be enforced
  before buffering in memory.
- Timeouts at the proxy must allow long-running uploads if they are supported,
  or uploads should use a dedicated route with explicit limits.

## Database lifecycle

- Migrations are owned by the console and shipped with each release.
- Production runs migrations as an explicit pre-deployment job or controlled
  startup step with a database lock; application replicas must not race to
  migrate.
- Use expand/contract migrations for zero-downtime upgrades: add columns/tables
  first, deploy code that writes both/reads new, remove old structures in a
  later release.
- The database user should own only the console database/schema and should not
  have superuser privileges.
- Back up local authoritative state (clouds, sessions, vault records,
  operations, audit, preferences). Inventory cache may be rebuilt, but backing
  it up reduces cold-start load.

## Encryption keys

- The data-encryption key (or a reference to a secret-manager value) is
  provided at runtime. Losing all copies of the key makes encrypted session
  credentials unrecoverable; sessions must re-authenticate.
- Key rotation adds a new active key ID; new writes use it while existing
  ciphertext remains decryptable with retired keys. A maintenance worker
  re-encrypts records and removes a retired key only when no ciphertext
  references it.
- Database backups and encryption keys must be protected separately so a single
  backup leak does not expose credentials.
- Startup/readiness fails closed if the configured active key is unavailable
  and encrypted state requires it.

## Sessions and key rotation

- Session cookies are opaque; no secrets are stored client-side beyond the
  random identifier.
- Load balancers do not need session affinity.
- Session cleanup runs periodically in workers; reads tolerate expired rows
  until cleanup.
- Rotating the encryption key does not require invalidating sessions; rotating
  the session-signing configuration (if introduced) is documented separately.

## Background workers

- All replicas can run sync, operation and maintenance workers.
- Lease duration should exceed normal upstream latency and be renewed during
  long paged syncs. On graceful shutdown, workers stop claiming new work,
  finish or release current leases and exit within the termination grace
  period.
- Per-cloud concurrency limits are enforced in-process and coordinated through
  persisted cooldowns; operators can tune limits to protect small OpenStack
  installations.
- Clocks on replicas must be synchronized because lease and freshness deadlines
  are time-based.

## Health checks

| Endpoint | Use | Behavior |
|---|---|---|
| `/healthz` | Load balancer liveness | `200` if process is running; no dependency calls |
| `/readyz` | Load balancer readiness, deployment gates | `200` only when database is reachable, migrations are compatible and encryption configuration is usable; `503` otherwise |

OpenStack outages should not fail readiness by default; the console can still
serve cached data and report upstream failures in pages. An optional strict
readiness mode may check critical upstreams if an operator requires it.

## Observability

- **Logs:** structured JSON in production, with request/correlation ID, cloud
  ID, project ID, operation/run ID and OpenStack request ID. Secrets redacted.
- **Metrics:** HTTP request latency/status, login outcomes, sync lag/outcomes,
  queue/lease counts, operation outcomes, upstream error classes and rate-limit
  delays. Expose on an internal listener if the deployment model supports it.
- **Tracing:** optional OpenTelemetry export; sanitize attributes and never
  record auth headers or request bodies for credential endpoints.
- **Audit:** stored in the database and queryable through the console; export
  to an external SIEM is a future integration.

## Capacity planning

Initial sizing should be validated with a representative cloud rather than
assumed. Dominant costs are:

- PostgreSQL connections and inventory row volume (dominated by servers,
  ports/network projections and images per project);
- concurrent OpenStack list calls and polling volume for transitional
  resources;
- image upload streaming bandwidth if enabled;
- per-request token lookup/refresh from encrypted session state.

Scale horizontally with more replicas once database and OpenStack concurrency
limits are understood. Avoid increasing worker concurrency without also
respecting OpenStack API rate limits.

## Backup and disaster recovery

- Restore the database and encryption keys together, then verify `/readyz`.
- After a restore, cached inventory may be stale; trigger refresh for configured
  clouds.
- Sessions restored from backup remain valid until expiry unless revoked;
  administrative revocation and key rotation should be part of incident
  response.
- Document a restore test before treating backups as reliable.

## Upgrade and rollback

- Application and database migrations are released together.
- Because generated OpenStack client versions change independently, release
  notes list the supported OpenStack release and client versions.
- Rollback of the binary may require keeping the previous schema compatible;
  destructive migrations should be deferred to a later release.
- Topcoat upgrades should be deployed with a UI regression check and can be
  rolled back independently of database state unless they require a schema
  change.

## Not yet defined

- Container image build/publishing and Helm charts.
- Exact systemd/container runtime hardening options.
- Multi-region active/active deployment.
- Built-in high-availability for PostgreSQL (use an operator-managed database).
- Network proxy configuration details for outbound OpenStack calls.
