# Security policy

## Supported versions

Security fixes are made on `main` and shipped in the latest published
[GitHub release](https://github.com/tayvarn/framyne/releases). Please check that
you are running the latest release before reporting a problem.

## Reporting a vulnerability

**Do not open a public issue for a security vulnerability.**

Report it privately through GitHub's private vulnerability reporting:

<https://github.com/tayvarn/framyne/security/advisories/new>

If that page is not available, email [hello@tayvarn.net](mailto:hello@tayvarn.net)
with `Framyne security` in the subject.

Please include:

- the Framyne version shown in **Settings → About** and your platform;
- steps to reproduce, or a proof of concept;
- the impact and any mitigation you know of;
- whether the issue also affects upstream
  [Rune](https://github.com/anomalyco/rune).

Never include real VNC passwords, keychain secrets or credentials for systems
you do not own. Use a test server and a throwaway password.

## What to expect

The maintainers aim to acknowledge a report within 5 working days, confirm the
impact and agree a disclosure plan with you. Fixes and advisories are published
in a GitHub security advisory and in the next release. Credit is given unless
you prefer otherwise.

## Scope

This policy covers Framyne's source code, release artifacts and GitHub
workflows in this repository. Vulnerabilities in Rune or another dependency
should also be reported upstream, and here as well if they affect Framyne
users. Good-faith security research is welcome; do not access data or systems
you do not own or disrupt other users.
