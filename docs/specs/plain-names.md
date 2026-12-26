# Plain names in the whole panel

- Status: implemented. Marcos asked to close v0.7 on 2026-12-26; the list of names was agreed between the
  server and the design threads
- Decision: [0024](../decisions/0024-scope-v07.md)

## Goal
Nobody has to know the name of an app to understand the panel.

## Requirements
- R1: Everything is called by what it does: Photos, Files, Player, Requests, Films, Series, Downloads,
  Subtitles, Finder. This holds for the lists, the questions, what is being done, what went wrong, the
  notices on the phone, the history of who came in and the names that a screen reader hears.
- R2: The real name of the app is in "For experts", in the details of each service, for whoever looks for
  help about it. The Classic style shows it too: it was drawn for whoever already knows the apps.
- R3: The search still finds a function by the name of its app.
- R4: Exception: when one has to install something from a shop, its name there is said, because it has to be
  looked for by that name. The sentence says first what it is for: "the app of your photos (in the shop it is
  called Immich)".
- R5: The helpers that one never opens, as the databases, are told by what they serve: "The database of Photos".
- R6: The CLI and the logs keep the names of the apps: they are for whoever does know them.

## How it is checked
- A test reads the words of both languages and fails if the name of an app is outside the exceptions, which
  are written in it.
- The screens of `panel-design.md` in both styles, at the width of a computer and of a phone.

## Acceptance criteria
- [x] The test above.
- [x] An independent audit.
- [x] Turning off and updating say the plain name in Modern.
