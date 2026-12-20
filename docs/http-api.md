# REST API contract

## Purpose and boundary

This document describes the **Ti Kloud REST API services built with Axum** as
consumed by the Topcoat Console web application. The API owns identity,
organizations, projects, quotas, resources, operations, usage and audit; it is
implemented in a separate Axum service/repository (name/deployment TBD).

Important boundaries:

- Topcoat is the **client** of this API, calling it server-side with service
  authentication plus acting account/organization/project context.
- Topcoat does **not** expose a Console BFF `/api/v1` API; browsers do not call
  the Axum API directly in the first architecture and never receive API tokens.
- The Axum API is also the foundation for a future public Ti Kloud automation
  API using API-token authentication; that public surface will be documented
  separately.
- The API never exposes OpenStack credentials/models; provisioning uses the Rust
  OpenStack clients internally.

## Base conventions

- API base path: `/api/v1` on the Axum API service (internal origin in the first
  architecture; future public origin TBD).
- JSON UTF-8; RFC 3339 UTC timestamps; opaque string IDs.
- Organization/project scope explicit in resource paths.
- Stable `error.code` plus safe localized/technical message; request/correlation
  ID on every response/error.
- No secrets, passwords, verification/reset tokens, session cookies, API
  service credentials or provider tokens in responses or logs.

## Authentication and authorization

### First architecture: Topcoat → Axum

- Topcoat authenticates with mTLS or a signed service credential over TLS.
- Each customer-initiated call carries actor account ID and active
  organization/project context from the authenticated Topcoat session. Axum
  revalidates membership/roles and never trusts Topcoat role claims blindly.
- Topcoat obtains that context by calling the identity endpoints below during
  sign-in; exact login assertion/token protocol is decided in the compatibility
  spike.
- Browser sessions/cookies remain Topcoat-owned; Axum does not set browser
  cookies for `console.tikloud.org`.

### Public API (future)

API tokens/CLI automation are deferred. When added, tokens will be scoped,
hashed at rest, revocable and documented as a separate public API capability.

### Permission checks

- Axum API enforces organization/project roles and tenant isolation on every
  endpoint.
- Topcoat UI hides unavailable actions but Axum is the security boundary.
- OpenStack denials are returned as errors, never translated into empty lists.

## Health and metadata (Axum API service)

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/healthz` | Liveness; no dependency calls |
| `GET` | `/readyz` | DB migrated/reachable, encryption/vault config available, worker health per policy |
| `GET` | `/api/v1/meta` | API version, supported locales, public console/docs URLs, feature flags (no secrets) |

The Topcoat web app has its own `/healthz`/`/readyz` describing web/session
health; those are not part of this API.

## Account and authentication endpoints

| Method | Path | Purpose |
|---|---|---|
| `POST` | `/api/v1/auth/signup` | Create unverified Ti Kloud account (email/password/locale/consent) |
| `POST` | `/api/v1/auth/verify-email` | Consume verification token |
| `POST` | `/api/v1/auth/verify-email/resend` | Resend verification (rate-limited/generic) |
| `POST` | `/api/v1/auth/signin` | Verify credentials; return login result/session assertion for Topcoat |
| `POST` | `/api/v1/auth/signout` | Revoke API-side login session/assertion |
| `POST` | `/api/v1/auth/password/forgot` | Request reset (generic, rate-limited) |
| `POST` | `/api/v1/auth/password/reset` | Consume reset token/set password |
| `POST` | `/api/v1/auth/password/change` | Change password for authenticated account |
| `GET` | `/api/v1/me` | Account profile, locale, memberships/active context summary |
| `PATCH` | `/api/v1/me` | Update display name/locale/timezone/preferences |
| `GET` | `/api/v1/me/sessions` | List API login sessions (metadata, no raw tokens) |
| `DELETE` | `/api/v1/me/sessions/{session_id}` | Revoke login session |

Sign-up/login/reset responses avoid account enumeration and never include
passwords or raw tokens except the login assertion returned securely to Topcoat.

## Organization endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/organizations` | List organizations the account belongs to |
| `POST` | `/api/v1/organizations` | Create organization; creator Owner |
| `GET` | `/api/v1/organizations/{org_id}` | Organization details + membership/role |
| `PATCH` | `/api/v1/organizations/{org_id}` | Update name/slug/default locale |
| `DELETE` | `/api/v1/organizations/{org_id}` | Request deletion with safeguards |
| `GET` | `/api/v1/organizations/{org_id}/members` | List members/roles |
| `PATCH` | `/api/v1/organizations/{org_id}/members/{account_id}` | Change role |
| `DELETE` | `/api/v1/organizations/{org_id}/members/{account_id}` | Remove member (last-owner guard) |
| `POST` | `/api/v1/organizations/{org_id}/ownership-transfer` | Initiate/transfer ownership |
| `GET` | `/api/v1/organizations/{org_id}/invitations` | List pending/expired invitations |
| `POST` | `/api/v1/organizations/{org_id}/invitations` | Invite email with role + optional project grants |
| `DELETE` | `/api/v1/organizations/{org_id}/invitations/{invitation_id}` | Revoke invitation |
| `POST` | `/api/v1/invitations/{token}/accept` | Accept invitation as matching authenticated account |
| `POST` | `/api/v1/invitations/{token}/decline` | Decline invitation |
| `GET` | `/api/v1/organizations/{org_id}/audit` | Organization audit events |

Invitation emails link to Topcoat pages, which submit the token to these API
endpoints.

## Project endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/organizations/{org_id}/projects` | List projects visible to membership/role |
| `POST` | `/api/v1/organizations/{org_id}/projects` | Create project (quota/tenant provisioning) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Project overview/detail |
| `PATCH` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Update name/description |
| `DELETE` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Request deletion/cleanup |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/members` | Project access list |
| `PUT` | `/api/v1/organizations/{org_id}/projects/{project_id}/members/{account_id}` | Grant/change project role |
| `DELETE` | `/api/v1/organizations/{org_id}/projects/{project_id}/members/{account_id}` | Remove project access |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/usage` | Quota/usage summary (labels indicate estimates before billing) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/operations` | List operations/filter |

## Resource endpoints (planned catalog)

Only approved PaaS kinds get routes. Candidates:

```text
/.../{project}/applications
/.../{project}/applications/{application_id}
/.../{project}/applications/{application_id}/actions
/.../{project}/databases
/.../{project}/databases/{database_id}
/.../{project}/databases/{database_id}/actions
```

- `POST {collection}` creates an intent → `202 Accepted` with operation.
- `GET item` returns sanitized projection; database connection secrets require a
  separate authorized/audited endpoint and are never in list responses.
- `POST item/actions` submits lifecycle action → operation.
- `DELETE item` submits delete operation.

Exact kinds/actions require catalog approval.

## Operation endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/operations/{operation_id}` | Operation detail/timeline (authorized scope) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/operations` | Filterable operation list |

Accepted response example:

```json
{
  "operation": {
    "id": "op_...",
    "action": "database.create",
    "status": "queued",
    "organization_id": "org_...",
    "project_id": "prj_...",
    "resource": { "kind": "database", "id": null },
    "provider_request_id": "cp-...",
    "submitted_at": "2026-12-20T10:00:00Z",
    "links": {
      "self": "/api/v1/operations/op_...",
      "ui": "https://console.tikloud.org/operations/op_..."
    }
  }
}
```

## Billing endpoints (later phase)

No billing routes exist initially. When designed, they may live under
`/api/v1/organizations/{org_id}/billing/...` after billing/payment data-security
review. No mock billing routes before that.

## Pagination, filtering and errors

- Cursor pagination (`limit`, `cursor`, `next_cursor`, `items`) with allow-listed
  sort/filter parameters.
- Sensitive fields (connection secrets) excluded from list projections.
- Error envelope:

```json
{
  "error": {
    "code": "quota_exceeded",
    "message": "Project quota exceeded.",
    "http_status": 422,
    "request_id": "api-req-...",
    "provider_request_id": "cp-...",
    "details": { "quota": "applications", "limit": 5 }
  }
}
```

Status usage: 200/201/202 success/accepted, 204 where appropriate, 400 malformed,
401 unauthenticated, 403 forbidden/unverified, 404 scoped not found, 409
conflict, 422 validation/quota, 429 rate limit, 502/503 dependency unavailable.

## Idempotency and versioning

- Mutating calls accept `Idempotency-Key`; duplicate with same payload returns
  existing operation/resource; mismatch returns 409.
- `/api/v1` compatibility: additive changes within v1; breaking changes to
  `/api/v2` or coordinated Topcoat/API deployment.
- An OpenAPI document is generated for the Axum API once implemented and checked
  in CI; a typed client (generated or hand-written) is consumed by Topcoat.
- Future public Ti Kloud automation API may reuse these endpoints with
  API-token auth but has its own compatibility/security review; do not conflate
  Topcoat service auth with customer API tokens.
