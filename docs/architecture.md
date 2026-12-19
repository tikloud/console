# Architecture

## Status and requirements

This document describes the intended architecture before implementation. The
technology roles are decided; concrete crate APIs and the Topcoat/Axum
composition mechanism are subject to the compatibility spike.

The architecture must satisfy these requirements:

- one deployable Rust process and binary;
- server-rendered Topcoat pages plus Axum JSON and operational endpoints;
- no OpenStack credentials or tokens accessible to browser JavaScript;
- Toasty persistence for local state and a refreshable inventory cache;
- OpenStack remains authoritative for permissions and resource state;
- the domain layer must not depend on Topcoat or Axum;
- each OpenStack call goes through the typed clients maintained in `tikloud`;
- background work survives process restarts and respects rate limits.

## System context

```text
                         ┌──────────────────────────────┐
  Operator / developer   │           Browser            │
  ─────────────────────► │ Topcoat-rendered HTML + JS   │
                         └──────────────┬───────────────┘
                                        │ HTTPS
                                        ▼
┌─────────────────────────────────────────────────────────────────────┐
│ console process                                                     │
│                                                                     │
│  ┌──────────────────────────┐      ┌────────────────────────────┐   │
│  │ console web crate        │      │ Axum /api/v1 + health       │   │
│  │ Topcoat pages, assets,   │◄────►│ JSON, middleware, auth      │   │
│  │ forms, components        │      │ extraction                  │   │
│  └────────────┬─────────────┘      └─────────────┬──────────────┘   │
│               └──────────────────┬───────────────┘                  │
│                                  ▼                                  │
│  ┌───────────────────────────────────────────────────────────────┐  │
│  │ console-core                                                  │  │
│  │ identity · cloud registry · inventory · operations · sync     │  │
│  │ vault · audit · preferences                                   │  │
│  └───────────┬───────────────────────────────────┬───────────────┘  │
│              │                                   │                  │
│              ▼                                   ▼                  │
│  ┌───────────────────────┐         ┌─────────────────────────────┐  │
│  │ Toasty                │         │ OpenStack clients           │  │
│  │ SQLite / PostgreSQL   │         │ core + keystone/nova/...    │  │
│  └───────────────────────┘         └──────────────┬──────────────┘  │
└─────────────────────────────────────────────────────┼──────────────┘
                                                      │ HTTPS
                                                      ▼
                                      ┌─────────────────────────────┐
                                      │ OpenStack APIs (per cloud)  │
                                      └─────────────────────────────┘
```

## Components

### Web crate (`console`)

Responsibilities:

- Topcoat application shell, page modules, reusable components and assets.
- Request extraction for sessions, CSRF tokens, flash messages and pagination.
- Axum routes for `/api/v1`, `/healthz`, `/readyz` and any operational
  endpoints not owned by Topcoat.
- Tower middleware: request IDs, tracing, security headers, body limits,
  timeouts, concurrency limits and origin checks.
- Translating domain results and errors into HTML views or JSON responses.

Non-responsibilities:

- No direct SQL or Toasty queries.
- No direct OpenStack HTTP calls.
- No token encryption or session issuance logic.
- No business rules about which actions are valid in a resource state.

The web layer calls `console-core` services through explicitly passed
`UserContext` values. It never constructs an OpenStack client ad hoc.

### Domain crate (`console-core`)

Organized by bounded area rather than by framework:

| Module | Responsibility |
|---|---|
| `identity` | Keystone authentication, project scoping and per-session token providers |
| `clouds` | Cloud connection registry, region/interface settings and TLS configuration |
| `vault` | AEAD encryption/decryption, key versioning and credential rotation |
| `sessions` | Session issuance, lookup, rotation, expiry, CSRF secrets and logout |
| `inventory` | Queries over cached resources and mapping to view models |
| `operations` | Validating and submitting actions, recording requests and polling outcomes |
| `sync` | Per-scope refresh planning, scheduling, cursors and backoff |
| `audit` | Append-only local audit events with actor, target and request ID |
| `preferences` | Per-user UI and default-scope preferences |

Domain services accept a connection/transaction handle for Toasty plus the
OpenStack client dependencies they need. They return domain types and
`ConsoleError`, never Topcoat views or Axum responses.

### OpenStack adapter

The existing client crates provide generated low-level APIs, auth providers and
session primitives. `console-core` adds narrow adapter functions that:

- resolve the correct `Session` for a cloud/user/project;
- translate OpenStack error envelopes into `ConsoleError` without losing the
  request ID;
- hide generated type names and flattened union models from views;
- normalize pagination and list results where services differ;
- ensure every mutating call is recorded as an operation.

If a convenience method is missing from a client crate, the preferred fix is to
add a documented facade method there or implement it in the console adapter—not
to copy generated code into this repository.

### Persistence

Toasty maps domain structs to database tables. SQLite is used for local
development and fast tests; PostgreSQL is the production target. Migrations are
owned by `console-core` and run as an explicit deployment step.

The database is split conceptually into:

1. **Local authoritative state:** clouds, sessions, encrypted credentials,
   preferences, jobs, operations and audit events.
2. **Projection/cache state:** inventory resources and sync cursors, always
   replaceable from OpenStack.

See [`data-model.md`](data-model.md).

### Background workers

Workers run inside the same Tokio runtime using a lease-based job/run table in
Toasty. They claim work, call OpenStack with bounded concurrency, persist
results and release leases. There is no Redis or external queue in the initial
design; if scale later requires it, the job interface remains the seam.

See [`synchronization.md`](synchronization.md).

## Dependency rules

```text
console (web)  ──►  console-core  ──►  openstack-* client crates  ──►  openstack-core
      │                   │
      └── Topcoat/Axum     └── Toasty
```

- `console-core` may depend on Tokio, Toasty and OpenStack client crates. It
  must not depend on Topcoat or Axum.
- `console` owns all HTTP/Topcoat types. Domain types must be convertible into
  view models and JSON DTOs at this boundary.
- Both the HTML and JSON surfaces call the same domain methods. Differences in
  validation or audit behavior between them are defects.
- Generated OpenStack models may be used inside adapters; public console
  services expose intent-level structs.

## Key request flows

### Sign-in

1. Browser submits cloud ID, credentials and requested scope over HTTPS.
2. Web layer verifies origin and CSRF context, then calls
   `identity::sign_in`.
3. Domain layer authenticates against Keystone, validates that the returned
   token has the requested project/domain scope and builds an encrypted
   credential record plus a session.
4. A random session ID is stored in a Toasty-backed session record; only an
   opaque cookie reaches the browser. Session ID rotates on successful login.
5. Audit event records the login outcome without secrets.

### Page read

1. Session middleware resolves the opaque cookie to a `UserContext` containing
   the active cloud and project.
2. The page asks `inventory` for a filtered, paginated query from Toasty.
3. If the relevant scope is missing or older than its freshness threshold, the
   domain layer enqueues or wakes a refresh and reports `refreshing`.
4. Topcoat renders cached rows plus a freshness indicator. No OpenStack call is
   required to render an already-fresh page.

### Mutating action

1. Form or JSON request identifies cloud, project, resource and action.
2. Domain service loads the current session token and checks local policy (for
   example, only allow destructive HTML form posts with a valid CSRF token).
3. It submits the OpenStack request through the typed client.
4. On acceptance, it creates an `operation` with the request ID and target,
   marks the cached resource transitional and schedules a targeted refresh.
5. The response redirects to the operation or resource page; JSON returns the
   operation representation. Workers poll until terminal state or timeout.

OpenStack errors at step 3 are recorded on the attempted operation and returned
with status, message and request ID. The cached resource is not modified to
pretend the action succeeded.

### Background refresh

1. A scheduler determines that a cloud/project/resource-type scope needs work.
2. A worker claims a `sync_run` lease from Toasty.
3. Adapters list resources from OpenStack, normalize them and upsert the cache
   in a transaction.
4. Cursors, page state and rate-limit deadlines are stored; transient failures
   reschedule with jittered backoff.
5. A `SyncCompleted` or `SyncFailed` audit/diagnostic record is written.

## Web composition: Topcoat and Axum

Topcoat is built on Axum and provides page routing, server-rendered
reactivity, assets and components. Axum provides the lower-level HTTP layer and
is required for JSON API and operational endpoints.

The target topology is a single server with:

- Topcoat-owned HTML routes and asset routes;
- an Axum-owned `/api/v1` router and health endpoints;
- shared application state and one middleware stack for sessions, request IDs,
  tracing, security headers and limits.

Two implementation shapes are acceptable if they preserve those properties:

1. **Nest an Axum router into the Topcoat server** for `/api` and health routes.
2. **Mount Topcoat as the HTML router inside an Axum router** if Topcoat exposes
   a compatible service/router integration.

The compatibility spike must determine which is supported by the pinned
Topcoat release. If direct composition is awkward, Topcoat API routes may carry
the JSON endpoints, but the domain contract, OpenAPI description and shared
middleware requirements remain. A separate second HTTP server is not desired.

## Error model

Domain errors have stable categories:

| Category | Meaning | Typical HTTP mapping |
|---|---|---|
| `InvalidInput` | Locally detectable invalid form/API input | 400 |
| `Unauthenticated` | Missing/expired session or rejected credentials | 401 / redirect |
| `Forbidden` | OpenStack denied the action or local policy forbids it | 403 |
| `NotFound` | Resource absent from OpenStack or the scoped cache | 404 |
| `Conflict` | Resource state or concurrent update prevents the action | 409 |
| `RateLimited` | OpenStack asked the client to slow down | 429 / 503 with retry hint |
| `UpstreamUnavailable` | Timeout or transport/service failure | 502 / 503 |
| `Unsupported` | Service extension/microversion unavailable | 422 / 501 |

Every OpenStack-originated error carries the service, status, message and
request ID when available. Internal errors may add a correlation ID; they never
include tokens, passwords or raw auth headers.

## Multi-cloud and tenancy

- A cloud connection is a row with a stable ID, independent of its display
  name.
- Cached inventory and sync state are keyed by cloud, project and resource type.
- A local user may have sessions for multiple clouds; the active cloud/project
  is stored in the session and can be switched explicitly.
- No query in `inventory` is allowed without a cloud/project predicate. Tests
  should assert isolation on every list/service method.
- Local console administrators can register clouds, but cannot grant OpenStack
  roles. Enabling console access for a user does not bypass Keystone policy.

## Observability

- Structured `tracing` spans at the web, domain, sync and HTTP-client layers.
- Request ID generated at ingress; OpenStack request IDs stored separately and
  shown to users.
- Metrics (when added) cover request latency, operation outcomes, sync lag,
  queue depth, upstream error classes and rate-limit delays.
- Secrets and raw tokens are excluded from spans, logs and error reports by
  construction in the vault/auth adapters.

## Open questions for the spike

1. Which Topcoat version and router composition pattern support shared Axum
   middleware, a session middleware, and separate `/api/v1` routes?
2. How does Topcoat's session facility integrate with a custom Toasty-backed
   store, and does it support session rotation and sliding expiry as needed?
3. Does Toasty's migration tooling support both SQLite and PostgreSQL with the
   modeled JSON payload fields and composite indexes?
4. Which OpenStack client facade additions are required for login-as-user,
   project switching, revocation and streaming uploads?
5. How should OpenTofu-style external identity be supported if local console
   accounts are not desired? (Deferred; not required for the first slice.)
