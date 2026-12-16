# Security policy

## Supported versions

Only the latest release gets fixes. Update to it before reporting.

## Reporting a vulnerability

Please **do not open a public issue**. Report it privately: **Security** tab of this repository →
**Report a vulnerability**
([direct link](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/security/advisories/new)).

Include the version, how to reproduce it (a net file, if one triggers it) and what an attacker could
do. You will get an answer within a week; once it is fixed, you are credited in the advisory unless
you prefer not to be.

## Scope

Petri Illustrator is an offline desktop application. In scope: anything a crafted net file (native
JSON or PNML) can do when opened — crashes, hangs, excessive memory use, writing files elsewhere —
and problems in released binaries.

Out of scope: wrong simulation results (open a bug report instead) and issues in third-party
dependencies that are already public (they are updated through Dependabot).
