# Protected downloads

- Status: approved by Marcos on 2026-12-30, with its first two screens (the ship and the choice)
- Decision: [0027](../decisions/0027-scope-v09.md)

## Goal
Whoever has never heard of a VPN understands what others see when they download, chooses with that in front, and can
protect it in a few steps. If the protection falls, the downloads stop.

Today Films and series downloads by torrent with the connection of the home, and Odiseus does not say it.

## What it says, in these words or simpler
- **Without a VPN**, everyone who shares the same file sees the address of your home on the internet, and your internet
  company can see that you use this kind of download.
- **With a VPN**, they see the address of the VPN. Your internet company sees only that you use one.
- **What it does not do**: it does not make legal what is not, it does not make a file safe, and the company of the VPN could
  see what your internet company no longer sees. So it matters which one.
- **It is not the access from away from home.** That is another connection and goes on as it is.

## Requirements

### Choosing
- R1 A new Films and series comes with the downloads stopped until one chooses: "Protect them", clearly recommended,
  or "Go on without protection". Everything else works meanwhile.
- R2 Going on without it is allowed after reading the first two sentences above. It is not asked again each time, but
  Downloads always says "Not protected", with the button to protect them.
- R3 In a home that already downloads nothing is cut. The panel shows the same choice as a notice until it is answered.

### Hiring one
- R4 Three options are shown, with what sets them apart, the approximate price with the date it was checked, and the link to
  the page of the company. **No link pays Odiseus**, and it says so. Paying is done there: Odiseus never asks for a card.
- R5 The table is part of each version and is checked before publishing. Who is recommended and why is in this repository.
- R6 Any other company that gives a WireGuard file works too, as "Another one".
- R7 The steps are drawn one per screen, as in the assistant of the access from outside: hire it, get its file, and
  put it in the panel.

### How it is shown (approved by Marcos on 2026-12-30)
- R18 The risk is told with something that happens to our ship, one more of its states. Its design does not change: same sail, same letters,
  nothing drawn around it. No address is written on it.
  - **Leak**, without protection: its near side is open, it leans, and it loses letters that turn into squares of the sea.
  - **Covered**, with a VPN: boards of the colour of that company cover the side.
  - **Stopped**, if the VPN falls: the sail is furled and the oars are still.
- R19 The words say the same as the ship: "You have a leak", "Who covers it?", "Leak covered". Whoever does not see the drawing misses nothing.
- R20 Each option has its name and a drawing of ours made as the ship is: something of its country, in its colours. Proton VPN, a Swiss
  mountain in purple; AirVPN, the tower of Pisa in light blue; Mullvad, the painted horse of Dalarna in yellow and blue. **No logo is used**,
  and nothing that looks like one.
- R21 The panel compares them in four lines: the price, what one has to do, if others have reviewed it, and if it downloads fast. "More information"
  has the best and the worst of each, where it is, what it keeps, the prices, who is recommended, that nobody pays Odiseus, and the sources with their date.

### Connecting
- R8 The file is taken by pasting it or choosing it. It is checked before being used: only the keys that are needed, and nothing in it
  that runs an order. It is kept with the secrets, and never goes to a log, to the browser again, or to a backup that is not encrypted.
- R9 Before saying "Protected", Odiseus checks that the downloads go out with another address than the home. It shows both,
  so that it can be seen.
- R10 If the company opens a port, Odiseus puts it in the downloads by itself, also when it changes. If not, it works the same,
  sometimes slower, and it says so.
- R11 What goes through the VPN is only the downloads. The panel, the player, the photos and the searches do not, and it says
  that the searches still go out from the home.

### If it falls
- R12 **Without the VPN nothing is downloaded or shared.** There is no moment, not at the start, in an update or in a repair,
  in which the downloads go out by the home. Names are asked through the VPN too, and IPv6 has no other way out.
- R13 The panel says "Downloads stopped: the protection is not connected", with what can be known: the file is no longer valid, the
  company does not answer, or there is no internet. It tries again by itself, and the notice reaches the phone after 30 minutes.
- R14 Taking the protection off asks for the passkey, and leaves the downloads stopped until R1 is answered again.

### How it is built
- R15 One container with [Gluetun](https://github.com/qdm12/gluetun) (MIT), pinned, gives the network to the downloads. The other apps
  still reach them by the same name.
- R16 It needs to manage its own network, which [package-format](package-format.md) forbids to every package. It is allowed only to this piece, from
  Odiseus's own code. A package cannot ask for it. It never has the network of the server.
- R17 eMule will use the same protection, and it will be obligatory for it (v1.1).

## The three options, checked on 2026-12-30

| Company | Country | Price | Opens a port | Reviewed by others | Sets it apart |
| --- | --- | --- | --- | --- | --- |
| [Proton VPN](https://protonvpn.com/support/port-forwarding), paid plan | Switzerland | About 4 USD a month for the first year, then more; 10 for one month | Yes, and Gluetun does it alone | [Each year since 2022](https://protonvpn.com/blog/no-logs-audit) | The easiest: the port sets itself |
| [AirVPN](https://airvpn.org/faq/port_forwarding/) | Italy, and it does not admit who lives there | [7 EUR one month, 49 one year, 99 three years](https://airvpn.org/plans/) | Yes, chosen once on its page | None found | Cheaper for longer times |
| [Mullvad](https://mullvad.net/en/pricing) | Sweden | 5 EUR a month, always | [No, since 2023](https://mullvad.net/en/blog/removing-the-support-for-forwarded-ports) | Several times | One month at a time, without giving an e-mail or a name |

Recommended: Proton VPN, because it needs the fewest steps. The prices of AirVPN and Mullvad come from their own pages. That of AirVPN is the normal
one, without the discount of Christmas that was there that day. That of Proton comes from [a review](https://cybernews.com/best-vpn/protonvpn-review/pricing/)
of November: it is checked in its shop before publishing. No free plan is offered: that of Proton has no torrents.

## Out of scope
- Our own VPN, paying through Odiseus, protecting the searches or the whole server, and eMule (v1.1).

## Acceptance criteria
- [ ] R8 Tests: a good file, one with orders inside, one cut in half, and that the key is in no log or answer.
- [ ] R1 to R3 Lab, in the browser: a new home and one that already downloads.
- [ ] R9, R12 Lab, with a VPN of our own: looking at everything that leaves the server while the VPN is cut, the container is killed,
  the server restarts, and there is an update and a repair. Not one packet of the downloads goes out by the home, with IPv4,
  IPv6 or DNS.
- [ ] R10 Lab: a port that changes.
- [ ] R15 Films and Series still talk to the downloads, and a finished download still enters the library with a hard link.
- [ ] An independent audit, because it touches the network, a secret and a permission that was forbidden.

With Marcos:
- [ ] With a VPN of theirs, and that the words are understood by somebody who knows nothing of this.

## Decided (2026-12-30)
- The downloads of a new home wait for the choice (R1).
- The ship with a leak and the three drawings, without logos (R18 to R20).
