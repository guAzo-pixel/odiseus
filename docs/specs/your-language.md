# Films and series in your language

- Status: draft, waiting for Marcos. The three questions it had were answered on 2026-12-30.
- Marcos asked for it on 2026-12-30: what the profile for Spanish from Spain does well on their own server, also
  for other common languages. The profiles come already made. Nothing to search in is ticked by default.

## Goal
Odiseus asks once in which language the home watches films and series. From then on, what is asked for arrives
in that language, with the right accent. If it does not exist, it arrives as it was filmed, with subtitles in that
language, and the panel says so in plain words. Nobody has to open Radarr or Sonarr.

## Requirements

### The question
- R1 Odiseus asks "In which language do you watch films and series?" when it installs Multimedia, and in the
  panel for a home that already has it. It proposes the language of the installer.
- R2 It offers only finished languages (see "Which languages"). Where there are two accents, it names both:
  "Spanish from Spain", "Spanish from Latin America".
- R3 There is always one more choice, "As it was filmed, with subtitles", for homes that prefer it. One title can
  also use it while the rest of the home does not.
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

- R5 Under 1500 points nothing counts as being in the chosen language, neither films nor series. It can only arrive
  as R17 says. Today's profile for series accepts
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
- R12 If a download said it was in the chosen language and it is not, or only the other accent is, it is refused
  and another one is searched for. One brought as it was filmed (R17) must have the original language, not a third one.
- R13 If the file does not say the accent, it stays, and the panel says "accent not confirmed". It is never
  presented as confirmed.
- R14 A file that was already in the library is not replaced by one whose audio has not been checked.
- R15 After five refusals of the same title Odiseus stops trying that language, goes on to R17 and says so. It does not download for ever.
- R16 The check only reads. It never runs, converts or changes a file.

### When it is not in your language
- R17 It is searched for at once, after 1 hour and after 3. If nothing is in the chosen language, the title is brought as it was filmed, with
  subtitles in the chosen language. The same for films, series and Japanese animation.
- R18 It goes on being searched for in the chosen language: 8, 24, 48 and 72 hours after it was asked for, and then
  once each night. If it appears, it takes the place of the other once its audio has been checked (R14).
- R19 A person can say of a title "leave it as it was filmed", and it is not searched for any more.
- R20 For a series this is decided for each episode, and the panel sums it up: "8 of 10 in Spanish from Spain".

### Subtitles
They stop being an extra: without them, R17 is of no use to many people.
- R21 Those that come inside the file are used first. If there are none, Bazarr looks for them, in the chosen
  language and accent where Bazarr tells them apart: it does for Spanish from Latin America and for both Portugueses.
- R22 They come from [OpenSubtitles.com](https://opensubtitles.tawk.help/article/about-the-api), which asks for an account.
  The free one gives some 20 a day. The panel explains it when the language is chosen, takes the person
  to make their own, and tests it. It can be left for later, and the panel says what is lost meanwhile.
- R23 The password of that account is kept like the other secrets of Odiseus and never appears in the panel or in a log.
- R24 If the day's subtitles run out, Odiseus goes on the next day and says so.
- R25 If there are no subtitles either, the title stays, marked "without subtitles yet", and they are searched for
  every day. If they only exist in the other accent, those are used and it is said.

### Saying it clearly
The panel is for people who know nothing of this. It never says "profile", "release", "format" or "points".
- R26 Each title says how it is, with words and not only with a colour:

| What happened | What the panel says |
| --- | --- |
| It is in the chosen language | "In Spanish from Spain" |
| The file does not say the accent | "In Spanish. We could not confirm that it is from Spain" |
| Brought as it was filmed | "In English, with subtitles in Spanish. We have not found it in Spanish from Spain. We go on looking" |
| Without subtitles either | "In English, without subtitles yet. We look for them every day" |
| Nothing at all | "Not found yet. Next search tonight" |

- R27 Each one opens to "Why?", which tells in two or three sentences what was searched for, what was found and what
  comes next, and has the buttons: search now, and leave it as it is.
- R28 When something arrives in another language, whoever looks at the panel finds it without searching for it: it is
  in a list of its own, "Not in your language".

### Whose it is
- R29 Odiseus only touches the profiles and formats it creates, with "Odiseus" in their name. If somebody changes
  them, it asks before writing again ([0012](../decisions/0012-ownership-contract.md)). Those of the user stay.
- R30 In a home that already has Multimedia nothing changes until the person answers R1.
- R31 No site to search in is added or ticked. If there is none, the panel says that nothing can be found yet and explains why.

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
- Subtitles made or translated by a machine, and the paid account of OpenSubtitles.

## Acceptance criteria
In the automatic tests:
- [ ] R5 to R8 For each language, a table of invented titles with what must happen to each: chosen accent, other accent,
  both, none, a list of many languages, and a film shot in that language.

On the lab server:
- [ ] R1, R3 Install and choose a language: both profiles are in Radarr and Sonarr, and Seerr uses the chosen one.
- [ ] R5 to R9 The same table, answered by the real Radarr and Sonarr of the package.
- [ ] R11 to R16 Small files made for this, with the right accent, the other, none, and without saying: each ends as it should.
- [ ] R17 to R20 A title that only exists as it was filmed arrives so after three hours, with its mark. Then one in the
  chosen language appears and takes its place. A series with episodes of both kinds.
- [ ] R21 to R25 With subtitles inside, from outside, only in the other accent, none, without an account, with a wrong
  password and with the day's limit used up.
- [ ] R29, R30 A profile changed by hand, one of the user, and a home from before.
- [ ] An independent audit, because it uses the keys of the apps, keeps a password and refuses downloads.

With Marcos:
- [ ] R26, R27 The words of the question and of the panel, read by somebody who does not know what any of this is.

## What is known and what is not
- Read on 2026-12-30: the real profile and its history, the code with which Radarr recognises languages, and the
  recipes of TRaSH Guides. Nothing of this spec has been tried yet.
- The profile in daily use was not made for the version of Radarr in the package, so every rule is tested again on it.
- That home gets its subtitles from OpenSubtitles.com alone, and no film is missing them. It is one home, and one language.
- The limit of 20 a day comes from the help of OpenSubtitles, read on 2026-12-30. It has changed before.
- To try first: Radarr only searches by the translated title if the profile has that language, but such a profile
  refuses what is only in the original one. R17 needs to go from one profile to another and back.
- To choose when coding: how to look at the audio before Radarr or Sonarr take the file, and with which program.

## Decided by Marcos on 2026-12-30
- If it is not in the chosen language, it is brought as it was filmed with subtitles in that language, and it is marked.
- Japanese animation follows the same rule.
- The panel is transparent, because it is made for people without knowledge.
- When: left to Claude. It is the first step of v0.9, after the look of the player.

The three hours of R17 and the two groups of languages are Claude's proposal.

## Open questions
None.
