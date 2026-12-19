# 0015: Shared services

Date: 2026-12-19

## Decision
A service such as qBittorrent is installed once per server and can be used by
several packages. qBittorrent is part of the Multimedia package, and future packages
that need a download client connect to the same instance instead of installing another.

- Odiseus records, for each installed service, which packages use it.
- Removing a package never removes a service another package still uses.
- A service's identity (its name on the server) does not depend on the package that
  installed it first.

## Why
Marcos expects many more apps to use qBittorrent. Installing one copy per package
would waste resources, split downloads across clients and break hard links.
Codex's audit also warned that uninstalling a package must not remove services
other packages depend on.

## Cost
State (#6) must track services and packages separately, with a usage count.
Packages need a way to say "use the shared qBittorrent" (to design when the second
package arrives; v0.1 only has Multimedia).
