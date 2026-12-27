# One line for the whole panel

- Status: approved by Marcos on 2026-12-27, for every design from now on. Its limit: the panel must not change
  much, only be more consistent
- Decision: [0024](../decisions/0024-scope-v07.md)

## Goal
The same situation looks and works the same in every screen of the Modern style. Menus, buttons, screens and
what each one can do stay as they are.

## The rule
Everything happens at the line of the water. What is out of the water is here and is yours. What is under it is
not here yet, or not any more.

## Requirements
- R1: The water has two heights in a computer's window, and no others: 64 % of the window when a screen is about
  one thing (Home, Services, Add), and 82 % when it shows many (Photos and files, Photos, Files, Devices). It
  does not move when one goes between two screens of the same kind.
- R2: Backups keeps its own height: its days are under the water, one below another, which is the same rule.
- R3: Photos has the sea too. The photos come out of the water as one goes down the page.
- R4: What one looks at stays out of the water, and the others sink a little. With none chosen, all are out.
  In Services this is for the islands; in Files and Devices the chosen name keeps being the bright one.
- R5: What is on its way (installing, uploading, copying, updating) comes out of the water as it advances, with
  its number in words. The yellow bar stays only where there is nothing to draw.
- R6: What is deleted sinks, and what is recovered comes out. If it cannot be recovered, it is said before.
- R7: What fails loses a piece, and its gap stays marked until it is repaired. It is the thing that failed, not
  always the ship. The words say what happens, as now: the drawing never says it alone.
- R8: One sentence at the top left, in the same place in every screen, and at most one yellow button: the next
  step.
- R9: Home shows what one opens in two columns, so that the ship and its water fit above. The suggestions keep
  their reason, but it is read when one opens them.
- R10: With motion turned off, each thing is already where it ends. Nothing depends on a drawing for who uses a
  screen reader or the keyboard.
- R11: Photos, names and texts of the user are never covered by the water without a way to reach them: one can
  always go down the page until the last one is out.

## What does not change
The menu, the search bar, the big names in Files and Devices, the ordered list of files, the grid of photos, the
icons of their menus, the islands and their colours, Add, Backups, Settings, the Classic style and the layout on
a phone.

## Out of scope
- The welcome of the USB install, which follows the same rule in its own spec.
- New functions.

## How it is built
Three small pull requests, each one with screenshots of before and after:
1. The two heights of the water, and the sea in Photos (R1 to R3, R8, R9, R11).
2. Choosing and what is on its way (R4, R5).
3. Deleting and failing (R6, R7).

The first one was tried on a copy of the panel: some 40 lines. The panel is close to its size limit (200 KB compressed), so
each step says how much it adds.

## Acceptance criteria
- [ ] In a window of 1366x768 and another of 1920x1080, the line is at the same height in Home, Services and Add,
  and at the same one in Photos and files, Photos, Files and Devices.
- [ ] The last photo and the last file can be seen whole, above the water.
- [ ] Uploading a photo, deleting it and recovering it follow R5 and R6, also with motion turned off.
- [ ] With a service stopped by hand in the lab, its island loses a piece and gets it back when repaired.
- [ ] No text is under the search bar or over the water. With the large letter, what does not fit is reached by going
  down the page.
- [ ] The phone and the Classic style look as before.

## Open questions
- None.
