# console

A Horizon-style web console for OpenStack, designed around a Rust stack:
**Tokio, Axum, Topcoat and Toasty**.

> **Status: design phase.** This repository currently contains documentation
> only. There is no application code, build configuration, database schema or
> deployment artifact yet. The compatibility spike described in
> [`docs/development.md`](docs/development.md) must happen before implementation
> commitments are treated as final.

## Purpose

`console` is intended to give OpenStack operators and project users a focused
web interface for everyday cloud work: inspect project resources, submit common
lifecycle actions, follow asynchronous operations and understand failures,
without requiring a separate JavaScript application stack.

It is a **client of OpenStack's existing APIs**, not a replacement for any
OpenStack service. It uses the Rust clients maintained under the
[`tikloud`](https://github.com/tikloud) organization and keeps OpenStack as the
source of truth.

The first product slice covers:

- **Keystone** — login, project scope and service catalog
- **Nova** — servers, flavors and server lifecycle actions
- **Glance** — images and image lifecycle actions
- **Neutron** — networks, subnets and routers
- **Cinder** — volumes and snapshots

Placement is used indirectly by Nova and quota views. Additional services become
feature modules after the first slice is stable.

## Technology stack

| Technology | Role in `console` | Notes |
|---|---|---|
| **Tokio** | Async runtime, background synchronization and graceful shutdown | Foundation for the whole process |
| **Axum** | HTTP server foundation, JSON `/api/v1`, health endpoints and Tower middleware | Lives at the web boundary |
| **Topcoat** | Server-rendered reactive HTML UI, routing, assets and components | Early-stage; kept behind the web layer and pinned |
| **Toasty** | Async persistence for sessions, encrypted secrets, inventory cache, jobs, preferences and audit records | PostgreSQL in production, SQLite for local work/tests |
| **OpenStack clients** | Typed calls, authentication, endpoint discovery and error details for OpenStack APIs | Existing repositories in `tikloud` |

Topcoat is built on Axum. The intended deployment is **one process and one
binary** serving both the Topcoat pages and the Axum API surface. The exact
composition mechanism is a compatibility-spike item; see
[`docs/architecture.md`](docs/architecture.md).

## Architecture at a glance

```text
Browser
   │
   ▼
Topcoat pages  ──►  Axum /api/v1 and operational endpoints
   │                         │
   └────────────┬────────────┘
                ▼
        console-core domain layer
   identity · inventory · operations · sync · vault · audit
                │
        ┌───────┴────────┐
        ▼                ▼
   Toasty database   OpenStack APIs
   (cache + state)   (source of truth)
```

- **`console` web crate** — Topcoat views/components, Axum routes, middleware
  and static assets.
- **`console-core` domain crate** — framework-independent services, Toasty
  models and migrations, credential encryption, sync workers and job
  execution.

Topcoat does not appear in the domain layer. OpenStack remains authoritative
for every resource, permission and lifecycle state.

## Documentation

| Document | What it covers |
|---|---|
| [`docs/product-scope.md`](docs/product-scope.md) | Users, MVP capabilities, later modules and explicit non-goals |
| [`docs/architecture.md`](docs/architecture.md) | Components, boundaries, request flows and technology responsibilities |
| [`docs/authentication-security.md`](docs/authentication-security.md) | Keystone login, sessions, CSRF, credential encryption and audit |
| [`docs/data-model.md`](docs/data-model.md) | Toasty entities, cache semantics, multi-cloud isolation and database choices |
| [`docs/synchronization.md`](docs/synchronization.md) | Background refresh, stale reads, operation tracking, retries and rate limits |
| [`docs/web-interface.md`](docs/web-interface.md) | Page map, navigation, resource views, action flows and accessibility |
| [`docs/http-api.md`](docs/http-api.md) | Axum endpoint conventions, errors, pagination and versioning |
| [`docs/development.md`](docs/development.md) | Planned workspace layout, compatibility spike, testing and CI expectations |
| [`docs/deployment.md`](docs/deployment.md) | Process model, configuration, databases, keys, TLS and observability |
| [`docs/decisions/0001-console-architecture.md`](docs/decisions/0001-console-architecture.md) | Architecture decision record for the console design |
| [`SECURITY.md`](SECURITY.md) | Vulnerability reporting and security-sensitive design areas |

## What this repository deliberately does not contain yet

- No Rust source, `Cargo.toml` or lockfile
- No database schema or migrations
- No generated OpenStack client code
- No GitHub Actions workflows or Dependabot configuration
- No container image, Helm chart or deployment scripts

Those arrive only after the design is reviewed and the Topcoat/Axum/Toasty
compatibility spike establishes the constraints recorded in
[`docs/development.md`](docs/development.md).

## Related repositories

| Repository | Relationship |
|---|---|
| [`tikloud/openstack-rust`](https://github.com/tikloud/openstack-rust) | Shared session, token-provider, catalog and error primitives; generator tooling |
| [`tikloud/openstack-keystone-rs`](https://github.com/tikloud/openstack-keystone-rs) | Keystone v3 authentication and raw API surface |
| [`tikloud/openstack-nova-rs`](https://github.com/tikloud/openstack-nova-rs) | Compute API client |
| [`tikloud/openstack-glance-rs`](https://github.com/tikloud/openstack-glance-rs) | Image API client |
| [`tikloud/openstack-neutron-rs`](https://github.com/tikloud/openstack-neutron-rs) | Networking API client |
| [`tikloud/openstack-cinder-rs`](https://github.com/tikloud/openstack-cinder-rs) | Block Storage API client |

The console consumes released client tags; it does not vendor generated clients
or modify them in place.

## Design status

The documents distinguish between:

- **Decided for the design** — constraints and choices this design assumes.
- **Planned** — behavior the implementation should provide, subject to change.
- **Spike-dependent** — details that must be verified against the pinned
  Topcoat, Axum, Toasty and OpenStack client versions before coding begins.

See [`docs/development.md`](docs/development.md) for the spike checklist.

## Contributing and security

Contributions are expected to follow the architecture and scope documents.
Report security issues privately as described in [`SECURITY.md`](SECURITY.md),
not in public issues.

## License

Apache-2.0. OpenStack is a registered trademark of the OpenInfra Foundation.
