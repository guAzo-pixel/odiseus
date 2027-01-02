# The look of the player, from the player

- Status: approved by Marcos on 2026-12-26; being built (he said to start on 2026-12-30)
- Marcos asked for it on 2026-12-26, and chose one look for the whole home.

## Goal
Jellyfin has a button, "Customize" ("Personalizar"). It opens a page of Odiseus with the look: colour, sea,
ship, sail, letters. One chooses, sees it, saves, and the player changes for everybody. Nothing is copied or pasted.

## Requirements

### The button
- R1 It is in the top bar on a computer and in the side menu on a phone. It uses `menuLinks`, a setting that
  the web client of Jellyfin has for this. No code is added to Jellyfin.
- R2 It opens the page in another tab, at the address of the panel. If the name of the server changes, so does the button.
- R3 The rest of that file of settings stays as the image brings it, also after an update.
- R4 The same page opens from the panel, in the look of Odiseus.

### Who can
- R5 Everybody at home sees the button, but only a device that can enter the panel changes the look. Whoever
  else opens it is asked to enter, as in [panel-entry](panel-entry.md), and is told that whoever manages the server can do it.

### The page
- R6 It has the choices of the theme already drawn, with a sample that changes at once. Nothing is saved until "Save".
- R7 On saving, Odiseus writes the theme in Jellyfin's own setting for it ("Custom CSS code"), through its API.
  It reads it back, and says "saved" only if it is the same.
- R8 "As it came" takes the theme out and leaves Jellyfin as it was.
- R9 It says where the look is not seen: Android TV, Google TV, Fire TV, Apple TV and Roku.

### What was already there
- R10 That setting is the user's until Odiseus writes in it for the first time ([0012](../decisions/0012-ownership-contract.md)).
  If it already has something, Odiseus shows it and asks before changing it. The text from before is kept, and R8 gives it back.
- R11 If somebody changes it in Jellyfin afterwards, Odiseus asks before writing again.
- R12 If Jellyfin does not accept the password that Odiseus keeps, it says so and changes nothing.

### Safety
- R13 The server builds the theme from a closed list of choices. The page never sends text that ends in Jellyfin.
- R14 Neither the password nor the token of Jellyfin reaches the browser or a log.

## Out of scope
A look for each person, a button on the television, a panel on top of Jellyfin (it would need our code inside
it), and the look of the other apps.

## Acceptance criteria
On the lab server:
- [ ] R1, R2 The button on a computer and on a phone, and after changing the name.
- [ ] R3 The button is still there after updating Jellyfin, and the other settings are those of the new image.
- [ ] R5 A device that is not accepted cannot change anything.
- [ ] R7, R8 Save, look at it in the player, take it out: the setting is the same as before.
- [ ] R10, R11 With a text of the user, before and after the first time.
- [ ] R12 With another password in Jellyfin.
- [ ] R13 A choice that is not in the list is refused.
- [ ] An independent audit, because it uses the password of an app.

With Marcos:
- [ ] On their phone, their computer and their television, if it is one of those that show it.

## What is known and what is not
- Tried in Jellyfin 12.2: the button on a computer and on a phone, that it is not on the television, and saving the theme
  through the API. The button was tried by changing the answer to the browser, not yet on a server.
- Chosen when coding: for `/web/config.json` alone, Caddy asks the panel, which gives the player's own file with the
  button added. If the panel does not answer, Caddy asks the player: it opens all the same, without the button.
- What there was before the first theme is what "As it came" gives back, also after later changes made in Jellyfin.
  Those are kept in the server too, and backups carry the record.
- The button is there only with a name (step 3), because the page is in the panel.
- The drawings of all the choices weigh about 10 MB. They do not go in the panel, which is at its limit: they
  are served apart, and only when that page is opened.

## Open questions
- When. Recommended: after v0.8 and before v0.9, so that the USB stick is not delayed.
