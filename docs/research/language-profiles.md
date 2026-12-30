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
