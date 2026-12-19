# Security policy

## Reporting a vulnerability

Do not open a public issue for a suspected security vulnerability.

Use GitHub's private vulnerability reporting for this repository if enabled, or
contact the maintainers privately through the `tikloud` organization. Include:

- affected component and version/commit;
- deployment details relevant to the issue (database, reverse proxy, configured
  OpenStack release);
- reproduction steps or a proof of concept;
- potential impact, especially whether credentials, session tokens or
  cross-project data could be exposed.

Please avoid including real OpenStack credentials, tokens or production data in
reports. Use synthetic values where possible.

## Security-sensitive areas

This repository currently contains design documentation. Once implementation
exists, the highest-risk areas are expected to be:

- Keystone credential handling and session issuance;
- encrypted credential storage and key handling;
- CSRF, cookie and origin validation;
- isolation between clouds, projects and sessions;
- SSRF and TLS handling for administrator-registered cloud endpoints;
- audit/log redaction of tokens and secrets;
- image upload handling and request-size limits;
- authorization decisions delegated to OpenStack.

Design details are in [`docs/authentication-security.md`](docs/authentication-security.md).

## Supported versions

Security fixes are applied to the latest released version once releases exist.
Before the first executable release, security reports apply to the current
`main` design and documentation.
