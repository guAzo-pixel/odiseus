# Odiseus as a system service

- Status: implemented
- Issue: #25

## Goal
Odiseus is always there, also after a restart, ready for the panel to ask it for things. A long
job does not depend on a terminal or a browser staying open.

## Requirements
- R1 The install command also starts a systemd service, now and with the server. Repeating the
  command moves the service to the new version. `sudo systemctl edit odiseus` changes it, and
  Odiseus never overwrites that.
- R2 **No network.** The service answers only on `/run/odiseus/odiseus.sock`, which only root can
  open. The panel (steps 3 and 4) will be the only way in from the network, with login.
- R3 **Few orders.** It accepts `install`, `update`, `backup` and `doctor`, with official packages
  only, and refuses anything else. One exception: an update that was cut is finished with the
  package root began it with in the terminal. Passwords have no order that returns them, and the
  output is the one of the terminal, with Odiseus's own secrets removed.
- R4 **A job is the same command as in the terminal**, run apart by systemd (`odiseus-job-<id>`). It
  goes on if the service stops, fails or is updated. A terminal and a job cannot change the
  server at the same time: the lock is the same.
- R5 One job at a time. Asking for another answers which one is running. Each job says what was
  asked, when, its output, and whether it is running, done, failed or was interrupted. The last
  20 are kept.
- R6 **The terminal does not need the service.** If the service is broken, every command still
  works.
- R7 The service runs as root with systemd's limits: no network, no capabilities, and the system
  read-only. That contains mistakes. It is not a wall against an attacker who takes control of
  it: whoever can ask systemd or Docker for things controls the server. The real protection is
  R2 and R3, and the login of step 4.

- R8 (added 2027-01-01) **A laptop goes on with its lid closed.** Installing the service, with the
  command or with the USB stick, and updating it tell `systemd-logind` to ignore the lid, with a
  drop-in of Odiseus. If somebody set a `HandleLidSwitch` setting by hand, Odiseus writes nothing
  and takes its drop-in away; one set later is honoured at the next periodic look (about ten minutes).
  A drop-in of Odiseus that somebody edited is left as it is.

## API
| Request | Answer |
| --- | --- |
| `GET /v1/health` | the version |
| `GET /v1/jobs` | the last jobs, oldest first |
| `POST /v1/jobs` with `{"do":"doctor"}`, `{"do":"install","package":"multimedia"}`, `{"do":"update","service":"radarr","package":"multimedia"}` or `{"do":"backup","folder":"/mnt/disk"}` | 202 and the job; 409 if one is running |
| `GET /v1/jobs/<id>` | the job and the end of its output |

## Out of scope
- The panel, network access, live state of the apps, questions in the middle of a job (one that
  would ask stops and says so), and cancelling a job.

## Acceptance criteria
In the lab (Ubuntu Server 26.04):
- [x] R1: installed with the script, it answers; after a reboot too.
- [x] R2: another user cannot open the socket; no new network port.
- [x] R4, R5: a backup goes on while the service is restarted; a second job is refused; a job that
  is killed appears as interrupted and the next one works.
- [x] R6: with the service stopped, `odiseus status` works.

- [x] R8 (a 26.04 container with its `systemd-logind`, not the lab VM): `busctl get-property org.freedesktop.login1 /org/freedesktop/login1
  org.freedesktop.login1.Manager HandleLidSwitch` says `ignore`, and after setting `suspend` by hand it
  says `suspend`.
- [ ] R8: a real laptop with its lid closed answers an hour later.

## Open questions
- None.
