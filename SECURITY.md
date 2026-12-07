# Security policy

## Supported versions

Security fixes go into the latest 1.x release only. Upgrading within 1.x
doesn't break code written against an earlier 1.x release, so update to the
latest one to get a fix.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: on the repository's **Security**
tab, choose **Report a vulnerability**. Don't open a public issue or pull
request for a security problem.

Say which version, feature flags and backend are affected, how to reproduce the
problem, and what an attacker could do with it. The maintainers handle reports
on a best-effort basis and reply on the report itself. If you want credit, the
advisory will name you.

Security bugs are most likely in the code that writes escape sequences to the
terminal, the input parsing in the crossterm and web backends, and the file
picker, which reads the filesystem.
