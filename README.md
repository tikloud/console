# Ti Kloud Console

**`console.tikloud.org`** is the planned Ti Kloud web application where
customers manage their **organizations, members, projects and PaaS resources**.

> **Status: milestone 1 implementation.** The repository now contains a Topcoat
> application with Keystone password sign-in, in-memory browser sessions and a
> PostgreSQL-backed asynchronous sign-up/provisioning flow. The application is
> not deployed publicly and several production concerns (persistent sessions,
> a real email provider, a real bot-check provider and checked-in migrations)
> remain outstanding. See [Development](#development) below.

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

## Development

The current authentication milestone intentionally differs from the original
API-only design: Topcoat currently talks to Keystone directly using the
[tikloud `openstack-keystone` client](https://github.com/tikloud/openstack-keystone-rs)
for sign-in and admin provisioning, and owns a Toasty/PostgreSQL database for
sign-up state and PaaS-user ↔ Keystone mappings. No customer passwords or
password hashes are stored there. The original Axum control-plane split remains
the long-term target.

### Prerequisites

- Rust 1.100.1 (pinned by `rust-toolchain.toml`)
- The Topcoat CLI 0.12.1 (`cargo install topcoat-cli`) and Tailwind assets
- PostgreSQL 17 (for example `docker compose up -d postgres`)
- An SSH alias for the devstack host and its admin cloud credentials

### Run locally against devstack

```sh
cp .env.example .env.local
# Fill CONSOLE_PROVISIONER_* from the devstack admin cloud in /etc/openstack/clouds.yaml.
# Keep .env.local untracked; never commit credentials.

# Forward devstack's HTTP endpoint (Keystone lives at /identity).
ssh -N -L 127.0.0.1:8080:127.0.0.1:80 devstack

# In another terminal, bundle Tailwind and start the dev server:
topcoat dev
```

Open <http://127.0.0.1:3000>. On first start the development bootstrap creates
the four Toasty tables (`paas_users`, `email_verifications`, `signups`,
`user_domains`). Verification emails are written to `.dev/outbox/*.eml`; open
the latest message to follow the verification link.

For a manual run without `topcoat dev`:

```sh
topcoat asset bundle
cargo run
```

### What the milestone implements

- Sign-up with email only: after verification and password collection, one
  default domain is reserved per account and named from the email local part
  without a random suffix (`alice.smith+prod@example.org` → display name
  `alice.smith+prod`, Keystone domain name `alice-smith-prod`). Provisioning
  creates the domain, user, default project and roles (`manager` on the
  domain, `member` on the project) asynchronously. The default project is
  derived from the same display name, so `alice.smith+prod` gets the project
  `alice-smith-prod`; additional domains also use their display-name slug for
  both the Keystone domain name and first project. Domain names are checked
  for conflicts before creation, and each domain description carries a
  signup marker so a retry never adopts another tenant's same-named domain.
- Idempotent, resumable provisioning states in PostgreSQL, reverse
  compensation on permanent failure, a password re-entry path if the process
  stops before the Keystone user is created, and a retry action for failed,
  fully compensated signups that reuses the same reservation.
- Default-domain sign-in at `/signin` with email, password and optional
  project: the server resolves the account's active initial domain, so its
  generated Keystone name does not need to be typed. `/signin/domain` keeps the
  full username, password and user-domain form for additional domains.
  Unscoped sessions can list projects and return to the appropriate sign-in
  form to choose one.
- In-memory server-side sessions keyed by a hashed opaque cookie token;
  token-expiry and idle timeouts, periodic sweep and logout.
- Protected proof page showing user, domain, scope, token roles and expiry.
- Signed-in “Create another domain” action reusing the provisioner and domain
  cap.

Passwords are never persisted: they are used for the Keystone request in
memory and dropped. In-memory sessions are lost on restart by design.

### Development checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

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

- Checked-in database migrations (development currently uses Toasty schema push)
- Persistent/shared session storage, a production email provider and a
  production bot-check provider
- Magnum clusters, application credentials, quotas/limits and billing
- CI, Dependabot, deployment configuration or DNS

## License

Apache-2.0. OpenStack is a registered trademark of the OpenInfra Foundation.
Ti Kloud is an independent project and is not an official OpenStack project.
