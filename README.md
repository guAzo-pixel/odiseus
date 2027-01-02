# Odiseus

Odiseus is a tool to install and manage a home server on Ubuntu Server, simply and securely.

> Status: v0.7 keeps your photos, files and films at home, and you see and manage them from one web
> panel, at home or away. It gives the server a name with HTTPS and makes encrypted backups. See what
> comes next in the [roadmap](docs/roadmap.md). It is tested on virtual machines only, so keep another
> copy of your photos and files.

## Try it
On a spare or virtual machine with Ubuntu Server 26.04 (amd64). One package needs 4 GB of memory;
Multimedia and Photos together, 8 GB. For the name, make a free one at
[DuckDNS](https://www.duckdns.org) and have its token at hand:

```sh
curl -fsSL https://github.com/guAzo-pixel/odiseus/releases/latest/download/install.sh | sudo sh
sudo odiseus name set <name>.duckdns.org
sudo odiseus panel link
```

The last command gives a number of six digits to write on a computer, at `https://<name>.duckdns.org`.
With `--phone` it gives a drawing for the camera of a phone.

To check the installer before running it, download it and verify that GitHub built it from this
repository, with the [GitHub CLI](https://cli.github.com) signed in (it can be done on another
computer, and then compare the file):

```sh
curl -fsSLO https://github.com/guAzo-pixel/odiseus/releases/latest/download/install.sh
gh attestation verify install.sh --repo guAzo-pixel/odiseus && sudo sh install.sh
```

The apps and the panel answer only to the networks of your home. `sudo odiseus network` shows them,
and `sudo odiseus network allow <range>` adds one.

The first command adds the `odiseus` program and starts its service; repeat it to update Odiseus.
The second one gives the server its name, with HTTPS and without opening any port to the internet.
The third one shows a link and a QR code to enter the panel from your phone or computer, at home.
There you choose what to install. Everything can also be done from the terminal: `odiseus --help`.

## What makes it different
- **Truly free.** AGPL-3.0, no paid tiers, no app limits.
- **Connected packages.** Install a whole package (for example, a media server with
  Jellyfin, the *arr apps and a download client) already wired together and working.
- **Your files are yours.** Services are plain Docker Compose files that experts can edit;
  Odiseus never overwrites your changes without asking.
- **Names, not ports.** Every service gets a name with HTTPS through Caddy, without opening ports to the internet.
- **Secure by default, never forced.** Passwords and 2FA are strongly recommended, not imposed.
- **A tool, not a distro.** It runs on top of Ubuntu Server and can live alongside other services.

## Project docs
- [Specs](docs/specs/): what each feature must do, written before the code.
- [Decisions](docs/decisions/): why the project is built the way it is.

## License
[GNU Affero General Public License v3.0 or later](LICENSE).
