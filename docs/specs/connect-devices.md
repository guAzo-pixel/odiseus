# Spec: Connect the phone and the computer

Status: approved
Date: 2026-12-24
Decision: [0022](../decisions/0022-scope-v05.md)

## What it does
The panel says, with the address of this server, how to have the photos and the files on the phone and
on the computer, and how to give an account to each person of the family.

## Rules
- R1 It only shows the apps that are installed, each with its own steps, folded until they are opened.
- R2 The apps are taken from the stores and pages of who makes them: the panel links to them and hands over
  nothing itself. The links do not say where they come from.
- R3 The address is written in the steps and can be copied. The password is not there: it has its own
  button, which asks for the passkey.
- R4 It says what is needed away from home: the access of Odiseus and Tailscale on that device.
- R5 It warns of what can lose something: not to delete from Google Photos before trying the second copy,
  that the folder of the computer has to be a new one, and that deleting in it deletes everywhere.
- R7 The password of the apps is only for the administrator: the others get their account first.
- R6 Photos go with Immich. OpenCloud on the iPhone only sends them while it is open.

## Out of scope
- Setting up a device by itself, a link with the address inside, and making accounts from the panel.

## Acceptance criteria
- [x] R1-R5 Lab: the page at the width of a phone, in both languages.
- [x] Lab: the server lets the apps for iPhone, Android and computers in, each with its own sign-in.
- [x] Lab: the program for computers sends and brings 201 files, changes one and deletes another, between
  two folders. It was its version without windows, for Linux.
- [ ] With real devices: a document saved on the computer is opened on a phone away from home. Marcos.

## Open questions
- None.
