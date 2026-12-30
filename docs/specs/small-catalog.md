# A small catalog: music, audiobooks and recipes

- Status: draft, waiting for Marcos. Scope approved on 2026-12-30
- Decision: [0027](../decisions/0027-scope-v09.md)

## Goal
Besides films, photos and files, one adds single functions to the server with one button, and knows before if they fit.

| Function | What it is for | Underneath |
| --- | --- | --- |
| Music | One's own music, on the phone and the computer | [Navidrome](https://github.com/navidrome/navidrome) |
| Audiobooks | Audiobooks and podcasts, going on where one was | [Audiobookshelf](https://github.com/advplyr/audiobookshelf) |
| Recipes | Keep recipes from any web page, and plan meals | [Mealie](https://github.com/mealie-recipes/mealie) |

## Requirements

### Choosing
- R1 The panel has a page with everything that can be added, the three of before and these three, by what they do. Each one
  says what it is for, the memory it needs and if it fits ([what-fits](what-fits.md)). Nothing comes ticked.
- R2 The name of the app is only in the details ([plain-names](plain-names.md)). When one has to install something on
  the phone, the name in the shop is said, after what it is for.
- R3 Each function is an official package with one app, in the same format as the others. So installing, turning off,
  repairing, updating, backups and removing work as they do today, without a second way.
- R4 The images are pinned and tested, run without privileges and publish no port. If one of the three cannot, it does
  not enter, and Marcos is told.

### Ready to use
- R5 The first account is made by Odiseus, with the login every app has, before the page can be opened. Nobody finds a
  page to create the administrator.
- R6 Registering by oneself is off. The others of the home are added by whoever manages the server.
- R7 In v0.9 each function opens its own page, in its own look, from the panel.
- R8 From outside, it is closed for the people invited until it is chosen for them ([who-enters](who-enters.md)).

### Putting music and audiobooks in
- R9 Music and Audiobooks have "Add" in the panel: choosing or dropping files and folders, with the screen of uploading
  that there is. They go to the folders `media/music` and `media/audiobooks`.
- R10 Only sound, pictures of covers and lists are taken, by what the file is and not only by its name. The rules of
  uploading of [files-inside](files-inside.md) hold: nothing is replaced without a word, and it stops before the disk is full.
- R11 The function only reads its folder. If one of them needs to write in it, only that one can, and only there.
- R12 With nothing in it, the panel says how to add the first one.

### Backups
- R13 The recipes and the settings go in the backup of every night, as with the other apps.
- R14 The music and the audiobooks go in the second copy, as the photos ([photo-backups](photo-backups.md)). Before
  adding the function, the panel says if the disk of the copies has room. One can leave them out, and then it is said.

## Out of scope
- Showing them inside the panel, buying or finding music and books, bringing playlists from other services, and electronic books.

## Acceptance criteria
- [ ] R3, R4, R5 Tests: the three packages pass the check, and no secret is in the Compose file.
- [ ] R1 Memory of each one, measured in the lab with 1,000 songs, 50 books and 200 recipes.
- [ ] R5, R6 Lab: from a server with nothing, each one entered with the login of Odiseus; registering is refused.
- [ ] R8 Lab: a device of another person, before and after choosing it.
- [ ] R9 to R11 Lab: a folder with an album, a book in several parts, a program with the name of a song, and a disk almost full.
- [ ] R13, R14 Lab: the server is wiped, and the three come back.
- [ ] Turning off, updating and removing each one, with the others there.
- [ ] An independent audit, because of the installation and the uploads.

With Marcos:
- [ ] Music on their phone, at home and away from it.

## Open questions
1. Do the music and the audiobooks go in the second copy (R14)? Recommended: yes, because they may be one's own discs
   and not be found again.
