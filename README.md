# Odiseus

Odiseus is a tool to install and manage a home server on Ubuntu Server, simply and securely.

> Status: v0.1, a first internal version. It installs the Multimedia package on one server,
> updates an app, backs up and restores, and explains what is wrong. It is tested on virtual
> machines only, and has no web panel, HTTPS or local names yet: see the [roadmap](docs/roadmap.md).

## Try it
On a spare or virtual machine with Ubuntu Server 26.04 (amd64) and 10 GB free:

```sh
curl -fsSL https://github.com/guAzo-pixel/odiseus/releases/latest/download/install.sh | sudo sh
sudo odiseus install multimedia
```

The first command adds the `odiseus` program and starts its service; repeat it to update Odiseus.
The second one says what it will do and asks first.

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
