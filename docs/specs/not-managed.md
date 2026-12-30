# What Odiseus does not manage

- Status: approved by Marcos on 2026-12-30, screens to be drawn before coding
- Decision: [0027](../decisions/0027-scope-v09.md)

## Goal
Whoever already had other services in the server sees them in the panel, marked "not managed". Odiseus does not touch
them. It is the first step for the change of manager of v2.0.

## Requirements
- R1 The panel lists the Docker containers that Odiseus did not make, together when they belong to the same Compose
  project. With none, the section does not appear.
- R2 Each one shows its name, if it is running, since when, the memory it uses and what it takes on the disk without its data.
  In the details, its image and the ports it publishes.
- R3 **Only looking.** There is no button to stop, start, update or delete, and the service has no order for it either.
- R4 One sentence explains what "not managed" means: Odiseus did not install it, does not look after it, and it is not in
  its backups.
- R5 That one of them is stopped or fails is not a problem of the server: it does not change "everything is fine" and
  sends no notice.
- R6 What Odiseus uses for itself, as the tunnel, is not in the list. Odiseus knows its own by its record, not only by the
  name, so nothing passes for its own by being called the same.
- R7 Variables, labels, orders and folders of those containers are never sent to the browser or written in a log: there may
  be passwords in them. Their names are shown as text, never as part of the page.
- R8 If Docker does not answer in time, it says that it could not look. It never says that there is nothing.
- R9 What adding a function would clash with, such as a port already taken, names the service that has it.

## Out of scope
- Managing them, taking them over (v2.0), services outside Docker, and other computers.

## Acceptance criteria
- [ ] R1, R5 to R8 Tests with recorded answers of Docker: none, a project, a loose one, one with the name of an app of
  Odiseus, one with a password in a variable, and Docker not answering.
- [ ] R1 to R5 Lab, in the browser: three containers from outside, one of them stopped. The state of the server does not change.
- [ ] R3 Nothing in the interface of the service accepts the name of one of them to act on it.
- [ ] R9 Lab: a port taken by one of them.

## Open questions
- None.
