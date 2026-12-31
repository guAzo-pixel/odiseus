# Language profiles: what Radarr and Sonarr do with the recipes

Tried on 2026-12-30 with the pinned images of the Multimedia package (Radarr 7.0.3.10918, Sonarr
4.0.20.3014), with invented films and an indexer made for the test. The words and points are in
`src/languages.rs`, and the table of titles in `tests/languages.rs`.

## Found
- The points that the apps give are the ones the table of the test computes, in all its rows.
- Radarr reads no Spanish in a title that only says `[Cast]`. A film profile asks for Spanish, so as to
  search by the translated title (R9), and refuses it: "Spanish is wanted, but found English". The profile in
  daily use does the same. Series take it, because Sonarr's profile asks for no language.
- Radarr reads `MULTi.VFF` as French only, and `VOSTFR` as the original language.
- "Spanish (Latino)" is language 37 in Radarr and 34 in Sonarr. No format uses it.
- Sonarr's own limits per quality already refuse, for example, a 1080p episode of 45 minutes over 6.8 GB.
  R10 is not done: no size format is added for series.

## Run the check again
It needs both apps with the invented titles and their keys. On a lab, never on a server in use:

```sh
# With each app stopped, put the invented titles in its database.
scripts/lab/seed-invented.py radarr <config of radarr>/radarr.db
scripts/lab/seed-invented.py sonarr <config of sonarr>/sonarr.db

# With both running and answering on 127.0.0.1:7878 and :8989.
# ODISEUS_LAB_HOST is the address of this machine as the containers see it.
ODISEUS_LAB_HOST=172.17.0.1 ODISEUS_LAB_RADARR_KEY=... ODISEUS_LAB_SONARR_KEY=... \
    cargo test --test languages -- --ignored
```

The check leaves its formats, profiles and indexer in those apps.

## Listening to the downloads
Tried on 2026-12-30 with the same images of Radarr and Sonarr, qBittorrent 5.2.4 and small invented
videos, seeded by a second qBittorrent.

- A download whose audio is in another language was refused and blocklisted by both apps while it was
  still downloading, once the ends of the file had arrived.
- A film already imported before the first look was deleted from the library and its download marked
  as failed. A right one stayed.
- The `ffprobe` of each app's image reads the partial files.
- Not by Radarr's "import using script": on an upgrade it deletes the old file before running the
  script, so a refusal there would leave nothing (R14).
- A download that finishes between two looks is caught only once imported. If it replaced a file, the
  old one is already gone. Holding the speed until the audio is read makes this unlikely.

`tests/listening.rs` looks every few seconds at a lab app (`ODISEUS_LAB_APP`, `_IP`, `_KEY`,
`_QBIT`, `_QBIT_PASSWORD`, `_SECONDS`).

## Bringing it as it was filmed
Tried on 2026-12-30 with the same images, a second qBittorrent as the seeder and invented videos.

- Changing the title to the "as it was filmed" profile, running its search and putting the language
  profile back is enough: the download stays, imports under the language profile with the points of
  what it is (600), and a release in the language found later replaces it. Seen with a film, and with
  a series that arrived as a season pack and then had one episode replaced.
- The points of the queue and of the history are those of the profile the title has at that moment.
  So a download under 1500 is one that never said it was in the language, and its audio is held to
  the original one.
- In the "as it was filmed" profile a file in another language counts as very bad. A search with that
  profile could replace it, so only what is missing is searched for, and a whole season only when
  none of its episodes has a file.

`tests/waiting.rs` takes one look at a lab app at the hour in `ODISEUS_LAB_HOURS`, keeping what it
remembers in `ODISEUS_LAB_STATE`.

## Choosing the language
Tried on 2026-12-30 with the pinned images of Radarr, Sonarr, Jellyfin, Seerr (3.5.0, from Docker
Hub), Bazarr and qBittorrent, wired as the installer leaves them.

- `odiseus language set es-ES`, the same again, `original --subtitles es-ES` and `de` all ended well,
  and none of them found its own formats or profiles changed by another.
- Seerr takes the whole server back without its `id`, and keeps the profile also for anime.
- `odiseus language check` then ran to the end with no titles.

## What the panel is told, and the account
Tried on 2026-12-31 with the same apps and invented films.

- `language check` listed the films with nothing yet, and marked the one in the library that Bazarr
  still looks German subtitles for. `language leave` and `search` changed one and left the rest.
- `language account` kept the account and deleted the file it came in. Bazarr only searches for a
  film over 20 KB. Without reaching OpenSubtitles.com it answers `ProviderError`, and the account
  stays "not checked". A right and a wrong password are still untried.

## Subtitles
Tried on 2026-12-30 with the pinned images of Bazarr (1.6.2) and Radarr.

- A language profile with "exclude audio" on its only language asks for subtitles only where the audio
  is another one. A file in English then lacks Spanish; one with Spanish subtitles inside does not.
- Writing the profiles of Bazarr replaces all of them, so those of the user are sent back with ours.
- Bazarr searches again by itself every few hours, so the day's limit of R24 needs nothing else.
- Not tried: OpenSubtitles.com itself. The lab cannot reach it and Odiseus has no account, so a
  wrong password, the daily limit and the other accent (R22, R24, R25) are left to a real server.
  Bazarr has no way to test an account before there is something to search.

`tests/subtitles.rs` tells a lab Bazarr what a lab Radarr wants.

## Notice of the recipes used
The French words start from the recipes of [TRaSH Guides](https://github.com/TRaSH-Guides/Guides), as they
were on 2026-12-30 (commit `51ee0123`).

> MIT License
>
> Copyright (c) 2021 TRaSH
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
> associated documentation files (the "Software"), to deal in the Software without restriction, including
> without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
> following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial
> portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
> LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN
> NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
> WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
> SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
