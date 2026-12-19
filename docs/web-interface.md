# Web interface

## Principles

- **Server-rendered first.** Navigation, tables, detail pages and forms work as
  ordinary HTTP requests. Client-side reactivity enhances them; it is not
  required to reach or complete a workflow.
- **Topcoat-native.** Pages and components use Topcoat's view macros, module
  routing, signals/shards where appropriate, vendored Topcoat UI components and
  the asset pipeline.
- **Operational clarity.** Every list shows freshness; every action shows its
  operation state; every OpenStack failure shows a useful message and request
  ID.
- **No secrets in the page.** Tokens, passwords and application-credential
  secrets are never serialized into HTML, attributes, JavaScript, URLs or error
  output.
- **Progressive enhancement.** Controls that require reactive JavaScript have a
  normal form or link equivalent.

## Application shell

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Cloud selector │ Project selector │ Refresh all │ User menu          │
├───────────────┬──────────────────────────────────────────────────────┤
│ Dashboard     │ Page header: title, scope breadcrumb, freshness      │
│ Compute       │                                                      │
│   Servers     │  Content: tables, details, forms, operation timeline │
│   Flavors     │                                                      │
│   Key pairs   │                                                      │
│ Images        │                                                      │
│ Network       │                                                      │
│   Networks    │                                                      │
│   Subnets     │                                                      │
│   Routers     │                                                      │
│ Storage       │                                                      │
│   Volumes     │                                                      │
│   Snapshots   │                                                      │
│ Operations    │                                                      │
│ Audit         │                                                      │
│ Settings      │                                                      │
└───────────────┴──────────────────────────────────────────────────────┘
```

- The header always shows the active cloud and Keystone project/domain scope.
  Switching either is explicit and reloads the current section in the new
  scope.
- The sidebar collapses resource links for services missing from the catalog
  and marks unavailable services instead of showing dead links.
- Administration links appear only for console administrators.
- A signed-in page shows the Keystone user display name and project name, not
  the token or token ID.

## Page map

Exact URLs are illustrative; route names follow Topcoat's module-routed pages.

| Page | Path | Purpose |
|---|---|---|
| Sign in | `/signin` | Choose cloud, enter Keystone credentials and requested scope |
| Dashboard | `/` | Project overview, resource counts, quota highlights, recent operations |
| Cloud connections | `/admin/clouds` | List, add, edit, disable clouds (console admin) |
| Cloud form | `/admin/clouds/new`, `/admin/clouds/:id` | Register/update auth URL, interface, region, CA settings |
| Servers | `/compute/servers` | Paginated/filterable server inventory with freshness |
| Server detail | `/compute/servers/:id` | Metadata, addresses, flavor/image links, console log entry point, action menu |
| Server create | `/compute/servers/new` | Name, flavor, image, network, key pair, security groups (as available) |
| Flavors | `/compute/flavors` | Flavor list and details |
| Key pairs | `/compute/keypairs` | Key pair list, create/import, delete |
| Images | `/images` | Image list, visibility, status, size |
| Image detail | `/images/:id` | Properties, members/visibility, lifecycle status |
| Image create | `/images/new` | Create from URL or upload, name, disk format, visibility |
| Networks | `/network/networks` | Networks and shared/external indicators |
| Network create | `/network/networks/new` | Name, admin state, shared/external (permission allowing) |
| Network detail | `/network/networks/:id` | Subnets, ports summary, related routers |
| Subnets | `/network/subnets` | Subnet list |
| Subnet create | `/network/subnets/new` | Network, CIDR, IP version, gateway, allocation pool, DNS |
| Routers | `/network/routers` | Router list and external gateway |
| Router detail | `/network/routers/:id` | Interfaces and routes summary |
| Volumes | `/storage/volumes` | Volume list, status, size, attachments |
| Volume create | `/storage/volumes/new` | Name, size, volume type, source (none/image/snapshot/volume) |
| Volume detail | `/storage/volumes/:id` | Attachments, snapshot actions, metadata |
| Snapshots | `/storage/snapshots` | Snapshot list and create/delete |
| Operations | `/operations` | Current user's and project's recent operations |
| Operation detail | `/operations/:id` | Timeline, status, target, request ID, sanitized error |
| Audit | `/audit` | Filterable audit events for administrators/operators |
| Settings | `/settings` | Display preferences, default scope, session details |

Resource detail pages for resources created from a list redirect to the detail
page and display the accepted operation immediately.

## Data table pattern

Every resource list uses one consistent table component:

- server-side pagination with page size preference;
- filters encoded in the query string so links and refresh preserve them;
- sortable columns only where the cache/API can sort efficiently;
- status badge with accessible text (not color alone);
- name cell links to detail; secondary identifiers are copyable;
- actions menu contains only actions valid for the displayed state, but the
  server re-validates every submitted action;
- last refreshed time and a refresh button in the table header;
- empty states distinguish "no resources", "filter matched nothing" and
  "service unavailable or not synchronized";
- loading/refresh state keeps existing rows visible rather than blanking the
  table.

## Detail pages

A detail page combines:

1. identity header: name, OpenStack ID, status, owning project;
2. key attributes grouped by service semantics;
3. related resources as links (flavor, image, network, volume attachments);
4. applicable actions with confirmation;
5. recent operations and failures for the resource;
6. a raw JSON disclosure containing only the sanitized projection already
   permitted to the user.

OpenStack IDs are selectable/copyable. Links to services that are unavailable
in the deployment render as plain values.

## Action flows

### Form submission

1. User opens a form from a list or detail page.
2. Client-side validation provides immediate feedback where available.
3. Submission posts to the server with session and CSRF protections.
4. Server validates again through `console-core`, calls OpenStack and records an
   operation.
5. Success redirects to the operation or target detail page with a flash
   message. Failure re-renders the form with field errors (for validation) or a
   clear upstream error panel (for OpenStack rejection) preserving safe input.

### Destructive confirmation

Stop, reboot, delete, detach and similar actions show a confirmation dialog or
dedicated confirmation step that names the resource, scope and consequence.
Hard delete requires explicit confirmation and never uses a default-focused
"Confirm" button.

### Operation feedback

- The operation page shows submitted, accepted/polling, succeeded, failed or
  timed-out state with a timeline and request IDs.
- While active, the page refreshes its status area using Topcoat's server-driven
  update features when supported by the pinned version. If unavailable, a
  normal refresh link/button and a small progressive-enhancement mechanism are
  used.
- Terminal failures render the OpenStack error title/message and request ID with
  guidance to refresh authoritative state.
- Operation pages never claim success solely because an HTTP call returned 202.

## Topcoat usage boundaries

- Use Topcoat's `view!` markup, components and layout system for all HTML.
- Use signals for ephemeral local UI (dialog visibility, disclosure, filter
  inputs) where it improves experience without hiding server validation.
- Use server re-render shards for data that must update from the server (for
  example operation status or filtered results) only after verifying their
  behavior in the compatibility spike.
- Vendored Topcoat UI components are copied into the web crate and may be
  restyled; domain code never imports them.
- Formatting uses Topcoat's formatter as part of the future CI checks.

## Accessibility

Target WCAG 2.2 AA:

- semantic landmarks, headings, table captions/scopes and form labels;
- full keyboard operation, visible focus and logical focus order;
- status changes and validation errors announced through appropriate live
  regions where dynamic updates are used;
- status not conveyed by color alone;
- contrast checked for default and vendored component themes;
- reduced-motion preferences respected for any transitions;
- confirmation dialogs trap focus, restore focus on close and can be cancelled
  with Escape;
- timeouts and session expiry warn the user and allow re-authentication without
  silently discarding unsaved form input where feasible.

## Responsive behavior

- Tables become horizontally scrollable or collapse secondary columns on narrow
  screens; critical actions remain reachable.
- Navigation collapses to a drawer with keyboard support.
- Forms use single-column layout on narrow viewports.
- No feature depends on hover.

## Visual language

- Clean, dense operator UI using Topcoat UI primitives with a small design token
  layer for spacing, color and status semantics.
- Status colors: neutral (unknown), informational (transitional), success
  (active/available), warning (degraded/stale), danger (error/disabled).
- Icons accompany text labels; resource type icons are consistent across
  sidebar, lists and details.

## Deferred UI work

- Service modules beyond the five core APIs.
- Cross-project operator inventory views.
- Saved filters and custom dashboards.
- Guided server creation (networking/security group recommendations).
- Embedded serial/VNC console access (requires careful proxy and authentication
  design).
- Internationalization and timezone preferences beyond the initial locale.
