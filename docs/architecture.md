# Architecture

> **Milestone 1 implementation note.** The running Topcoat application
> currently authenticates users directly against Keystone using the tikloud
> `openstack-keystone` client, and keeps Toasty/PostgreSQL tables for sign-up
> provisioning state and PaaS-user ↔ Keystone mappings. This intentionally
> supersedes the API-only boundary below for this milestone. The Axum REST API
> split remains the long-term target and will replace the direct Keystone
> integration once that service exists.

## Status

Design phase. This document describes the planned Console at
`console.tikloud.org` before implementation. The split is decided:

- **Topcoat** is the customer web application framework (pages, forms, browser
  sessions, CSRF, localized UI).
- **Axum** is the REST API service framework (identity, tenancy, provisioning,
  operations and future public API).
- **Toasty** is the ORM for the Axum REST API services, not a Console domain
  database.
- **Tokio** is the shared async runtime.
- Rust OpenStack clients are used by the Axum API services/control plane, never
  by Topcoat pages or browsers.

The Axum REST API repository/name and deployment split are still open; the
Console repo documents the web application and API contract it consumes. No
code exists yet.

## Requirements

- Customer web app for Ti Kloud accounts, organizations, members, projects and
  managed PaaS resources at `console.tikloud.org`.
- **French + English**, French default, for UI/emails/public copy; repository
  documentation is English.
- Topcoat renders HTML and owns browser sessions/CSRF/UI flow. It does not own
  domain database tables or call OpenStack.
- Axum REST API services own authoritative identity, tenancy, quotas, resource
  operations, audit/usage and provisioning (Toasty + PostgreSQL + Rust OpenStack
  clients).
- Topcoat calls Axum server-side using service-to-service authentication plus
  acting account/organization/project context. Browsers do not call Axum
  directly in the first architecture and never receive provider/API credentials.
- Billing is out of scope until a later phase.

## System context

```text
Browser — console.tikloud.org (FR / EN)
   │  opaque Topcoat browser session cookie
   ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Console — Topcoat web application (this repository)                  │
│  pages/components · forms · sessions · CSRF/Origin · i18n · assets   │
│  typed REST API client (server-side, service-authenticated)          │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ HTTPS REST + service auth + actor/tenant context
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Ti Kloud REST API services — Axum (repository/name TBD)              │
│  identity/accounts · organizations/members/invitations/roles ·       │
│  projects · quotas/usage · operations/audit · provisioning workers   │
│  Toasty ORM → PostgreSQL                                             │
│  encrypted OpenStack service credentials (vault; never to browser)   │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ Rust OpenStack clients
                                ▼
                       OpenStack infrastructure
```

The control plane is implemented by the Axum REST API services. Topcoat is a
separate web application and may be deployed/scaled independently. They do not
share a database or process.

## Console web app (Topcoat) — this repository

Responsibilities:

- Topcoat shell, pages, components, forms, assets and localized copy.
- Browser session cookie lifecycle, CSRF/Origin checks, request IDs, security
  headers, body limits and rate limits for web routes.
- Calling the Axum REST API server-side with service authentication and the
  acting account/organization/project context.
- Mapping API errors/operation states into localized HTML.
- UI-only preferences/session state (locale, active organization/project
  navigation context).

Non-responsibilities:

- No Toasty models/migrations, no direct PostgreSQL use for domain data.
- No OpenStack clients/credentials or direct OpenStack calls.
- No account password hashing/verification-token authority, organization/
  project authority, quota enforcement or provisioning orchestration.
- No public REST API: the REST API belongs to the Axum services.

### Browser session storage

Topcoat session primitives need a storage choice: signed/encrypted cookie or a
minimal Topcoat-side session store. This is an implementation decision validated
in the Topcoat spike; it must not duplicate Axum domain tables or store
passwords/API tokens.

## Ti Kloud REST API services (Axum) — separate service/repo

Suggested modules/services (can start in one deployable API service):

| Area | Responsibility |
|---|---|
| Identity | Ti Kloud accounts, password hashes, email verification, password reset, MFA later; service-to-service auth validation |
| Organizations | Organizations, memberships, invitations, roles, ownership transfer |
| Projects | Projects, project access, quotas, provisioning trigger |
| Resources | Intent-level PaaS resources (applications/databases), lifecycle state |
| Operations | Durable async operation records/timeline, idempotency, provider request IDs |
| Provisioning | Mapping projects to isolated OpenStack tenancy/service credentials; Rust client calls; reconciliation workers |
| Usage/audit | Usage records for later billing; append-only audit |
| Public API (future) | API-token auth on the same REST layer for customer automation |

The Axum services use Toasty for persistence (PostgreSQL production, SQLite
local/tests). Passwords, tokens, roles, quotas, projects, resources, operations,
audit and encrypted OpenStack service credentials live there—not in Topcoat.

### Topcoat ↔ Axum authentication

- Topcoat authenticates to Axum with mTLS or a signed service credential.
- For user actions, Topcoat sends actor account ID and active organization/
  project context established at login; Axum revalidates authorization against
  its own membership/role data. Topcoat assertions are not blindly trusted.
- Login flow: Topcoat posts credentials to Axum over TLS; Axum verifies and
  returns a minimal session/login assertion (or login succeeds and subsequent
  calls carry a signed context). Topcoat then creates its opaque browser
  cookie. The browser never sees an Axum bearer/service token.
- Logout revokes the Topcoat browser session and notifies Axum to revoke any
  server-side login session/token.
- Account email verification/password reset links point to Topcoat pages, which
  submit tokens to Axum for validation/consumption. Tokens are never exposed to
  logs/analytics.

## Data ownership

| Data | Authority | Notes |
|---|---|---|
| Accounts/password hashes/verification/reset tokens | Axum identity + Toasty | Topcoat only submits credentials/tokens |
| Organizations/members/invitations/roles | Axum + Toasty | No duplicate org tables in Topcoat |
| Projects/quotas/resources/operations/usage/audit | Axum + Toasty | Topcoat renders API DTOs |
| OpenStack service credentials/tokens | Axum/vault | Never in Topcoat/browser |
| Browser session cookie/CSRF state | Topcoat | Signed/encrypted cookie or minimal session store |
| UI locale/default navigation | Topcoat/browser + Axum account preference | Account locale stored in Axum; session copy in Topcoat |

## Dependency rules

```text
Browser ──► Console Topcoat web app ──HTTP/service auth──► Axum REST API services
                                                             ├── Toasty → PostgreSQL
                                                             └── Rust OpenStack clients → OpenStack
```

- Console repo must not depend on `openstack-*` crates, Toasty models or the API
  database.
- API repo must not render Topcoat views or depend on Console templates.
- A shared generated/typed API contract (OpenAPI/client crate) may be used by
  Topcoat; it contains DTOs, not authoritative domain logic.
- The Console and API can deploy independently; API changes are versioned.

## Key flows

### Account sign-up / login

1. Browser submits Topcoat form (CSRF/Origin validated). Topcoat server calls
   Axum REST identity endpoints over TLS with service auth.
2. Axum validates/creates account, sends or triggers verification email with
   localized template (Axum/email worker) and returns safe result.
3. On verified login, Axum verifies password hash/status and returns login
   result; Topcoat establishes opaque browser session (`__Host-` cookie,
   HttpOnly/Secure/SameSite) and stores minimal context.
4. Subsequent requests are resolved by Topcoat and forwarded to Axum with
   service auth + actor/org/project context. Axum checks current roles.

### Organization / invitation / project

1. Topcoat submits form to Axum API.
2. Axum enforces roles, updates Toasty entities transactionally, queues email/
   provisioning workers and audits.
3. Topcoat renders API results; invitations use email links to Topcoat pages
   that post tokens to Axum.

### Resource provisioning

1. Topcoat posts intent form to Axum API with idempotency key.
2. Axum validates quota/role, creates operation + provisioning job, returns
   `202`/operation DTO.
3. Axum worker uses encrypted OpenStack project credentials and Rust clients to
   provision; updates operation state/events in Toasty.
4. Topcoat operation page polls/refreshes via Axum REST (Topcoat server-driven
   updates when supported); shows timeline/errors/request IDs.
5. Topcoat does not orchestrate OpenStack.

### Background work

All provisioning workers, OpenStack polling/reconciliation, email sending, usage
rollups and retention cleanup belong to Axum API/worker deployments. Topcoat may
have only minimal UI cache/cleanup if its session store requires it.

## Error model

Axum returns stable error codes/messages/request IDs/operation IDs. Topcoat maps
them to localized pages and never exposes service credentials or raw provider
bodies.

| Category | HTTP (API) | Topcoat web behavior |
|---|---|---|
| `InvalidInput` | 400/422 | Re-render form with localized field errors |
| `Unauthenticated` | 401 | Clear browser session/redirect to sign-in |
| `EmailUnverified` | 403 | Verification guidance/resend page |
| `Forbidden` | 403 | Localized forbidden page, no cross-tenant leak |
| `NotFound` | 404 | Localized not-found page |
| `Conflict` | 409 | Explain conflict/slug misuse |
| `QuotaExceeded` | 422/403 | Show quota details if safe |
| `RateLimited` | 429 | Retry hint/message |
| `UpstreamUnavailable` | 502/503 | Degraded page/retry, no fake empty state |

## Localization and tenancy

- Topcoat owns locale rendering for customer UI; Axum stores account locale and
  returns localized-key-friendly labels/error codes. Both French and English
  copy must be authored before launch.
- Every Axum call includes explicit actor/org/project context; Axum enforces
  tenant scope. Topcoat includes stable IDs in routes, never trusts slugs for
  authorization.
- Timezone default `Indian/Reunion` (UTC+4), locale-aware formatting.

## Observability

Request/correlation IDs generated at Topcoat ingress and propagated to Axum and
stored with operations; OpenStack request IDs stored in Axum operation records.
Structured logs/metrics across both services with redaction of passwords,
tokens, invitation links, API/service credentials and provider secrets.

## Open decisions

1. Axum REST API repository name/structure and deployment topology.
2. Topcoat browser session storage (signed/encrypted cookie vs minimal store)
   and Topcoat↔Axum login assertion/token protocol.
3. Identity implementation inside Axum (owned accounts vs external IdP adapter)
   while keeping Ti Kloud account UX.
4. API contract/OpenAPI generation and shared typed client strategy.
5. Organization-to-OpenStack mapping/service-credential life cycle.
6. Launch PaaS catalog and provisioning service.
7. Billing architecture (deferred).
8. Topcoat and Axum hosting/DNS/network details.
