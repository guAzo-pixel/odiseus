# Films and series in your language

- Status: draft, waiting for Marcos
- Marcos asked for it on 2026-12-30: what the profile for Spanish from Spain does well on their own server, also
  for other common languages. The profiles come already made. Nothing to search in is ticked by default.

## Goal
Odiseus asks once in which language the home watches films and series. From then on, what is asked for arrives
in that language, with the right accent, or waits until it exists. Nobody has to open Radarr or Sonarr.

## Requirements

### The question
- R1 Odiseus asks "In which language do you watch films and series?" when it installs Multimedia, and in the
  panel for a home that already has it. It proposes the language of the installer.
- R2 It offers only finished languages (see "Which languages"). Where there are two accents, it names both:
  "Spanish from Spain", "Spanish from Latin America".
- R3 There is always one more choice, "As it was filmed, with subtitles". It exists as a second profile, so one
  title can use it while the rest of the home does not.
- R4 It can be changed later. The change is for what is asked for from then on. What is already in the library is not
  searched again unless the person asks.

### The profile
Odiseus creates it in Radarr and in Sonarr, and Seerr uses it for every request. All languages share one recipe,
and each brings its own words. These points are those of the profile that works today:

| What the title of a release says | Points |
| --- | --- |
| The chosen language and accent, clearly | +10000 |
| The way the sites of that country write it (for Spain, `SPANISH` in capitals and nothing Latin American) | +8500 |
| The language, without saying which accent | +1500 |
| Better picture: 4K, 1080p, HEVC | +1000, +600, +300 |
| AV1, which many televisions cannot play | -6000 |
| Artificially enlarged, or an absurd size | -20000 |

- R5 Under 1500 points nothing is downloaded, neither films nor series. Today's profile for series accepts
  anything, so it is not copied as it is.
- R6 The other accent alone is always refused, however good the picture. Today it only loses 500 points, and a good
  picture can make up for them. A release with both accents is accepted.
- R7 A list of many languages together does not count as the chosen accent, because it is often the other one.
- R8 A film shot in the chosen language does not need to say so in its title.
- R9 Radarr also searches by the title in the chosen language. It comes from the language of the profile. In one
  test on that server, this went from 5 to 294 candidates. Sonarr has no such setting: the spec does not promise
  the same for series.
- R10 The limits of size for series are per episode, and are measured before being set. Those of the films
  (3 to 15 GB in 1080p, 8 to 35 GB in 4K) do not serve.

### Listening, not only reading
Titles lie. The profile decides what to download, and the real audio decides what stays.
- R11 Odiseus looks at the audio tracks of each download, films and series, before it enters the library whenever
  the file allows it, and always afterwards.
- R12 If the chosen language is not there, or only the other accent is, that download is refused and another
  one is searched for.
- R13 If the file does not say the accent, it stays, and the panel says "accent not confirmed". It is never
  presented as confirmed.
- R14 A file that was already in the library is not replaced by one whose audio has not been checked.
- R15 After five refusals of the same title Odiseus stops and says so. It does not download for ever.
- R16 The check only reads. It never runs, converts or changes a file.

### Insisting
- R17 What is not found is searched again after 1, 3, 8, 24, 48 and 72 hours, and then once each night. Not
  while it is downloading.
- R18 The panel says in plain words what it is waiting for: "Not found yet in Spanish from Spain", with a button
  to accept it as it was filmed.

### Whose it is
- R19 Odiseus only touches the profiles and formats it creates, with "Odiseus" in their name. If somebody changes
  them, it asks before writing again ([0012](../decisions/0012-ownership-contract.md)). Those of the user stay.
- R20 In a home that already has Multimedia nothing changes until the person answers R1.
- R21 No site to search in is added or ticked. If there is none, the panel says that nothing can be found yet and explains why.

## Which languages

| Language | Two accents? | What there is to start from | When |
| --- | --- | --- | --- |
| Spanish from Spain | Yes, with Latin America | A profile in daily use | First |
| French from France | Yes, with Quebec: `VFF` and `VFQ` | Recipe of [TRaSH Guides](https://trash-guides.info/Radarr/radarr-setup-quality-profiles-french-en) | First |
| German | Not in how releases are named | Recipe of [TRaSH Guides](https://trash-guides.info/Radarr/radarr-setup-quality-profiles-german-en/) | First |
| Italian | No | No recipe found. Radarr recognises `ITA` | First |
| English, and "as it was filmed" | Not treated | Needs no words of its own | First |
| Spanish from Latin America | Yes, with Spain | The same words as Spain, the other way round | Second |
| Portuguese from Brazil | Yes, with Portugal | No recipe found. Radarr tells them apart only if the title says `dublado`, `pt-BR` or `brazilian` | Second |
| Portuguese from Portugal | Yes, with Brazil | The hardest: a plain "Portuguese" may be either | Second |
| French from Quebec | Yes, with France | `VFQ`, from the same recipe | Second |

The second group waits because a mistake there is the one that annoys most: the wrong accent. Each language
enters when it passes its tests, without holding back the others.

TRaSH Guides has an MIT licence: its recipes can be used, with its notice. They are copied and pinned, not
downloaded while running.

## What can be checked, and what cannot
- **Spanish from Spain**: against the results of a server in daily use, only looking.
- **French, German, Italian and Portuguese**: that server cannot say if they work well. It searches in Spanish, and
  those languages only appear there as extra tracks. The rules are tested with titles, and the check of
  the audio with small files made for it. The panel marks a language as "new" until somebody who speaks it has used it.

## Out of scope
- Sites to search in, and eMule: each has its own spec.
- A different language for each person, or two obligatory languages at once.
- Joining the audio of one file with the picture of another.
- Subtitles, beyond what Bazarr already does.

## Acceptance criteria
In the automatic tests:
- [ ] R5 to R8 For each language, a table of invented titles with what must happen to each: chosen accent, other accent,
  both, none, a list of many languages, and a film shot in that language.

On the lab server:
- [ ] R1, R3 Install and choose a language: both profiles are in Radarr and Sonarr, and Seerr uses the chosen one.
- [ ] R5 to R9 The same table, answered by the real Radarr and Sonarr of the package.
- [ ] R11 to R16 Small files made for this, with the right accent, the other, none, and without saying: each ends as it should.
- [ ] R17, R18 With nothing to find, the searches happen at their hours and the panel says it.
- [ ] R19, R20 A profile changed by hand, one of the user, and a home from before.
- [ ] An independent audit, because it uses the keys of the apps and refuses downloads.

With Marcos:
- [ ] The words of the question and of the panel.

## What is known and what is not
- Read on 2026-12-30: the real profile and its history, the code with which Radarr recognises languages, and the
  recipes of TRaSH Guides. Nothing of this spec has been tried yet.
- The profile in daily use was not made for the version of Radarr in the package, so every rule is tested again on it.
- To choose when coding: how to look at the audio before Radarr or Sonarr take the file, and with which program.

## Open questions
1. If a title does not exist in the chosen language, wait or bring it as it was filmed? Recommended: wait and
   say so, with the button of R18.
2. Japanese animation: also in the chosen language? Recommended: as it was filmed, because much of it is never
   dubbed. for series, Seerr can give it its own profile.
3. When? It is not in v0.8. Recommended: right after the look of the player, and before v0.9.
