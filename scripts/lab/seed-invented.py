#!/usr/bin/env python3
"""Puts invented films or series into a LAB copy of Radarr or Sonarr, for the language checks.

The apps only add titles that their catalogue knows, so this writes them straight into the
database. Stop the app first. Never run it on a server in use.

    seed-invented.py radarr path/to/radarr.db
    seed-invented.py sonarr path/to/sonarr.db
"""

import sqlite3
import sys

# The original language of each invented title: the ids of the apps.
LANGUAGES = {"En": 1, "Fr": 2, "Es": 3, "De": 4, "It": 5}


def insert(db, table, row):
    """Writes a row, filling what the table requires and the row does not say."""
    for _, name, kind, required, default, primary in db.execute(f"pragma table_info({table})"):
        if required and default is None and not primary and name not in row:
            text = "[]" if name in ("Images", "Recommendations", "Actors", "Seasons") else ""
            row[name] = 0 if kind.upper() in ("INTEGER", "NUMERIC") else text
    names = ",".join(f'"{n}"' for n in row)
    marks = ",".join("?" for _ in row)
    return db.execute(f"insert into {table} ({names}) values ({marks})", list(row.values())).lastrowid


def main():
    app, path = sys.argv[1], sys.argv[2]
    db = sqlite3.connect(path)
    for n, (suffix, language) in enumerate(LANGUAGES.items(), start=1):
        title = f"Invented Harbour {suffix}"
        clean = title.replace(" ", "").lower()
        if app == "radarr":
            meta = insert(db, "MovieMetadata", {
                "TmdbId": 990000000 + n, "Title": title, "CleanTitle": clean, "SortTitle": clean,
                "OriginalTitle": title, "CleanOriginalTitle": clean, "OriginalLanguage": language,
                "Year": 2020, "Runtime": 100, "Status": 3, "Images": "[]", "Recommendations": "[]",
                "Ratings": "{}", "Genres": "[]", "Keywords": "[]",
                "PhysicalRelease": "2020-06-01 00:00:00Z",
            })
            insert(db, "Movies", {
                "Path": f"/config/invented/{clean}", "Monitored": 1, "QualityProfileId": 1,
                "MovieMetadataId": meta, "MinimumAvailability": 1, "MovieFileId": 0,
                "Added": "2020-01-01 00:00:00Z", "Tags": "[]",
            })
        else:
            series = insert(db, "Series", {
                "TvdbId": 990000000 + n, "Title": title, "CleanTitle": clean, "SortTitle": clean,
                "TitleSlug": clean, "OriginalLanguage": language, "Year": 2020, "Runtime": 45,
                "Status": 1, "Path": f"/config/invented/{clean}", "Monitored": 1,
                "QualityProfileId": 1, "SeriesType": 0, "SeasonFolder": 1, "Images": "[]",
                "Seasons": '[{"seasonNumber": 1, "monitored": true}]', "Tags": "[]",
                "Ratings": "{}", "Genres": "[]", "Actors": "[]", "Added": "2020-01-01 00:00:00Z",
                "MonitorNewItems": 0,
            })
            insert(db, "Episodes", {
                "SeriesId": series, "SeasonNumber": 1, "EpisodeNumber": 1, "Title": "One",
                "Monitored": 1, "EpisodeFileId": 0, "AirDate": "2020-06-01",
                "AirDateUtc": "2020-06-01 00:00:00Z", "Images": "[]", "Ratings": "{}",
            })
    db.commit()


if __name__ == "__main__":
    main()
