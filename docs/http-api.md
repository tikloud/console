# HTTP API

## Purpose and boundary

The `/api/v1` surface inside the Console at `console.tikloud.org` is the
**Console BFF API** used by the Console's own pages and tests. It is not the
public Ti Kloud platform API for customer automation; that API will be designed
with the Ti Kloud control plane separately.

The Console BFF:

- uses the same Ti Kloud account sessions, organization/project authorization
  and CSRF rules as the HTML UI;
- calls the Ti Kloud control plane for provisioning, operations, quotas and
  authoritative tenancy;
- never talks to OpenStack directly and never exposes OpenStack tokens/models;
- must not bypass audit/operation tracking.

## Base conventions

- Base path: `/api/v1` on `console.tikloud.org`.
- JSON UTF-8; timestamps RFC 3339 UTC; IDs opaque strings; locale in payloads
  where user-facing text is returned (or return message keys + localized text).
- Organization/project scope explicit in resource paths.
- Errors use stable `error.code` and safe `error.message`; bilingual clients can
  map codes/localize, server returns current-locale message as convenience.
- No secrets, passwords, session IDs, invitation/reset tokens, CSRF tokens or
  provider credentials in responses/logs.

## Authentication

- Initial API uses the same opaque HttpOnly session cookie as HTML pages.
- Cookie-authenticated mutations require CSRF token header and pass Origin
  checks. CORS disabled by default.
- Unauthenticated endpoints: sign-in/sign-up/email verification/password
  reset/invitation preview per product flow, health/meta.
- API tokens for Console automation are out of scope; public automation belongs
  to the future Ti Kloud platform API.

## Health and metadata

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/healthz` | Liveness; no dependency checks |
| `GET` | `/readyz` | DB reachable/migrated, encryption/config ready, control-plane connectivity per readiness policy |
| `GET` | `/api/v1/meta` | Build version, supported locales, public URLs and feature flags (unauthenticated, no secrets) |

OpenStack outages should degrade pages/data, not necessarily fail readiness;
control-plane readiness policy is configurable.

## Account and authentication endpoints

| Method | Path | Purpose |
|---|---|---|
| `POST` | `/api/v1/auth/signup` | Create unverified account (email/password/locale/consent) |
| `POST` | `/api/v1/auth/verify-email` | Consume verification token |
| `POST` | `/api/v1/auth/verify-email/resend` | Resend verification (rate-limited, generic response) |
| `POST` | `/api/v1/auth/signin` | Authenticate and create session; rotate ID |
| `POST` | `/api/v1/auth/signout` | Revoke current session |
| `POST` | `/api/v1/auth/password/forgot` | Request reset (generic response, rate-limited) |
| `POST` | `/api/v1/auth/password/reset` | Consume reset token and set password |
| `POST` | `/api/v1/auth/password/change` | Change password for signed-in account |
| `GET` | `/api/v1/me` | Account profile, locale, memberships/active context summary |
| `PATCH` | `/api/v1/me` | Update display name/locale/timezone/preferences |
| `GET` | `/api/v1/me/sessions` | List active sessions (metadata, no raw tokens) |
| `DELETE` | `/api/v1/me/sessions/{session_id}` | Revoke a session (sign out other devices) |

Sign-up/login/reset responses are generic where account enumeration is a risk.
Password/reset/session secrets never appear in JSON responses or logs except
set-cookie on successful sign-in.

## Organization endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/organizations` | List organizations the account belongs to |
| `POST` | `/api/v1/organizations` | Create organization; creator Owner |
| `GET` | `/api/v1/organizations/{org_id}` | Organization details + current membership/role |
| `PATCH` | `/api/v1/organizations/{org_id}` | Update name/slug/default locale (authorized roles) |
| `DELETE` | `/api/v1/organizations/{org_id}` | Request deletion with safeguards/confirmation |
| `GET` | `/api/v1/organizations/{org_id}/members` | List members/roles |
| `PATCH` | `/api/v1/organizations/{org_id}/members/{account_id}` | Change role |
| `DELETE` | `/api/v1/organizations/{org_id}/members/{account_id}` | Remove member (last-owner guard) |
| `POST` | `/api/v1/organizations/{org_id}/ownership-transfer` | Initiate/transfer ownership |
| `GET` | `/api/v1/organizations/{org_id}/invitations` | List pending/expired invitations |
| `POST` | `/api/v1/organizations/{org_id}/invitations` | Invite email with role + optional project grants |
| `DELETE` | `/api/v1/organizations/{org_id}/invitations/{invitation_id}` | Revoke invitation |
| `POST` | `/api/v1/invitations/{token}/accept` | Accept invitation as authenticated matching account |
| `POST` | `/api/v1/invitations/{token}/decline` | Decline invitation |
| `GET` | `/api/v1/organizations/{org_id}/audit` | Organization audit events (role-scoped) |

## Project endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/organizations/{org_id}/projects` | List projects visible to membership/role |
| `POST` | `/api/v1/organizations/{org_id}/projects` | Create project (role + quota/tenant provisioning via control plane) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Project overview/detail |
| `PATCH` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Update name/description |
| `DELETE` | `/api/v1/organizations/{org_id}/projects/{project_id}` | Request project deletion/cleanup |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/members` | Project access list |
| `PUT` | `/api/v1/organizations/{org_id}/projects/{project_id}/members/{account_id}` | Grant/change project role |
| `DELETE` | `/api/v1/organizations/{org_id}/projects/{project_id}/members/{account_id}` | Remove project access |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/usage` | Quota/usage summary (labels indicate estimates before billing) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/operations` | List operations, filters |

## Resource endpoints (planned catalog)

Resource routes exist only for approved PaaS kinds. Initial candidates:

```text
/.../{project}/applications
/.../{project}/applications/{application_id}
/.../{project}/applications/{application_id}/actions
/.../{project}/databases
/.../{project}/databases/{database_id}
/.../{project}/databases/{database_id}/actions
```

- `POST {collection}` creates an intent-level resource → `202 Accepted` with
  operation.
- `GET item` returns sanitized projection; database connection secrets require a
  separate authorized/audited endpoint and are never in list responses.
- `POST item/actions` with `{ "action": "restart", "parameters": {...} }`
  submits lifecycle action → operation.
- `DELETE item` submits delete operation; does not synchronously assume resource
  removal.
- Exact kinds/actions appear only after product catalog approval; do not treat
  these illustrative paths as commitments.

## Operation endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/operations/{operation_id}` | Operation detail/timeline (scoped/authorized) |
| `GET` | `/api/v1/organizations/{org_id}/projects/{project_id}/operations` | Filterable operation list |

Asynchronous accepted response:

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
      "ui": "/operations/op_..."
    }
  }
}
```

`provider_request_id` refers to the control-plane request/operation ID; any
OpenStack request ID shown/stored is sanitized and not a credential.

## Billing endpoints (later phase—not implemented)

No billing routes exist initially. A later design may add plan/subscription,
payment method, invoice and usage endpoints under
`/api/v1/organizations/{org_id}/billing/...`; requirements and security review
(including payment data scope) precede implementation. The Console must not
expose mock billing routes as functional.

## Pagination, filtering and errors

- Cursor pagination: `limit`, `cursor`, `next_cursor`, `items`; deterministic
  ordering/filter allowlist.
- List responses from projections include freshness metadata where relevant
  (`fresh`, `refreshing`, `stale`, `last_success_at`).
- Error envelope:

```json
{
  "error": {
    "code": "quota_exceeded",
    "message": "Project quota exceeded.",
    "http_status": 422,
    "request_id": "console-req-...",
    "provider_request_id": "cp-...",
    "details": { "quota": "applications", "limit": 5 }
  }
}
```

Status codes: 200/201/202 for success/accepted, 204 where appropriate, 400
malformed/CSRF, 401 unauthenticated, 403 forbidden/unverified email, 404 scoped
not found, 409 conflict, 422 validation/quota, 429 rate limit, 502/503 upstream
dependency unavailable.

## Idempotency and versioning

- Mutating requests may supply `Idempotency-Key`; Console/control plane stores
  key + request hash + operation ID for supported routes; duplicate returns
  existing operation; mismatched payload returns 409.
- `/api/v1` is internal BFF compatibility boundary; additive changes allowed,
  breaking changes require `/api/v2` or coordinated UI deployment.
- The public Ti Kloud API, if/when introduced, gets its own versioning/auth/
  OpenAPI contract; do not conflate it with this BFF.
- OpenAPI document for Console BFF generated once routes exist and checked in CI.
