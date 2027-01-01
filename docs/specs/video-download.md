# Downloading a video

- Status: approved by Marcos on 2026-12-30; screens drawn, and coded on 2026-12-31
- Decision: [0027](../decisions/0027-scope-v09.md)

## Goal
One pastes the address of a page, chooses video or only sound, and keeps the file. Underneath works
[yt-dlp](https://github.com/yt-dlp/yt-dlp), which is not part of this repository.

## Requirements

### Using it
- R1 It is a tool that is added like a function and does not come by default. When adding it, it says what it does, and that one
  should only keep what one has permission to keep.
- R2 One address is one video. A list or a channel is refused, and it says so.
- R3 First it shows the title, the length and the approximate size. Nothing is downloaded until the yes.
- R4 Two choices: **Video**, up to 1080p and in a format that phones and televisions play, or **Only sound**.
- R5 It ends in the folder "Videos" of Files, with the rules of [files-inside](files-inside.md): nothing is replaced.
  Without Files, it is offered to save on the device one is using, and it is deleted from the server after a day.
- R6 It is a job: it goes on with the page closed, one at a time, and can be stopped.
- R7 It stops before the disk is full, and what was half done is deleted.
- R8 When it does not work it says what can be known: the page has no video, it asks for an account, or it is not
  supported now. It offers to look for a newer version of the piece and to try again.
- R9 It never asks for or keeps the accounts, cookies or passwords of other sites.

### Isolated
- R10 It works in a container of its own that exists only while it works, without privileges, with a limit of memory
  and time, and with a read-only system.
- R11 It sees no folder except an empty one of its own. Odiseus looks at the result and takes it to its place: only one
  file, of video or sound by what it is, with a clean name.
- R12 It reaches the internet, and nothing else: not the other apps, nor Odiseus, nor the devices of the home. An address of
  the home is refused, also when a name on the internet leads to it or a page sends to it.
- R13 The address one pastes is data, never an order: it is passed apart, only `http` and `https`, and without its settings
  files or additions.

### Its updates
- R14 The base of the container is a pinned image, as all. Only yt-dlp updates itself, once a day at most and only if the
  tool is used.
- R15 It is downloaded from the releases of its authors, and used only if their signature is right, with the key that
  comes inside Odiseus. If it is not, the one that was there stays, and it is said.
- R16 A new version is tried in the container before being used, without going to any site. If it does not start, the one before stays.
- R17 The panel says which version there is and since when, in the details.

### The project
- R18 The code, the tests, the texts and the screenshots name no site as a target, and no title that is not free. The tests use
  a page and a video of our own, on the lab server.
- R19 Nothing of Odiseus works around the protection of a site. It adds nothing to yt-dlp.

## Out of scope
- Whole lists, live broadcasts, subtitles, watching sites for new videos, accounts of sites, and sending the video to Films.

## Acceptance criteria
- [ ] R2, R9, R13 Tests: a list, an address of the home, another protocol, and an address that looks like an option.
- [ ] R15, R16 Tests: a wrong signature, a file cut in half, and a version that does not start.
- [ ] R3 to R7 Lab, with our own page: video, only sound, stop, a cut, and a disk almost full.
- [ ] R10 to R12 Lab: from inside the container, neither the router, nor another app, nor Odiseus answers. The same with a
  name that leads to the home, and with a page that sends there.
- [ ] R8 The three failures, with their sentence.
- [ ] An independent audit, because it runs a program that updates itself and opens addresses from outside.

## What is known and what is not
- The authors say that the stable version is often old and recommend that of each night. It needs a JavaScript runtime for
  some sites ([its page](https://pypi.org/project/yt-dlp), read on 2026-12-30). It goes in the pinned base.
- To check when coding: that the versions of each night are signed too. If only the stable ones are, those are used.
- A project of the same family [was taken down from GitHub in 2020 and came back](https://www.eff.org/deeplinks/2020/11/github-reinstates-youtube-dl-after-riaas-abuse-dmca).
  R18 and R19 lower that risk for Odiseus; they do not remove it.

## As built
- R2, R3: `--flat-playlist` tells a list from a video before anything is downloaded.
- R10 to R12: the container is in a network of its own. The firewall drops all that goes from it to the server,
  to private and reserved addresses and to the networks of the server. It asks public resolvers (Quad9 and
  Cloudflare), as the one of the home is in the home.
- R12, limit: the public address of the home is not in the list. A router that answers on it from inside can be
  reached.
- R14: the base is made on the server from three pinned images (Python, FFmpeg and Deno).
- R15: the versions of each night are signed too, so those are used. The signature is checked with the key of
  yt-dlp that is in `src/video/yt-dlp.key`.
- A title that nobody knows the size of shows no percent.
- The service of Odiseus writes in no folder of the server, reaches no internet and cannot touch the firewall. So
  what the panel asks for is done by `odiseus video answer`, which systemd runs apart, and which takes it by its input.
- Without the panel: `odiseus video add|look|get|stop|remove`.

## Open questions
- None.
