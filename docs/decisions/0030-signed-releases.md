# 0030: Releases are signed with a key of their own

Date: 2027-01-02

- Status: proposed. It waits for Marcos's approval, with [update-odiseus](../specs/update-odiseus.md)

## Decision
The panel installs a new Odiseus as root, so it has to know that it is the real one. Each release has a small file with
its version and its digest, signed with an Ed25519 key. The installed program has the public key inside.

- **Where the key is.** In GitHub, in an environment called `release` that only the job that publishes can use, only
  for version tags, and only after Marcos accepts it. He can accept from the phone. This is also how his permission to publish is
  given.
- **A spare one.** Every program knows two public keys. The private half of the second one is never on GitHub: Marcos
  keeps it offline. If the first is lost or stolen, the next release is signed with the spare and brings a new pair.
- Marcos makes both on his PC with a script, once. Claude never sees them.

## Why not something else
- **Only HTTPS and the digest in `install.sh`,** as now: both come from the same place, so whoever could change the release
  would change both. It is acceptable for a command that a person runs, not for a server that updates by itself.
- **The GitHub attestation** that releases already have: checking it in the server needs a large library and more
  services. It stays, for whoever wants to check by hand.
- **Signing by hand on his PC:** safer, but each release would wait for him to be at home.

## What it does not protect from
Whoever takes over Marcos's GitHub account could change those rules and sign. Two-step sign-in is what protects it. The
three days of waiting at night give time to withdraw a release.
