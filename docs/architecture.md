# Architecture

## Status

Design phase. This document describes the planned Console at
`console.tikloud.org` before implementation. The Tokio/Axum/Topcoat/Toasty roles
are chosen; exact Topcoat/Axum composition and the Console/control-plane
deployment split are validated in the compatibility spike or early
implementation.

## Requirements

- Customer web application for **Ti Kloud accounts, organizations, members,
  projects and managed PaaS resources**.
- **French + English**, French default.
- OpenStack credentials never reach browser JavaScript, HTML, logs or error
  pages.
- The Console does not call OpenStack as the customer. It calls the **Ti Kloud
  control plane/platform API**, which owns organization/project authority,
  provisioning, quotas, operations, usage and OpenStack service credentials.
- One Rust process/binary for the Console web app serving Topcoat HTML and Axum
  `/api`/health routes, sharing middleware and state.
- Domain logic independent from Topcoat/Axum.
- Toasty persistence with PostgreSQL production and SQLite local/test.
- Durable async work and graceful shutdown.
- Billing is out of scope until a later phase.

## System context

```text
Browser — console.tikloud.org (FR / EN)
   │ HTTPS, opaque session cookie
   ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Console process                                                      │
│                                                                      │
│  ┌────────────────────────────┐    ┌──────────────────────────────┐  │
│  │ Topcoat pages/components   │◄──►│ Axum /api/v1 BFF + health    │  │
│  │ accounts, orgs, projects,  │    │ sessions, CSRF, JSON, limits │  │
│  │ resources, operations      │    └──────────────┬───────────────┘  │
│  └──────────────┬─────────────┘                   │                  │
│                 └────────────────┬─────────────────┘                  │
│                                  ▼                                    │
│  ┌───────────────────────────────────────────────────────────────┐   │
│  │ console-core domain layer                                      │   │
│  │ accounts/sessions · organizations · members/invitations ·     │   │
│  │ projects · resource views · operations · preferences · audit   │   │
│  └───────────┬───────────────────────────────────┬───────────────┘   │
│              │                                   │                   │
│              ▼                                   ▼                   │
│  ┌───────────────────────┐         ┌──────────────────────────────┐  │
│  │ Toasty database       │         │ Ti Kloud control-plane API   │  │
│  │ accounts/sessions/    │         │ client (HTTP, typed DTOs)    │  │
│  │ orgs/projects/ops/    │         └──────────────┬───────────────┘  │
│  │ preferences/audit     │                        │                  │
│  └───────────────────────┘                        │                  │
└───────────────────────────────────────────────────┼──────────────────┘
                                                    │ service auth
                                                    ▼
                                        ┌──────────────────────────────┐
                                        │ Ti Kloud control plane       │
                                        │ (separate service boundary;  │
                                        │ repo/deployment open)        │
                                        │ identity/tenancy authority · │
                                        │ provisioning · quotas ·      │
                                        │ operations · usage · audit · │
                                        │ encrypted OpenStack creds    │
                                        └──────────────┬───────────────┘
                                                       │ Rust clients
                                                       ▼
                                                OpenStack infrastructure
```

The Console backend/BFF can start in the same binary as the web layer. The
control-plane boundary must remain explicit so provisioning, credentials and
OpenStack access do not leak into UI code. A dedicated control-plane repository
may be created later; a small first deployment may co-locate control-plane
modules behind a separate API module, but this must be recorded as an
implementation decision.

## Components

### Web layer (`console` crate)

- Topcoat shell, pages, layouts, components, assets and transactional page
  states.
- Axum Console BFF `/api/v1` endpoints and `/healthz`, `/readyz`.
- Middleware: sessions, CSRF, Origin checks, request IDs, tracing, security
  headers, body limits, timeouts and rate limits.
- Locale resolution (`fr` default, `en`) and bilingual rendering.
- Converts domain results/errors into HTML views or JSON errors.
- Does not query Toasty directly or call the control plane/OpenStack directly.

### Console domain (`console-core`)

Suggested modules:

| Module | Responsibility |
|---|---|
| `accounts` | Ti Kloud account profile/security preferences, email verification state, password reset workflows |
| `sessions` | Session issuance/lookup/rotation/expiry, CSRF secrets |
| `organizations` | Organization creation/settings, membership, invitations, roles, ownership transfer |
| `projects` | Project creation/switching, project memberships/access, project settings |
| `resources` | Project-scoped views/models of PaaS resources exposed by control plane |
| `operations` | Submitting/following provisioning/action operations through control-plane API |
| `identity_client` | Typed client for Ti Kloud control-plane identity/account operations |
| `audit` | Console-local audit events (login, org/member changes) |
| `preferences` | Locale, default org/project, display settings |

For the first slice, if Console owns Ti Kloud account authentication, an
`identity` module stores accounts/password hashes/verification tokens and
exposes a clean interface that can later move to an identity service. If an
external OIDC provider is chosen, the interface remains Ti Kloud accounts.

### Control-plane/platform API (outside this repo or separate module)

Owns:

- authoritative Ti Kloud accounts/organizations/projects (or owns tenancy
  authorization data consumed by Console);
- project provisioning and mapping to internal OpenStack projects;
- quota and usage accounting;
- PaaS resource provisioning/orchestration via Rust OpenStack clients;
- operations/state reconciliation and provider request IDs;
- encrypted OpenStack service credentials and provider access;
- platform admin/support tooling;
- future billing and public automation API.

The Console database may hold a local cache/projection of organizations/projects
for navigation, but the control plane is authoritative for project creation,
quota, resources and operations. Conflicts resolve in favor of control-plane
state and trigger refresh.

### Persistence

Toasty owns Console-local data: accounts (if Console identity is chosen),
sessions, org/project projections, invitations, preferences, operations view
state, audit events and caches. Production PostgreSQL; SQLite for local/test.
Exact ownership split with the control-plane database is an open decision—avoid
dual writes; pick one authoritative store per entity.

### Background workers

- Email delivery retries (verification, invitation, password reset).
- Session/expired invitation cleanup.
- Polling/refresh of active operations and project/resource projections from
  control plane.
- Audit/retention maintenance.
- Billing is not present initially.

Long provisioning itself belongs to the control plane; Console workers track
and display status, not orchestrate OpenStack.

## Dependency rules

```text
console (web) ──► console-core ──► control-plane API client
                      │
                      └── Toasty

Ti Kloud control plane ──► openstack-core + openstack-* clients ──► OpenStack
```

- `console-core` has no Topcoat/Axum dependency.
- Console never imports OpenStack client crates for browser-facing operations;
  only the control plane talks to OpenStack.
- Both HTML and JSON surfaces call the same domain methods.
- Generated OpenAPI/control-plane DTOs stay behind adapters; UI uses domain/view
  models.

## Key flows

### Account sign-up / login

1. Visitor opens `console.tikloud.org` in French (or switches to English).
2. Sign-up form submits email/password/locale with CSRF/origin protections.
3. Console creates unverified account and sends a bilingual verification email
   (rate-limited, generic responses to prevent account enumeration).
4. Verification activates the account; login creates an opaque server-side
   session and rotates session ID.
5. Next step: create an organization or view pending invitations.

### Organization and invitation

1. Authenticated user creates an organization; creator becomes Owner.
2. Owner invites an email with role and optional project access.
3. Invitation token is single-use, expiring; invitee accepts after authenticating
   with the matching verified email.
4. Membership changes are authorized server-side, audited and reflected in the
   console navigation.

### Project creation

1. Org Owner/Admin submits project name/slug.
2. Console calls control-plane `create project` under organization.
3. Control plane allocates isolated OpenStack tenancy/quota; returns project.
4. Console shows project overview; provisioning/reconciliation continues
   asynchronously if needed.

### PaaS resource provisioning

1. Project member submits an intent (e.g. create application/database) in Console.
2. Console authenticates session and role scope, calls control plane API with
   the user/org/project context.
3. Control plane creates operation, validates quota, uses encrypted OpenStack
   project credentials and Rust clients to provision.
4. Console displays operation timeline; workers poll/refresh until terminal.
5. Failures show safe message + request ID; audit/usage updated.

### Usage and billing (later)

Usage/quota queries come from control plane; billing pages remain hidden until
the billing phase exists. No payment data is collected before that design and
legal review.

## Web composition: Topcoat and Axum

Topcoat is built on Axum. The target is a single server with:

- Topcoat-owned HTML routes and assets;
- Axum-owned `/api/v1` Console endpoints and `/healthz`/`/readyz`;
- one middleware stack for locale/session/CSRF/request ID/tracing/security
  headers/limits.

Two acceptable implementation shapes must be checked in the spike:

1. nest an Axum router for `/api`/health into the Topcoat server; or
2. mount Topcoat HTML routing inside an Axum router if the pinned version
   supports it.

If direct composition is awkward, Topcoat API routes may carry Console JSON
endpoints, but shared middleware/domain rules/OpenAPI requirements remain. A
second HTTP server is not desired.

## Error model

| Category | Meaning | HTTP mapping |
|---|---|---|
| `InvalidInput` | Invalid form/JSON/query input | 400/422 |
| `Unauthenticated` | Missing/expired session, bad credentials | 401 or redirect to sign-in |
| `EmailUnverified` | Account requires email verification | 403 with resend flow |
| `Forbidden` | Organization/project role or control-plane policy denies | 403 |
| `NotFound` | Entity absent in current tenant scope | 404 |
| `Conflict` | Slug/name conflict, state conflict, invitation already used | 409 |
| `QuotaExceeded` | Control-plane quota refusal | 422/403 with quota details |
| `RateLimited` | Console or upstream cooldown | 429 with retry hint |
| `UpstreamUnavailable` | Control-plane/email/provider unavailable | 502/503 |
| `Unsupported` | Feature not available in current product phase | 422/501 |

Errors are safe to display; never include passwords, session IDs, invitation
tokens, encryption keys, OpenStack tokens or raw provider bodies.

## Multi-tenancy and localization

- Every domain query/mutation receives an explicit `TenantContext`
  (account ID, active organization, active project, roles). Queries without a
  tenant scope are forbidden outside login/control-plane calls.
- Organization/project slugs are unique in their organization; route paths
  include stable IDs.
- Locale is per account/session with French default; `Accept-Language` may
  select initial locale before login. URLs and emails preserve locale.
- Currency/date/number formatting uses locale-aware helpers; time zone for
  timestamps defaults to `Indian/Reunion` (UTC+4) with clear UTC/local labels
  where relevant.

## Observability

Structured `tracing` spans at web, domain, control-plane client and worker
layers. Correlation/request IDs at ingress; control-plane/OpenStack request IDs
stored on operations and shown where useful. Metrics: request latency/status,
login outcomes, invitation flow, operation outcomes, control-plane errors,
worker queue/lease health. Secrets excluded from logs/spans/audit.

## Open decisions

1. Control-plane repository and deployment boundary; whether Console BFF starts
   with co-located control-plane modules.
2. Ti Kloud account identity implementation (owned identity vs OIDC provider)
   and session ownership.
3. Which entity (Console DB vs control plane) is authoritative for orgs,
   memberships, invitations, projects and preferences.
4. Exact project/org provisioning workflow in OpenStack.
5. PaaS launch catalog and provisioning APIs.
6. Billing architecture (deferred).
7. Hosting/domain/reverse-proxy details for `console.tikloud.org`.
