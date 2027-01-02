# Roadmap

## v0.8: installing with a USB stick
Defined in [decision 0025](decisions/0025-scope-v08.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | The stick, and looking at the computer | [usb-install](specs/usb-install.md) | Waits for the approval of the spec |
| 2 | The guide, the suggestion, erasing and installing | [usb-install](specs/usb-install.md) | Not started |
| 3 | The installed server and its screen | [usb-install](specs/usb-install.md) | Not started |
| 4 | The two codes and their pages | [usb-install](specs/usb-install.md) | Not started |
| 5 | The guide of the name | [usb-install](specs/usb-install.md) | Not started |
| 6 | The guide to burn it, and the whole journey | [usb-install](specs/usb-install.md) | Not started |

## v0.7: everything inside Odiseus
Defined in [decision 0024](decisions/0024-scope-v07.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Photos: see them | [photos-inside](specs/photos-inside.md) | Done |
| 2 | Photos: upload and download | [photos-inside](specs/photos-inside.md) | Done |
| 3 | Photos: delete and get back | [photos-inside](specs/photos-inside.md) | Done, except on real devices |
| 4 | Files, the same | [files-inside](specs/files-inside.md) | Done |
| 5 | Plain names in the whole panel | [plain-names](specs/plain-names.md) | Done |
| 6 | The assistant for the access away from home | [away-assistant](specs/away-assistant.md) | Done, except with another person |

## v0.6: the new design, in the real panel
Defined in [decision 0023](decisions/0023-scope-v06.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Draw every screen, in both styles | [panel-design](specs/panel-design.md) | Done |
| 2 | The spec, approved before any code | [panel-design](specs/panel-design.md) | Done |
| 3 | The pieces, and Classic in place of the old page | [panel-design](specs/panel-design.md) | Done |
| 4 | Modern: the ship, the sea and the scenes | [panel-design](specs/panel-design.md) | Done |
| 5 | The look in Settings, and the test with people | [panel-design](specs/panel-design.md) | Done, except the test with people |

## v0.5: your files at home
Defined in [decision 0022](decisions/0022-scope-v05.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Choose the app by testing it | [results](research/files.md) | Done |
| 2 | The Files package | [files-package](specs/files-package.md) | Done |
| 3 | Its backup, with the photos' protection | [files-backups](specs/files-backups.md) | Done |
| 4 | Bring back one file or one photo from the panel | [bring-one-back](specs/bring-one-back.md) | Done |
| 5 | Connect the phone and the computer | [connect-devices](specs/connect-devices.md) | Done, except with real devices |

## What comes after
Marcos left the way to v1 to Claude's judgement on 2026-12-24. Each milestone still waits for his
approval, and gets its own decision then.

- **With v0.8, in small steps** One line for the whole panel: the same situation looks the same in every screen
  (`docs/specs/one-line.md`).
- **After v0.8, before v0.9** The look of the player, from the player (`docs/specs/player-look.md`).
- **v0.9** Choose and remove, defined in [decision 0027](decisions/0027-scope-v09.md): protected downloads, language of the films, removing
  from the panel, music, audiobooks and recipes, what is not managed, and downloading a video.
- **v1.0** Nothing new: real machines, beginners, a security review by an expert, and the rights to the
  name and look of Ulysses 31.
- **v1.1 to v2.0** Approved by Marcos on 2026-12-30: asking and finding, leaving Google, the family, the home
  live, your way, and changing manager. See [decision 0026](decisions/0026-the-way-to-v2.md).
- **Psamate** is a separate project with its own versions.

## v0.4: your server away from home
Defined in [decision 0021](decisions/0021-scope-v04.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | The tunnel: the same addresses, away from home | [tunnel](specs/tunnel.md) | Done |
| 2 | Invite devices and remove them | [who-enters](specs/who-enters.md) | Done |
| 3 | What each one reaches | [who-enters](specs/who-enters.md) | Done |
| 4 | History: who connected and when | [visits](specs/visits.md) | Done |
| 5 | Notices on the phone when a backup or a disk fails | [notices](specs/notices.md) | Done |

## v0.3: your photos at home
Defined in [decision 0020](decisions/0020-scope-v03.md).

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Copies of large folders: only what is new | [photo-backups](specs/photo-backups.md) | Done |
| 2 | Several packages at once | [several-packages](specs/several-packages.md) | Done |
| 3 | The Photos package: Immich, ready for the phone app | [photos-package](specs/photos-package.md) | Done |
| 4 | What fits in this machine | [what-fits](specs/what-fits.md) | Done |
| 5 | Bring back a backup from the panel | [panel-restore](specs/panel-restore.md) | Done |

## v0.2: your server from the browser
Defined in [decision 0017](decisions/0017-scope-v02.md). Same rules as below: one spec for each
step, in this order.

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Ready download: one command, nothing to compile | [ready-download](specs/ready-download.md) | Done |
| 2 | Always on: Odiseus as a system service that the panel talks to | [system-service](specs/system-service.md) | Done |
| 3 | Names and HTTPS: DuckDNS first, one's own domain too | [names-and-https](specs/names-and-https.md) | Done |
| 4 | Secure entry: passkeys and recovery codes | [panel-entry](specs/panel-entry.md) | Done |
| 5 | State: everything is fine, or what to look at, with a repair button | [panel-state](specs/panel-state.md) | Done |
| 6 | Services: install, stop, start and update, showing first what will change. Also updates that touch several apps | [panel-services](specs/panel-services.md) | Done |
| 7 | Backups: scheduled, encrypted, and a warning when there is none | [scheduled-backups](specs/scheduled-backups.md) | Done |

## v0.1

v0.1 is defined in [decision 0010](decisions/0010-first-internal-version.md).
Each step is a spec in `docs/specs/` and then small PRs. Order matters: each step
uses what the previous one found.

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Multimedia wiring spike: what each connection needs, tested by hand on the VM | [multimedia-spike](specs/multimedia-spike.md) | Done: [results](research/multimedia-wiring.md) |
| 2 | Package format for one official package, based on the spike | [package-format](specs/package-format.md) | Done |
| 3 | State and steps: SQLite state, recorded steps, resume after interruption | [state-and-steps](specs/state-and-steps.md) | Done |
| 4 | `odiseus install multimedia`: preflight checks, compose, wiring, Caddy | [installer](specs/installer.md) | Done |
| 5 | Drift detection and manual mode ([decision 0012](decisions/0012-ownership-contract.md)) | [drift-and-manual-mode](specs/drift-and-manual-mode.md) | Done |
| 6 | Update one app to a newer pinned version | [update-one-app](specs/update-one-app.md) | Done |
| 7 | Backup and restore on a second VM | [backup-and-restore](specs/backup-and-restore.md) | Done |
| 8 | `odiseus doctor`: why a service does not load | [doctor](specs/doctor.md) | Done |

## Decisions still open (Marcos)
- Who reviews the technical side before recommending it to other people.
