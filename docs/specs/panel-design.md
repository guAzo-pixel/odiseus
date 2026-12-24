# The new design of the panel

- Status: draft
- Decision: [0023](../decisions/0023-scope-v06.md)
- Prototype: 52 screens with invented data, private to Marcos, linked in the project thread

## Goal
Whoever opens the panel knows in five seconds whether everything is fine and, if it is not, what to press.
Everything the panel does today stays, each thing in one place that has a name. It can be seen in two
styles, on a phone and on a computer.

## Requirements

### Places
- R1: The panel has five sections, always in the same order: **Home, Apps, Backups, Away from home,
  Settings**. On a wide window they are across the top (Modern) or in a column at the left (Classic).
  Below 900 px they are a bar at the bottom of the screen, within reach of the thumb.
- R2: Every screen has its own address (`#backups/recover`), so back, forward, reload and a saved link
  work. An unknown address opens Home. No address holds a name, a code or a key.
- R3: Everything the panel does today has its place:

| Section | What is there |
| --- | --- |
| Before entering | First device, recovery codes, choosing the style, entering, entering with a code, a link that was used, a panel with no link yet |
| New server | The packages, the plan before installing, what does not fit, installing, bringing back a backup, no backup found |
| Home | How everything is, the one thing to do first, the rest of what needs a look, opening the main apps, last backup, whether it opens from away, versions to update |
| Apps | Apps by package, open, turn on and off, states, more packages, connecting the phone and the computer, the password of the apps |
| Backups | Prepare, key, where and how often, the last one of each kind, make one now, stop, what failed, getting back a file, a folder or a photo |
| Away from home | What it is, entering Tailscale, approving, people and their devices, what each one opens, block, visits, adding, turning off |
| Settings | Devices that enter the panel, codes, notices, the look, version, leave, close all the sessions |

- R4: The menu marks the sections with something that needs a look, with a number and not only a color.
- R5: Search opens from every section and with Ctrl+K. It finds what the panel can do, by its name or by
  the usual words for it, ignoring accents, and takes there. It only opens a screen: it never does the
  action. When it finds nothing it says so. What is typed is not sent or kept.

### Every screen
- R6: One heading that answers first, one or two sentences, and at most one filled button: what is
  recommended. When there is nothing to recommend there is no filled button.
- R7: Home never says that everything works while something needs a look, was not checked, or was checked
  too long ago. With several things, the heading is the most serious one and all the others are below it.
- R8: The words are first person and plain, as in the voice guide: what happened, what it means, what can
  be done. The technical part is inside «Details». English and Spanish are both complete.
- R9: Work in progress shows the step and says that the page can be closed. On coming back, or from
  another device, it is still there.
- R10: Everything that asked for a yes before still asks. This change touches no route of the server that
  acts, no permission and no check: only what is seen. The exceptions are the files of R16 and R17.

### Two styles
- R11: Modern and Classic draw the same screens from the same code and the same words. Modern has the sea
  and a large heading; Classic has a column, cards and a small drawing only on Home.
- R12: The first time, after the recovery codes, the panel shows both and lets one choose; Modern is the
  one already chosen. A device that already used the panel opens in Modern and is told once, on Home,
  where to change it.
- R13: The look can be changed in Settings: style, background (light included), colors of the drawing,
  paint and sail of the ship, shape of the buttons, size of the letters, contrast and movement. It is
  seen at once, and one button puts it all back. It is kept in that browser only and is not sent.
  Something kept that is damaged or unknown is ignored.

### The drawing
- R14: The ship is one file, `ship.js`, with one entry: paint it at a place, a size and a moment, with a
  mood (`fine`, `wrong`, `working`, `unknown`), a paint and a sail. Nothing else knows how it is made.
  Replacing the ship is replacing that file, and a test paints every mood, paint and sail with it.
- R15: The drawing never says something that the words do not. It is hidden from screen readers, and the
  panel does everything without it: if it fails, the screen stays.
- R16: The drawing is made in the browser with our own code, without libraries. It runs at 15 pictures a
  second at most, and stops when it is not seen, when the tab is hidden, and when the person or the
  device asks for less movement.

### Weight and safety
- R17: Everything comes from the server itself. The font is a file of the panel, with its license in the
  repository. The security policy of the page gains `font-src 'self'` and nothing else: no style or
  script written inside the page.
- R18: All the files of the panel together weigh less than 250 KB without compressing.
- R19: Text that comes from outside (names of files, people, devices, apps) is written as text, never as
  page code, as now.

### For everybody
- R20: It works at 360 px wide, with large letters, and with the browser at 200 %, with nothing cut or
  moving sideways. What is pressed is at least 44 px high on a phone.
- R21: It works with the keyboard alone: what has the focus is seen in every background, opening a screen
  takes the focus to its heading, and closing something returns it to where it was.
- R22: Text has a contrast of 4.5 to 1 in every style and background, and what is pressed 3 to 1. No
  state is told by color alone.

## Steps
1. The menu, the addresses and Classic. The old page disappears here, so there are never two panels.
2. Modern: the scenes, the ship and the search.
3. The look in Settings, and the choice in the welcome.
4. The test with people, and what it finds.

## Out of scope
- New functions, and everything decision 0023 leaves out.
- Keeping the look in the server, so that it is the same in every device.
- The final drawing of the ship, which is being made apart. It enters by R14 when it is ready.

## Acceptance criteria
- [ ] Every action of the panel of v0.5 is done in the lab with the new one, following a list made from
      the old code, in both styles.
- [ ] An app is stopped, a disk is removed and a backup fails: Home says each one, the menu marks it, and
      the button fixes what has a button. With the three at once, the three are seen.
- [ ] The network is cut, and the server is restarted, in the middle of a job.
- [ ] Every screen in both styles and languages at 360, 390, 820 and 1280 px, with normal and large
      letters: nothing cut, nothing sideways, at most one filled button.
- [ ] The whole of «get back a photo» and «turn off an app» with the keyboard alone, and with a screen
      reader.
- [ ] Contrast is measured in every background and set of colors.
- [ ] The ship is replaced by a square, changing one file, and everything else stays.
- [ ] The page asks nothing of other servers, and the browser reports no breach of the policy.
- [ ] Three to five people who have never seen it do these tasks alone, on their own phone or on a
      computer: say whether everything is fine; open the photos; fix an app that stopped; get back a
      deleted file; let a relative in to only one app. What at least two of them fail is changed and
      tested again.

## Open questions
None for now. What Marcos changes when he sees the prototype goes here before it is approved.
