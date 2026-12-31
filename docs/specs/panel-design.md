# The new design of the panel

- Status: implemented, except the test with people
- Decision: [0023](../decisions/0023-scope-v06.md)
- Prototype: every screen, with invented data, private to Marcos and linked in the project thread. It is
  the reference: the panel is drawn as it is there, and what cannot be the same is told to Marcos before
  it changes (Marcos, 2026-12-25). Rounded corners are his own change to it.

## Goal
Whoever opens the panel knows in five seconds whether everything is fine and, if it is not, what to press.
The drawing is the way in: one touches an island, a boat or a night, and what can be done with it is
there. Everything the panel does today stays, in two styles, on a phone and on a computer.

## Requirements

### Places
- R1: Six sections, always in the same order: **Home, Services, Add, Photos and files, Devices,
  Backups**, and **Settings** apart. In a wide window they are across the top (Modern) or in a column at
  the left (Classic). Below 900 px they are a bar at the bottom, within reach of the thumb. In Modern a
  small ship sails under the section one is in, and Settings opens at the left over the place one was in.
- R2: Every screen has its own address (`#backups/key`), so back, forward, reload and a saved link work.
  An unknown address opens Home, and the old ones still work. No address holds a name, a code or a key.
- R3: Everything the panel does today has its place:

| Section | What is there | What the drawing is |
| --- | --- | --- |
| Before entering | First device, recovery codes, choosing the style, entering, entering with a code, a link that was used | A round gate that opens |
| Home | How everything is, what to do first, the rest of what needs a look, opening the main apps, last backup, versions to update | The ship is the server |
| Services | Apps by package, open, turn on and off, states, update, a setting changed outside, the password of the apps | An island for each thing |
| Add | The packages, the plan before installing, what does not fit, installing, bringing back a whole server | Islands of dots, not there yet |
| Photos and files | Open them, connect the phone and the computer, get back a file, a folder or a photo | A mountain of photos |
| Devices | What the tunnel is, entering Tailscale, approving, people, what each one opens, block, visits, adding, turning off | The device that is looked at, with your ship inside once it is yours. In the assistant, a buoy for each step |
| Backups | Prepare, key, where and how often, the last one of each kind, make one now, stop, what failed | The ship, and a copy of it below for each night |
| Settings | Devices that enter the panel, codes, notices, the look, version, leave, close all the sessions | None |

- R4: The menu marks the sections with something that needs a look, with a number and not only a color.
- R5: The bar is a search. It is on every screen, and Ctrl+K opens it. In Modern it is at the bottom, with
  «Functions», which shows everything the panel can do, grouped, and what is still to come. It finds it
  by its name or by the usual words for it, ignoring accents, and takes there, or does it at once where
  the list says so. It never does an action
  that changes something without the same question as its button. When it finds nothing it says so. What
  is typed is not sent or kept.

### Every screen
- R6: One heading that answers first, one or two sentences, and at most one yellow button: what is
  recommended. When there is nothing to recommend there is none.
- R7: Home never says that everything works while something needs a look, was not checked, or was checked
  too long ago. With several things, the heading is the most serious and all the others are below it.
- R8: The panel says that data is safe only when it has just checked it.
- R9: Updating is not offered while something is broken or its state is not known.
- R10: The words are first person and plain: what happened, what it means, what can be done. The
  technical part is inside «Details». Apps are called by what they do («Series»), and their own name can
  be chosen in Settings; Classic starts with their own names. English and Spanish are both complete.
- R11: Work in progress shows the step and says that the page can be closed. The bar fills only what is
  done. If nobody knows how much is left there is no number. On coming back, or from another device, it
  is still there.
  Turning an app off or on says what is happening and how it ended under that app, only while it agrees
  with the last look. A backup says which of its four steps it is on.
- R12: Everything that asked for a yes before still asks. This change touches no route of the server that
  acts, no permission and no check: only what is seen. The exception is the files of R25.

### The drawing
- R13: Everything drawn that can be touched has a button in the page that does the same.
- R14: What each thing means, always the same:

| What is seen | What it means |
| --- | --- |
| Whole ship | It was checked and everything works |
| Prow falling apart, a quarter of the ship at most, sail whole | Something failed |
| Prow coming back, step by step | It is being repaired; it is whole only at the end |
| Dimmed and still | The state is not known |
| Island made of letters | An app of the person |
| The same island, dimmed | It is turned off |
| Outline of dots | Not installed |
| Island rising from the water | Installing, by its real steps |
| Device of loose squares, with a red name | Somebody waits for a yes. It opens nothing until then |

- R15: What belongs to the person is made of letters, and what is outside is made of squares.
- R16: A drawing is whole or it is not there. Text never cuts a ship, a boat, an island or the line of
  the water: the water goes down, or what does not fit is not drawn and its button stays.
- R17: Each island has its name under it, and an app without a picture of its own shows its first letter.
  When they do not all fit, a button shows the others. On a phone five are drawn and the list has all.
  The rock of each one has the color of its service, and the light on their tops is the same for all
  (Marcos, 2026-12-26). In the other seas the rocks take a part of the color of their land. An app
  without a color of its own has the color of that land. The color never says a state.
- R18: The drawing never says something that the words do not. It is hidden from screen readers. If it
  fails, the screen stays and everything can be done.
- R19: It is made in the browser with our own code, without libraries. The waves are drawn 30 times a
  second, so that the drawing does not take a whole processor; a journey between places and the
  pointer have all the pictures that the device gives. It stops when the tab is hidden, and is still when the person or the device asks for less
  movement. What the person chooses in this browser goes before what the device asks (Marcos,
  2026-12-25), and Settings says so. Where drawing is slow, it draws fewer pictures.
- R20: The ship is one file, `ship.js`, that says how it is made and nothing else. Replacing the ship is
  replacing that file. `sea.js` draws one sea as wide as the window, behind the words, and `scenes.js`
  writes what each place says over it and under it.

### Two styles
- R21: Modern and Classic share the data, the actions and the texts of each screen. Modern has the scenes.
  Classic has tables, a filter and a strip with the ship and the sea only on Home.
- R22: The first time, after the recovery codes, the panel shows both and lets one choose; Modern is the
  one already chosen. A device that already used the panel opens in Modern and is told once, on Home,
  where to change it.
- R23: Settings changes the look: style, background (light included), colors of the drawing, paint and
  sail of the ship, name of the server, corners (very round unless one changes it: Marcos, 2026-12-26), size of the letters, contrast, movement,
  labels, and what is seen on Home. There are ready sets, and a short code to copy a look to another
  device. It is seen at once, and one button puts it all back. It is kept in that browser only and is
  not sent. Something kept or pasted that is damaged or unknown is ignored.
  The name of the server is not in the code. What needs a look cannot be taken out of Home. The code has a
  digit for each choice, in the order of `look.js`: a new choice goes at the end, so old codes still work. This counts from the first
  version that is published.

### Weight and safety
- R24: Everything comes from the server itself, and nothing from the prototype that is only for trying
  it (the list of situations, the invented data) reaches the panel.
- R25: The fonts are files of the panel, with their licenses in the repository: Host Grotesk for the words
  and the few letters of JetBrains Mono that the ship is made of. The security policy
  of the page gains `font-src 'self'` and nothing else: no style or script written inside the page. What
  the prototype does with inline styles is done in another way.
- R26: All the files of the panel together weigh less than 230 KB (200 KB until the functions of v0.9) as they travel, compressed (before, 520 KB
  without compressing). Only these fixed files are compressed, never an answer with data or with a session.
- R27: Text that comes from outside (names of files, people, devices, apps) is written as text, never as
  page code, as now. The prototype writes page code; the panel does not copy that part.

### For everybody
- R28: It works at 360 px wide, with large letters, and with the text at 200 %, with nothing cut or
  moving sideways. What is pressed is at least 44 px high on a phone.
- R29: It works with the keyboard alone. What has the focus is seen in every background and is never
  behind the bar at the bottom. Opening a screen takes the focus to its heading, and closing something
  returns it to where it was.
- R30: Text has a contrast of 4.5 to 1 in every style and background, and what is pressed 3 to 1. No
  state is told by color alone.
- R31: It holds with no apps, with thirteen, with no photos, with very long names, and while it is still
  looking.

## Steps
Each one is one or more small PRs. The old page stays the only one on `main` until Marcos has
seen the new one working, in both styles, so there are never two panels.
1. The pieces: addresses, texts, search, and the look kept in the browser, with their tests.
2. Classic, screen by screen, until everything of R3 is done with it.
3. Classic replaces the old page.
4. Modern: the ship and the sea, then one scene for each section, and the choice in the welcome.
5. Settings of the look.
6. The test with people and on real devices, and what they find.

## Out of scope
- New functions, and everything decision 0023 leaves out.
- The name and the character Nono, and any drawing that is not ours.
- Keeping the look in the server, so that it is the same in every device.
- Marking on the drawing what Odiseus does not manage.

## Acceptance criteria
- [ ] Every action of the panel of v0.5 is done in the lab with the new one, following a list made from
      the old code, in both styles.
- [ ] An app is stopped, a disk is removed and a backup fails: Home says each one, the menu marks it, and
      the button fixes what has a button. With the three at once, the three are seen.
- [ ] The network is cut, and the server is restarted, in the middle of a job.
- [ ] Every screen in both styles and languages at 360, 390, 820, 1024, 1280 and 1440 px, with normal and
      large letters: nothing cut, nothing sideways, at most one yellow button.
- [ ] The cases of R31, in both styles.
- [ ] «Get back a photo», «turn off an app» and «let somebody in» with the keyboard alone, at 390 and
      1440 px, and with a screen reader.
- [ ] Contrast is measured in every background and set of colors.
- [ ] Pictures a second are measured on a real phone and on a computer.
- [ ] A real iPhone, a real Android phone, Safari and Firefox.
- [ ] The ship is replaced by a square, changing one file, and everything else stays. With the drawing
      turned off by hand, the three tasks above can still be done.
- [ ] The page asks nothing of other servers, and the browser reports no breach of the policy. A file, a
      person and a device with page code in their names show it as text.
- [ ] Three to five people who have never seen it do these tasks alone, on their own phone or on a
      computer: say whether everything is fine; open the photos; fix an app that stopped; get back a
      deleted file; let a relative in to only one app. What at least two of them fail is changed and
      tested again.

## Open questions
None for now. What Marcos changes when he sees the prototype goes here before it is approved.
