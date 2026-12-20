# Ti Kloud Console

**`console.tikloud.org`** is the planned Ti Kloud web application where
customers manage their **organizations, members, projects and PaaS resources**.

> **Status: design phase.** This repository contains documentation only. There
> is no Console code, database schema, build configuration, deployment or public
> Console website yet. The design must pass the compatibility spike described
> in [`docs/development.md`](docs/development.md) before implementation starts.

## Product context

Ti Kloud is a managed **PaaS cloud provider based in La Réunion**. Customers use
Ti Kloud through the Console and future platform API; they do not receive
OpenStack credentials or manage raw OpenStack resources.

The Console is:

- a multi-tenant SaaS web application for **Ti Kloud accounts**;
- the place to create organizations, invite members, assign roles, create and
  switch projects, view quotas/usage and deploy/manage PaaS resources;
- **bilingual French + English**, with French as the default customer language;
- backed by **Ti Kloud REST API services built with Axum** for identity,
  tenancy, quotas, provisioning, operations and OpenStack access;
- a **Topcoat** web application, with API services using **Axum + Toasty** on
  Tokio (Toasty persistence belongs to the API services, not Topcoat).

The Console is **not** a Horizon clone, a raw OpenStack dashboard, a Keystone
login screen, the control plane itself, or a billing product in its first
release. Billing is a later phase.

## Planned experience

1. Create a Ti Kloud account and verify the email address.
2. Create or join an organization.
3. Invite members and assign organization/project roles.
4. Create projects and view project overview, quotas and usage.
5. Deploy and manage managed PaaS resources (applications/containers and
   managed databases as the launch catalog is finalized).
6. Follow asynchronous operations, failures and audit activity.
7. Add billing, plans and invoices in a later phase.

The customer-facing language defaults to French and can switch to English. UI
strings and emails are designed for both languages; repository documentation is
maintained in English.

## High-level architecture

```text
Browser — console.tikloud.org (FR / EN)
   │  Ti Kloud browser session (opaque cookie)
   ▼
Console — Topcoat web application
   ├── server-rendered pages, components, forms, assets
   ├── browser sessions, CSRF/Origin checks, localization, UI state
   └── typed REST API client (server-side calls with service auth)
          │
          ▼  HTTP REST + service-to-service authentication
Ti Kloud REST API services — Axum
   ├── identity/accounts, organizations, memberships, invitations, roles
   ├── projects, quotas, usage, operations, audit
   ├── PaaS provisioning orchestrator and background workers
   ├── Toasty ORM → PostgreSQL
   ├── encrypted OpenStack service credentials (never sent to browsers)
   └── Rust OpenStack clients → OpenStack infrastructure
```

Topcoat and Axum are separate responsibilities and do not need to share a
process: **Topcoat is the web application; Axum is the REST API services.**
Topcoat does not own domain tables or call OpenStack directly. The browser
never receives API bearer tokens, Keystone credentials or OpenStack tokens.
The Axum API repository/name is still to be created; this repository documents
the Console web app and the REST API contract it consumes.

See [`docs/architecture.md`](docs/architecture.md).

## Documentation

| Document | Contents |
|---|---|
| [`docs/product-scope.md`](docs/product-scope.md) | Users, workflows, MVP scope, billing-later boundary and non-goals |
| [`docs/architecture.md`](docs/architecture.md) | Topcoat web app, Axum REST API services, Toasty, OpenStack, identity and runtime boundaries |
| [`docs/authentication-security.md`](docs/authentication-security.md) | Ti Kloud accounts, sessions, CSRF, org roles, encryption, audit and threat model |
| [`docs/data-model.md`](docs/data-model.md) | Logical API/Toasty entities owned by Axum services: accounts, organizations, projects, resources, operations, usage, later billing |
| [`docs/synchronization.md`](docs/synchronization.md) | Provisioning orchestration, operations, status polling, quotas/usage refresh and retries |
| [`docs/web-interface.md`](docs/web-interface.md) | Page map, onboarding, org/project navigation, resource views, bilingual UX and accessibility |
| [`docs/http-api.md`](docs/http-api.md) | REST API contract consumed by Topcoat and future public API conventions |
| [`docs/development.md`](docs/development.md) | Planned Topcoat web-app workspace, Axum API boundary, compatibility spikes, i18n and testing |
| [`docs/deployment.md`](docs/deployment.md) | Deployment at `console.tikloud.org`, REST API connectivity, browser sessions, keys and observability |
| [`docs/decisions/0001-console-architecture.md`](docs/decisions/0001-console-architecture.md) | ADR for the Ti Kloud Console architecture |
| [`SECURITY.md`](SECURITY.md) | Vulnerability reporting |

## Related repositories

- [Global Ti Kloud documentation](https://github.com/tikloud/tikloud#documentation)
- [Ti Kloud landing page design](https://github.com/tikloud/landing-page#readme)
- [Rust OpenStack client foundation](https://github.com/tikloud/openstack-rust#readme)

## Not in this repository yet

- Rust source, `Cargo.toml`, migrations, generated assets
- Control-plane implementation
- Billing/payment integrations
- CI, Dependabot, deployment configuration or DNS

## License

Apache-2.0. OpenStack is a registered trademark of the OpenInfra Foundation.
Ti Kloud is an independent project and is not an official OpenStack project.
