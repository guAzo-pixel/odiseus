# State in the panel

- Status: draft. It follows decision 0017, which Marcos approved; he has not read this text yet.
- Issue: #28

## Goal
On opening the panel one sees at once that everything is fine, or what is wrong in plain words,
with a button that repairs it. Nobody needs the terminal to know why an app does not open.

## Requirements
- R1 The first thing in the panel is one sentence: everything is fine, or how many things need a
  look, and when Odiseus last looked. It looks again when the panel is opened and the last look is
  more than five minutes old, after each repair, and with a button.
- R2 It is the same look as `odiseus doctor`, which only reads. Facts and guesses stay apart, and
  what depends on something broken is not one more problem.
- R3 Each app shows whether it works, needs a look, or was left to the user.
- R4 Each problem says what happens in plain words, in the language of the page, and offers only
  what would really help:
  - **Repair**: starts what is stopped and completes what is missing. It never replaces something
    that a person changed.
  - **Restart**, for an app that is up but does not answer.
  - **Changed outside Odiseus**: keep the change, which leaves it to the user from then on, or put
    back what Odiseus had, where Odiseus knows how to.
  - Otherwise, what to do, in words. The full text of the look is always there under "Details".
- R5 While something runs, the page says what, shows how it goes, and offers nothing else. It can
  be closed: the work goes on, and the page finds it when it is opened again.
- R6 When it ends, the page says whether it worked. If not, why.
- R7 The panel can only ask for this list: look, repair, restart an app, keep or give back a
  setting, and put back a setting. Everything goes through the same jobs and the same lock as in
  step 2, and is written in the log with the device that asked.

## What the user must know
- The panel is reached through Caddy. If Caddy itself is down, the page does not open, and
  `sudo odiseus doctor` on the server says why.
- Putting back a setting also repairs the rest, as any repair does.

## Out of scope
- Installing, stopping and updating: step 6. Notices outside the panel, and history.

## Acceptance criteria
- [x] R2-R4 Tests: each kind of problem gives its words and its button, and no order outside the
  list is accepted, nor any without a session.
- [x] Lab, in the browser at phone size: healthy server; an app stopped, Caddy's file edited, an
  app that does not answer, a full disk. The button repairs what it says.
- [x] R5, R6 Lab: the page is closed and opened in the middle of a repair; a repair that fails.

## Open questions
- None.
