# Odiseus

Odiseus is a tool to install and manage a home server on Ubuntu Server, simply and securely.

> Status: early design. Nothing is usable yet. The first internal version (v0.1)
> only installs the Multimedia package on one server: see the [roadmap](docs/roadmap.md).

## What makes it different
- **Truly free.** AGPL-3.0, no paid tiers, no app limits.
- **Connected packages.** Install a whole package (for example, a media server with
  Jellyfin, the *arr apps and a download client) already wired together and working.
- **Your files are yours.** Services are plain Docker Compose files that experts can edit;
  Odiseus never overwrites your changes without asking.
- **Names, not ports.** Every service gets a local name with HTTPS through Caddy and local DNS.
- **Secure by default, never forced.** Passwords and 2FA are strongly recommended, not imposed.
- **A tool, not a distro.** It runs on top of Ubuntu Server and can live alongside other services.

## Project docs
- [Specs](docs/specs/): what each feature must do, written before the code.
- [Decisions](docs/decisions/): why the project is built the way it is.

## License
[GNU Affero General Public License v3.0 or later](LICENSE).
