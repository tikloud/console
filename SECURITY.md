# Security policy

## Reporting a vulnerability

Do not open a public issue for a suspected security vulnerability in the Ti
Kloud Console. Use GitHub's private vulnerability reporting for this repository
if enabled, or contact the Ti Kloud maintainers privately through the `tikloud`
organization.

Include:

- affected component/commit or deployed Console feature;
- reproduction steps or proof of concept;
- potential impact, especially account takeover, cross-organization/project
  access, credential exposure or control-plane compromise.

Do not include real customer data, passwords, tokens, invitation links or
OpenStack credentials. Use synthetic values where possible.

## Scope

This repository currently contains design documentation for
`console.tikloud.org`. Once implementation exists, security-sensitive areas
include:

- Ti Kloud accounts, sign-up/login, email verification and password reset;
- sessions, cookie handling, CSRF and Origin validation;
- organization/project roles and tenant isolation;
- invitation tokens and membership changes;
- control-plane service authentication and request context;
- encrypted secrets and token/password hashing;
- audit/log redaction and email link safety;
- billing/payment data when that later phase is designed;
- deployment at `console.tikloud.org` (TLS, headers, dependencies).

The design threat model is in
[`docs/authentication-security.md`](docs/authentication-security.md). Organization
security/compliance goals are in
[`tikloud/tikloud`](https://github.com/tikloud/tikloud/blob/main/docs/security-compliance.md).

## Supported versions

No executable Console release exists yet. After launch, security fixes apply to
the currently deployed production version and `main`.
