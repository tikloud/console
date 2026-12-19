# ADR 0001: Console architecture on Tokio, Axum, Topcoat and Toasty

- **Status:** Proposed — design phase; subject to the compatibility spike
- **Date:** 2026-12-19

## Context

The `tikloud` organization maintains Rust clients for OpenStack APIs. A
Horizon-style console is needed for everyday project operations. The console
must be Rust-based, use Tokio-team technologies (Axum, Topcoat, Toasty), remain
safe to operate against real OpenStack credentials and not duplicate OpenStack's
authority over resources and permissions.

Key constraints:

- OpenStack APIs are asynchronous and microversioned; generated low-level clients
  expose large raw surfaces and flattened union types.
- Topcoat is a young full-stack framework built on Axum and explicitly warns of
  breaking changes. It solves server-rendered UI, not domain logic or
  persistence.
- Toasty is an async ORM with multiple database backends; SQLite and PostgreSQL
  are the relevant targets here.
- Browser clients must never hold Keystone tokens.
- The console must display fresh-enough data without one OpenStack outage
  blocking every page.

## Decision

### 1. Build a separate application repository

Create `tikloud/console` as a separate application that consumes released
OpenStack client crates. Do not embed the console in client SDK repositories or
copy generated client code into it.

### 2. Use one process with a framework-independent domain layer

Use one Rust process with two crates:

- **`console` (web):** Topcoat pages/components/assets and Axum `/api/v1` plus
  operational routes, sharing middleware and application state.
- **`console-core` (domain):** identity, clouds, encrypted vault, sessions,
  inventory, operations, sync, audit and preferences. It depends on Toasty,
  Tokio and OpenStack clients, but not on Topcoat or Axum.

Both HTML and JSON interfaces call the same domain services. Topcoat is
confined to the web crate so it can be upgraded or replaced without touching
domain logic.

### 3. Treat OpenStack as authoritative and Toasty as local state plus cache

Store locally authoritative records (clouds, sessions, encrypted credentials,
operations, audit, preferences) and a disposable projection of OpenStack
inventory. Cache rows speed up reads and support filtering, but never authorize
an action. Every mutation and permission-sensitive read still goes through the
scoped OpenStack client.

### 4. Keep secrets server-side

Use Keystone for authentication and server-side sessions stored through Toasty.
The browser receives an opaque HttpOnly cookie. Credentials needed for refresh
are AEAD-encrypted with an externally supplied key; access tokens stay in
process memory. CSRF/origin checks protect state-changing requests.

### 5. Use Toasty-backed workers inside the Tokio runtime

Run scheduler, sync, operation-polling and maintenance workers in the same
process. Coordinate work through lease-based Toasty records rather than adding
Redis or another queue for the first release. Keep the job interfaces separate
so an external queue can be introduced if scale requires it.

### 6. Start with five OpenStack services and grow as modules

The first product slice covers Keystone, Nova, Glance, Neutron and Cinder, with
Placement consumed indirectly. Each later service is an isolated module with
its own client tag, routes, sync handler and actions.

### 7. Pin the Tokio-team stack deliberately

Pin exact Topcoat, Axum, Toasty, Tokio and client versions in the lockfile.
Topcoat upgrades are intentional migrations with UI regression checks. The
compatibility spike validates composition, session persistence, database
portability and asset tooling before application code is committed to.

## Consequences

### Positive

- One language, runtime and binary simplify deployment and operational
  reasoning for Rust-standardized teams.
- Topcoat provides server-rendered reactivity and assets without a separate
  JavaScript build pipeline.
- Axum supplies a conventional, middleware-friendly JSON/operational surface
  and shares the same Tokio/Hyper/Tower foundations.
- Toasty gives typed models and migrations for sessions, cache and jobs without
  an external queue.
- A framework-independent domain layer keeps security and business behavior
  testable without rendering.
- Existing typed clients centralize OpenStack auth, endpoint discovery and error
  details.

### Negative and risks

- Topcoat is experimental/pre-1.0; breaking changes and missing auth/background
  job features must be absorbed in the web layer and console-core.
- Dual database support (SQLite/PostgreSQL) requires portable models, queries
  and migration tests; Toasty itself is still evolving.
- A Rust console cannot reuse Horizon's Python plugins or Django ecosystem.
- Caching introduces freshness, invalidation and reconciliation complexity;
  incorrect invalidation could show stale state or hide upstream changes.
- Background sync can add load to small OpenStack installations unless
  concurrency and polling are bounded.
- The single-process design couples web and worker scaling until workers are
  split into separate entry points (future option).

### Mitigations

- Compatibility spike gate before implementation.
- Explicit freshness indicators, targeted refreshes and bounded polling.
- AEAD vault, secret canary tests and security review before accepting real
  credentials.
- Generated clients stay behind intent-level adapters; adding facade methods to
  client repos is preferred over duplicating authorization/URL logic.
- Dependabot and CI cover format, lint, tests, migrations and docs; Topcoat
  major upgrades are not auto-merged.

## Alternatives considered

### Horizon plugin or Django application

Rejected for this project because it would not provide a Rust-native stack or
reuse the Rust clients. Horizon remains the reference for workflows and
terminology.

### Pure Axum API plus a separate SPA

Rejected for the first release because it doubles the language/tooling surface
and requires a JavaScript build and state synchronization layer. Topcoat's
server-rendered model keeps views close to Rust handlers. An optional JSON API
still exists for automation.

### Embed the console in `openstack-rust`

Rejected because client libraries should not depend on a web framework, ORM or
UI components. Keeping the application separate lets consumers use clients
without pulling in the console stack.

### Use SQLite only

Rejected for production multi-instance deployments. SQLite remains the local
development and test default; PostgreSQL is the production target.

### External job queue (Redis, etc.)

Rejected initially to keep deployment small. The lease-based Toasty job model
provides restart safety for the expected workload; the worker interface allows
adding an external queue later.

## Follow-up decisions

- Exact Topcoat/Axum composition mechanism.
- Session middleware implementation details and CSRF token format.
- Vault cipher and key-rotation workflow.
- Toasty schema details and migration tooling.
- API token model for automation.
- Container packaging and deployment artifacts.
