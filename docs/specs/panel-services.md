# Services in the panel

- Status: draft. It follows decision 0017, which Marcos approved; he has not read this text yet.
- Issue: #29

## Goal
From the browser one installs Multimedia, turns an app off and on, and updates. Before anything
changes, the panel shows what will change and waits for a yes.

## Requirements
- R1 **Install.** With no apps yet, the panel offers Multimedia: which apps it brings, what is
  needed, and where the films go: the server's disk or another one that is mounted, with its free
  space. It says at once if something prevents it. Nothing changes until it is confirmed.
- R2 **Turn off and on.** An app can be turned off. It stays off, also after a restart of the
  server, a repair or a backup, until it is turned on. It is not a problem: the panel shows it as
  off. Before turning it off, the panel names the apps that use it.
- R3 In the terminal: `odiseus stop <service>` and `odiseus start <service>`. Off is manual mode
  for its container, so nothing else in Odiseus needs to know about it. An app that is off holds
  back neither Caddy nor the other apps.
- R4 **Update.** When this Odiseus carries newer versions than the installed ones, the panel says
  so, and lists each app with its version now and after. Nothing is updated without the button.
- R5 `odiseus update all <package>` updates every app that changes, one after another, each with
  the rules of [update-one-app](update-one-app.md): its own copy, its own checks, and back by itself
  if it fails. The first one that does not end well stops the rest. The apps already updated stay
  so, since each was checked with its connections, and the same command goes on with what is left.
- R6 An app that has a new version and is off, or in manual mode, stops `update all` before it
  begins. One that is off and does not change holds nobody back.
- R7 An update that was cut can be finished, or taken back, with a button.
- R8 All of it goes through the jobs of step 2: one at a time, with its progress, and it goes on
  if the page is closed.

## What the user must know
- New versions come with a new Odiseus. Updating Odiseus itself is still done in the terminal.
- Where the films go cannot be changed later from the panel.

## Out of scope
- Removing apps or packages, loose tools, a package of one's own, automatic updates, and the
  update of Odiseus from the panel.

## Acceptance criteria
- [x] R2, R3 Tests: an app that is off is not started, not judged and does not hold Caddy.
- [x] R4-R6 Tests: several images; the second one fails; carrying on; a cut; one that is off.
- [x] R1 Lab, in the browser: from a server with only a name to Multimedia working, on another
  disk; and a disk that is too small.
- [x] R2 Lab: off, restart of the server, repair, backup, and on.
- [x] R4, R5, R7 Lab: two apps with real older versions updated from the panel; one that fails; a
  kill in the middle, finished and taken back.

## Open questions
- None.
