# HTTP API

## Purpose

The Axum `/api/v1` surface exposes the same domain capabilities as the Topcoat
pages for automation, testing and future integrations. It must not bypass
session scope, CSRF rules, audit logging or operation tracking.

The UI does not need to consume this API; both surfaces call `console-core`
directly. The API is still a first-class contract and should be described by an
OpenAPI document once routes are implemented.

## Base conventions

- Base path: `/api/v1`.
- Media type: `application/json`; errors use `application/problem+json`-style
  fields as described below.
- Cloud and project scope are explicit in resource paths:
  `/api/v1/clouds/{cloud_id}/projects/{project_id}/...`.
- IDs are opaque strings. Clients must not infer type from formatting.
- Times are RFC 3339 UTC timestamps.
- Responses never include credentials, tokens, raw auth headers or raw
  secret-bearing request bodies.

## Authentication and authorization

### Browser sessions

The initial API uses the same server-side session cookie as the HTML UI.
Cookie-authenticated mutations require the session CSRF token in a request
header and pass Origin checks. CORS is disabled by default; a deployment that
enables cross-origin access must specify an explicit allowlist and cookie
policy.

### Automation

Long-lived API tokens are deferred. If added, they will be scoped local console
credentials with explicit cloud/project permissions, hashed at rest and never
derived from Keystone tokens. A Keystone application credential may be accepted
for a per-request operation once its scoping and audit semantics are designed.

### Permission checks

- Cloud registration endpoints require a console administrator.
- Resource endpoints operate under the session's Keystone token for the
  explicit cloud/project. The session must match the path scope.
- OpenStack denials are returned as errors, never translated into empty lists.

## Health and operational endpoints

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/healthz` | Liveness: process is running; no dependency checks |
| `GET` | `/readyz` | Readiness: database reachable, migrations at expected version, encryption key available; optionally report degraded upstreams |
| `GET` | `/api/v1/meta` | Build version, supported OpenStack release, API version and feature flags (unauthenticated, no secrets) |

Readiness returns `503` with a sanitized reason when required dependencies are
unavailable. It never contacts every OpenStack service on each probe.

## Session and scope

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/me` | Current Keystone user, project/domain, active cloud, expiry and available actions summary |
| `POST` | `/api/v1/sessions` | Create session from cloud ID and Keystone credentials (login) |
| `DELETE` | `/api/v1/sessions/current` | Log out and invalidate session |
| `POST` | `/api/v1/sessions/current/scope` | Switch project/domain scope; rotates session context |
| `GET` | `/api/v1/clouds` | List visible clouds; admin fields only for administrators |
| `POST` | `/api/v1/clouds` | Register cloud (administrator) |
| `GET` | `/api/v1/clouds/{cloud_id}` | Cloud details without secrets |
| `PATCH` | `/api/v1/clouds/{cloud_id}` | Update non-secret settings or rotate encrypted settings (administrator) |
| `DELETE` | `/api/v1/clouds/{cloud_id}` | Disable/remove cloud with explicit confirmation semantics (administrator) |

Login request bodies contain passwords and therefore must never be logged or
echoed back in validation errors.

## Resource endpoints

Resource endpoints follow a consistent shape. Scope prefix is abbreviated as
`{scope}` = `/api/v1/clouds/{cloud_id}/projects/{project_id}`.

| Method | Path | Purpose |
|---|---|---|
| `GET` | `{scope}/servers` | List servers from cache |
| `GET` | `{scope}/servers/{server_id}` | Server detail |
| `POST` | `{scope}/servers` | Create server → accepted operation |
| `POST` | `{scope}/servers/{server_id}/actions` | Submit server action |
| `GET` | `{scope}/flavors` | List flavors |
| `GET` | `{scope}/keypairs` | List key pairs |
| `POST` | `{scope}/keypairs` | Create/import key pair |
| `DELETE` | `{scope}/keypairs/{name}` | Delete key pair |
| `GET` | `{scope}/images` | List images |
| `GET` | `{scope}/images/{image_id}` | Image detail |
| `POST` | `{scope}/images` | Create image from URL → accepted operation |
| `POST` | `{scope}/images/{image_id}/actions` | Update visibility, activate/deactivate, delete |
| `GET` | `{scope}/networks` | List networks |
| `GET` | `{scope}/networks/{network_id}` | Network detail |
| `POST` | `{scope}/networks` | Create network |
| `DELETE` | `{scope}/networks/{network_id}` | Delete network |
| `GET` | `{scope}/subnets` | List subnets |
| `POST` | `{scope}/subnets` | Create subnet |
| `DELETE` | `{scope}/subnets/{subnet_id}` | Delete subnet |
| `GET` | `{scope}/routers` | List routers |
| `POST` | `{scope}/routers` | Create router |
| `DELETE` | `{scope}/routers/{router_id}` | Delete router |
| `GET` | `{scope}/volumes` | List volumes |
| `GET` | `{scope}/volumes/{volume_id}` | Volume detail |
| `POST` | `{scope}/volumes` | Create volume → accepted operation |
| `POST` | `{scope}/volumes/{volume_id}/actions` | Attach, detach, extend, delete actions |
| `GET` | `{scope}/snapshots` | List snapshots |
| `POST` | `{scope}/snapshots` | Create snapshot |
| `DELETE` | `{scope}/snapshots/{snapshot_id}` | Delete snapshot |
| `GET` | `{scope}/volume-types` | List volume types |

Image upload is a streaming endpoint, not JSON:

- `POST {scope}/images/{image_id}/file` with a bounded request body and
  `Content-Type`/digest semantics verified against Glance requirements.
- Upload progress is represented by an operation; request timeouts and maximum
  size are configurable.

### Action request shape

Actions use a single subresource per resource type:

```json
{
  "action": "reboot",
  "parameters": {
    "type": "soft"
  }
}
```

Examples:

- server actions: `start`, `stop`, `reboot`, `delete`
- image actions: `update_visibility`, `activate`, `deactivate`, `delete`
- volume actions: `attach`, `detach`, `extend`, `delete`

Unknown actions or parameters are rejected with `400`/`422` before any
OpenStack call. Server-side validation always re-checks the resource and action.

### Accepted responses

Asynchronous mutations return `202 Accepted` with an operation:

```json
{
  "operation": {
    "id": "op_...",
    "action": "server.reboot",
    "status": "accepted",
    "cloud_id": "cld_...",
    "project_id": "prj_...",
    "resource": {
      "type": "server",
      "id": "9f1c..."
    },
    "provider_request_id": "req-...",
    "submitted_at": "2026-12-19T12:00:00Z",
    "links": {
      "self": "/api/v1/operations/op_...",
      "ui": "/operations/op_..."
    }
  }
}
```

A synchronous validation/authorization failure returns a 4xx error and does not
claim an operation succeeded. A failed operation already accepted by OpenStack
is represented as a failed operation resource and is visible in the operation
list.

## Operations and synchronization

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/operations/{operation_id}` | Operation with timeline |
| `GET` | `/api/v1/clouds/{cloud_id}/projects/{project_id}/operations` | Filterable operation list |
| `POST` | `{scope}/sync` | Request refresh for a resource type or all MVP types; returns run/queue status |
| `GET` | `{scope}/sync/status` | Freshness and active run summary per resource type |
| `GET` | `{scope}/audit` | Audit events visible to the actor (permission-scoped) |

`POST {scope}/sync` is rate-limited/coalesced and returns `202` when work is
queued or already running, not after the refresh finishes.

## Pagination and filtering

List endpoints use cursor pagination for stable cache reads:

```json
{
  "items": [],
  "next_cursor": "opaque-or-null",
  "freshness": {
    "state": "fresh",
    "last_success_at": "2026-12-19T11:58:00Z",
    "stale": false
  }
}
```

Query parameters:

| Parameter | Meaning |
|---|---|
| `limit` | Page size, bounded by server maximum |
| `cursor` | Opaque cursor returned by a previous page |
| `name` | Case-insensitive name contains filter where supported |
| `status` | Exact status filter |
| `sort` | Allowed sort keys, for example `name`, `-updated_at` |

Invalid cursors/sort keys return `400`. Filters are always applied inside the
cloud/project scope.

## Error format

```json
{
  "error": {
    "code": "upstream_forbidden",
    "message": "Quota exceeded for instances.",
    "http_status": 403,
    "service": "compute",
    "request_id": "req-...",
    "operation_id": "op_...",
    "details": {
      "field": null
    }
  }
}
```

- `code` is stable for client logic.
- `message` is safe to display and may contain OpenStack's error text.
- `request_id` is the OpenStack request ID when available; a console
  correlation ID is present separately.
- `details` contains field-level validation errors only; never credentials or
  raw upstream bodies.

### Status code usage

| Code | Use |
|---|---|
| `200` | Successful read or synchronous action |
| `201` | Locally created resource/record |
| `202` | Accepted operation, sync request or other asynchronous work |
| `204` | Successful deletion of a local record or logout |
| `400` | Malformed JSON, invalid query/cursor or missing CSRF/header on a cookie request |
| `401` | No valid session or Keystone rejected credentials |
| `403` | Authenticated but OpenStack or console policy denied the request |
| `404` | Resource not found in the scoped context |
| `409` | Resource state conflict or duplicate idempotent request with mismatched payload |
| `422` | Semantically invalid action/parameters |
| `429` | Console rate limit or upstream rate limit surfaced to caller; includes retry hint |
| `502` / `503` | Upstream service or console dependency unavailable |

## Idempotency

- Mutating requests may send `Idempotency-Key: <opaque-client-key>`.
- For a fixed session/cloud/project/route, the key is stored with a hash of the
  canonical request and the resulting operation ID.
- Repeating the same request returns the existing operation. Reusing the key
  with a different payload returns `409`.
- Keys expire after a configurable window. OpenStack-level idempotency limits
  still apply; the console never retries non-idempotent creates on its own.

## Versioning and compatibility

- `/api/v1` is the compatibility boundary. Additive fields and endpoints are
  allowed within v1; breaking changes require `/api/v2`.
- Deprecations are announced in documentation with a migration window.
- The OpenAPI document is generated from route definitions (Topcoat's OpenAPI
  support or an equivalent maintained generator) and committed once routes
  exist. CI checks that it matches the implementation.
- The HTML UI is not a versioned public API; its routes and markup may change.
