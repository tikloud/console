# Product scope

## Problem

OpenStack exposes a large, service-by-service REST API with microversions,
asynchronous operations, project scoping and service-specific error shapes.
Horizon provides a dashboard, but teams standardizing on Rust for operational
software need a console that shares their runtime, deployment model and typed
client libraries.

`console` should make common project and operator tasks fast and legible while
remaining honest about OpenStack semantics: actions are asynchronous, failures
carry request IDs, and permissions are decided by OpenStack.

## Users

| User | Needs |
|---|---|
| **Project member** | See the project's servers, images, volumes and networks; create and manage their own resources |
| **Project operator** | Investigate failures, follow asynchronous operations, inspect quotas and refresh stale data |
| **Cloud administrator** | Register clouds, choose region/interface defaults, manage console access and review audit history |

Local console accounts are not a second identity system. Identity, roles and
project membership come from Keystone. Local data is limited to console
preferences, cloud registration, sessions and operational records.

## Product principles

1. **OpenStack is authoritative.** Every permission check, quota decision and
   lifecycle transition is made by OpenStack. Cached data never grants access.
2. **Say what is happening.** Asynchronous work is shown as an operation with a
   durable state, not as a spinner that disappears.
3. **Failures are actionable.** Show the OpenStack message, HTTP status,
   request ID and affected resource; never expose credentials or raw tokens.
4. **Server-rendered first.** Pages work without a client-side build pipeline;
   interactivity should degrade to normal forms and navigation.
5. **One path for every action.** Topcoat pages and Axum JSON endpoints call the
   same domain services and apply the same validation and audit rules.
6. **Cloud isolation is structural.** Every query and command carries an
   explicit cloud and project scope; there is no implicit "current cloud" in the
   data layer.
7. **Secrets are liabilities.** Store the minimum needed to refresh a session,
   encrypt it, redact it and delete it when no longer needed.

## First release: OpenStack 2026.2

The first slice targets the OpenStack **2026.2 (Hibiscus)** release and the
corresponding Rust client versions recorded in
[`tikloud/openstack-rust`](https://github.com/tikloud/openstack-rust). It uses:

- Keystone for login, scoping and the service catalog;
- Nova for servers and flavors;
- Glance for images;
- Neutron for networks, subnets and routers;
- Cinder for volumes and snapshots;
- Placement indirectly through Nova and quota summaries.

## MVP capabilities

### Accounts and clouds

- Register one or more OpenStack clouds with a display name, auth URL,
  interface (public/internal/admin), default region and optional CA bundle.
- Sign in with Keystone username/password and select an authorized project or
  domain scope.
- Switch project scope without changing the local console session.
- Sign out and invalidate the local session and cached credentials.
- Support application credentials as a second authentication method after the
  password flow is stable.

### Inventory

- Dashboard with counts and selected quota/usage summaries for the active
  project.
- Paginated, filterable lists and detail pages for:
  - servers, flavors and key pairs;
  - images and image visibility;
  - networks, subnets and routers;
  - volumes, snapshots and volume types.
- Show whether displayed data is fresh, refreshing or stale, and offer a manual
  refresh.
- Surface OpenStack request IDs for failed refreshes.

### Actions

| Service | Actions in MVP |
|---|---|
| Nova | Create server, start, stop, reboot (soft/hard), delete |
| Glance | Create image from URL or upload, update visibility, delete |
| Neutron | Create/delete network, create/delete subnet, create/delete router |
| Cinder | Create volume, attach/detach volume, delete volume |

Every action must:

1. ask for confirmation when destructive or difficult to reverse;
2. submit through the typed OpenStack client with project scope;
3. create an operation record with actor, target, request ID and timestamps;
4. mark affected cached resources as transitional and refresh them on a
   short-interval schedule;
5. report completion or failure on the operation page and in the resource view.

### Operational visibility

- Operation history and audit log for the active cloud/project.
- Health/readiness endpoints for deployment checks.
- Structured, redacted request and worker logs.

### Explicitly not in the first release

- Creating or editing Keystone users, projects, roles or role assignments.
- Managing service endpoints or policy files.
- Horizon plugin compatibility.
- Billing, metering or chargeback.
- Object browser functionality for Swift.
- Full administrative inventory across all projects.
- Real-time collaborative editing or WebSocket event streams from OpenStack.

## Later modules

Each later service is a module with its own routes, sync handler and typed
actions, activated only when its client is pinned and its spec is supported:

- Octavia — load balancers, listeners, pools, members and health monitors.
- Ironic — bare-metal nodes, ports and provisioning states.
- Designate — zones and recordsets.
- Manila — shares, share networks and access rules.
- Barbican — secrets and containers, with careful handling of secret values.
- Magnum — cluster templates and clusters.
- Cyborg — accelerator requests and device profiles.
- Swift — container/object browser with streaming uploads and downloads.

Placement resource-provider views are also a later operator feature.

## Non-goals

- **Not an OpenStack control plane.** The console does not implement Nova,
  Neutron, Keystone or any other OpenStack API, scheduler, database or driver.
- **Not a generic workflow engine.** Operations are tracked OpenStack requests,
  not arbitrary DAGs.
- **Not an Infrastructure-as-Code replacement.** It complements Terraform,
  OpenTofu, Heat and CLI tools; it does not own desired-state reconciliation.
- **Not a monitoring system.** Health information is limited to resource state
  and request outcomes available from OpenStack APIs.
- **Not a multi-tenant local authorization system.** Local console roles are
  limited to who may register/manage cloud connections; resource permissions
  remain in Keystone.

## Success criteria for the first release

- A user can sign in to a configured cloud, switch projects and sign out without
  exposing tokens or credentials to the browser.
- A project's core inventory is visible from cache, refreshes automatically and
  can be refreshed on demand.
- Every MVP action is available from Topcoat and the JSON API through one domain
  path, records an auditable operation and reflects its final state.
- A failed OpenStack request displays a useful message and request ID without
  leaking secrets.
- Mock-based integration tests cover login/logout, cache sync, every action and
  failure paths; live-cloud testing is opt-in.
- The application can be deployed as a single process with PostgreSQL and an
  explicit encryption-key configuration.

## Constraints

- Topcoat is pre-1.0 and may introduce breaking changes; the UI layer must be
  replaceable without rewriting the domain layer.
- Toasty behavior varies by database driver; portable queries and migrations
  must be verified on SQLite and PostgreSQL.
- OpenStack deployments differ in enabled extensions, microversions and network
  policy; the console must degrade gracefully when an optional feature is
  unavailable.
- The generated clients flatten some OpenStack union types. The console's
  high-level services must expose intent-level methods instead of leaking raw
  generated models into views.
