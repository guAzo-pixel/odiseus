# Doctor

- Status: implemented
- Issue: #11

## Goal
`sudo odiseus doctor` explains why an app does not load. It says what it checked, what it
only suspects, and what to do next.

## Requirements
- R1 **Reads only.** It never repairs, restarts or writes settings. (It takes the run lock.) `odiseus doctor <service>`
  looks only at that app and what it needs.
- R2 **Facts and guesses apart.** "Checked" holds only what was seen. "Probable cause" names
  the fact behind each guess and says it is one. "What to do" gives the next command.
- R3 **The first cause, not the consequences.** Look at Docker, the data disk, free space,
  work left halfway, containers, answers, answers through Caddy, and settings. What needs
  something broken is "not checked", with the reason, not one more problem.
- R4 For a container that is down or silent, show Docker's status and look for known
  messages in its last log lines. Name the message; never print a log line, because it can
  hold secrets.
- R5 Operations in manual mode are the user's: they are listed, not judged, and neither is
  what needs them. The advice must work: `install` leaves alone what depends on them, and
  does not restart an app that is up but silent.
- R6 If everything is right, say what cannot be seen from the server: the other device and
  the network between them.
- R7 Exit code 0 when no problem was found, 1 when there is one or it could not look.

## Out of scope
- Repairing (`odiseus install` does it, and asks), watching over time, and notifications.
- Checking that films play, or internet services such as indexers.

## Acceptance criteria
- [x] R2, R3, R5: tests with a double: one stopped app gives one problem; what depends on it
  is not checked; manual operations are not problems; no guess without its fact.
- [x] R4: test: a secret in a log is not in the report.
- [x] Lab, healthy server: no problems, exit 0.
- [x] Lab: a stopped app, Caddy stopped, a port taken, a changed API key, a full disk, Docker
  stopped and a cut backup: each names the right cause. The command it
  gives was checked to repair the stopped app, Caddy, the port and Docker.

- [x] Lab, after the review: a paused app, an app stopped behind a manual `compose.yaml`, media on
  another disk, that disk not mounted, and a read-only state folder.

## Open questions
- None.
