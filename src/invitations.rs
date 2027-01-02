//! One-day, single-use invitations for people at home (spec: docs/specs/first-entry.md, R11).

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::media::viewer_name;
use crate::service::write_json;

const DAY: u64 = 24 * 60 * 60;
/// So much can the clock go back. One made further ahead was made with a wrong clock.
const SKEW: u64 = 5 * 60;
const UNAVAILABLE: &str = "invitation is unavailable";
// Every handle in this process shares the lock across read, change and write.
static WRITE: Mutex<()> = Mutex::new(());

pub struct Invitations(PathBuf);

pub struct Secret(String);

impl Secret {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Invitation {
    pub id: String,
    pub name: String,
    pub made: u64,
    pub state: State,
}

#[derive(Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum State {
    Pending,
    Used { when: u64, device: String },
    Cancelled,
    Expired,
}

#[derive(Deserialize, Serialize)]
struct Entry {
    invitation: Invitation,
    hash: [u8; 32],
}

impl Invitation {
    fn pending(&self, now: u64) -> bool {
        self.state == State::Pending
            && self.made <= now.saturating_add(SKEW)
            && now.saturating_sub(self.made) < DAY
    }
}

impl Invitations {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join("invitations.json"))
    }

    pub fn invite(&self, name: &str, now: u64) -> Result<Secret, String> {
        self.edit(|entries| {
            let name = viewer_name(name).ok_or(
                "invitation name must have 1 to 20 letters, digits, spaces or - ' . _ @ +",
            )?;
            entries.retain(|entry| {
                let invitation = &entry.invitation;
                invitation.pending(now) || now.saturating_sub(invitation.made) <= 90 * DAY
            });
            let name_key = name.to_lowercase();
            let mut pending = 0;
            for entry in &mut *entries {
                let invitation = &mut entry.invitation;
                // One dated ahead of the clock would hold again later: it is cancelled too.
                let holds = invitation.pending(now);
                let ahead = invitation.state == State::Pending && invitation.made > now;
                if !holds && !ahead {
                    continue;
                }
                if invitation.name.to_lowercase() == name_key {
                    invitation.state = State::Cancelled;
                } else if holds {
                    pending += 1;
                }
            }
            if pending >= 100 {
                return Err("too many pending invitations".into());
            }
            let secret = Secret(random_token::<32>()?);
            entries.push(Entry {
                invitation: Invitation {
                    id: random_token::<16>()?,
                    name: name.into(),
                    made: now,
                    state: State::Pending,
                },
                hash: Sha256::digest(secret.as_str()).into(),
            });
            Ok(secret)
        })
    }

    pub fn look(&self, secret: &str, now: u64) -> Result<String, String> {
        let entries = self.load()?;
        let index = find(&entries, secret, now)?;
        Ok(entries[index].invitation.name.clone())
    }

    pub fn accept(&self, secret: &str, device: &str, now: u64) -> Result<String, String> {
        self.edit(|entries| {
            let index = find(entries, secret, now)?;
            let invitation = &mut entries[index].invitation;
            let device = device.chars().filter(|c| !c.is_control());
            invitation.state = State::Used {
                when: now,
                device: device.take(120).collect(),
            };
            Ok(invitation.name.clone())
        })
    }

    /// False if there was nothing to cancel: it was used already, or there is no such one.
    pub fn cancel(&self, id: &str) -> Result<bool, String> {
        self.edit(|entries| {
            let found = entries
                .iter_mut()
                .map(|entry| &mut entry.invitation)
                .find(|invitation| invitation.id == id && invitation.state == State::Pending);
            Ok(found
                .map(|invitation| invitation.state = State::Cancelled)
                .is_some())
        })
    }

    pub fn list(&self, now: u64) -> Result<Vec<Invitation>, String> {
        Ok(self
            .load()?
            .into_iter()
            .map(|entry| {
                let mut invitation = entry.invitation;
                if invitation.state == State::Pending && !invitation.pending(now) {
                    invitation.state = State::Expired;
                }
                invitation
            })
            .collect())
    }

    fn load(&self) -> Result<Vec<Entry>, String> {
        if fs::symlink_metadata(&self.0).is_err_and(|error| error.kind() == ErrorKind::NotFound) {
            return Ok(Vec::new());
        }
        let bytes = fs::read(&self.0).map_err(|_| "cannot read invitations file")?;
        serde_json::from_slice(&bytes).map_err(|_| "invalid invitations file".into())
    }

    fn edit<T>(
        &self,
        change: impl FnOnce(&mut Vec<Entry>) -> Result<T, String>,
    ) -> Result<T, String> {
        let _guard = WRITE.lock().map_err(|_| "cannot lock invitations file")?;
        let mut entries = self.load()?;
        let result = change(&mut entries)?;
        write_json(&self.0, &entries)?;
        Ok(result)
    }
}

fn find(entries: &[Entry], secret: &str, now: u64) -> Result<usize, String> {
    let hash: [u8; 32] = Sha256::digest(secret).into();
    entries
        .iter()
        .position(|entry| entry.hash == hash && entry.invitation.pending(now))
        .ok_or_else(|| UNAVAILABLE.into())
}

fn random_token<const N: usize>() -> Result<String, String> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "cannot generate invitation randomness")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::thread;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn preview_and_accept_at_the_expiry_boundary() {
        let dir = tempdir().unwrap();
        let store = Invitations::new(dir.path());
        assert!(store.list(0).unwrap().is_empty());
        let secret = store.invite("  Alice  ", 10).unwrap();
        let token = secret.as_str();
        assert_eq!(URL_SAFE_NO_PAD.decode(token).unwrap().len(), 32);
        assert!(!format!("{secret:?}").contains(token));
        assert!(!fs::read_to_string(&store.0).unwrap().contains(token));
        assert_eq!(store.look(token, 9).unwrap(), "Alice");
        let ahead = store.invite("Later", 10 + SKEW + 1).unwrap();
        assert!(store.look(ahead.as_str(), 10).is_err());
        assert_eq!(store.look(token, 10 + DAY - 1).unwrap(), "Alice");
        assert_eq!(store.list(10 + DAY - 1).unwrap()[0].state, State::Pending);
        assert_eq!(store.look(token, 10 + DAY).unwrap_err(), UNAVAILABLE);
        assert_eq!(
            store.accept(token, "TV", 10 + DAY).unwrap_err(),
            UNAVAILABLE
        );
        assert_eq!(store.list(10 + DAY).unwrap()[0].state, State::Expired);
    }

    #[test]
    fn replacement_and_cancellation_make_secrets_unavailable() {
        let dir = tempdir().unwrap();
        let store = Invitations::new(dir.path());
        for name in [" ", "Alice\u{7}Bob", "abcdefghijklmnopqrstu"] {
            assert!(store.invite(name, 0).is_err());
        }
        let first = store.invite("Éva", 0).unwrap();
        let second = store.invite("éVA", 1).unwrap();
        let entries = store.list(1).unwrap();
        assert_eq!(entries[0].state, State::Cancelled);
        assert_eq!(entries[1].state, State::Pending);
        assert_ne!(entries[1].id, second.as_str());
        assert!(store.cancel(&entries[1].id).unwrap());
        assert!(!store.cancel(&entries[1].id).unwrap());
        for token in [first.as_str(), second.as_str(), "unknown"] {
            assert_eq!(store.look(token, 1).unwrap_err(), UNAVAILABLE);
            assert_eq!(store.accept(token, "TV", 1).unwrap_err(), UNAVAILABLE);
        }
        assert_eq!(store.list(1).unwrap()[1].state, State::Cancelled);
    }

    #[test]
    fn simultaneous_accepts_record_only_one_use() {
        let dir = tempdir().unwrap();
        let store = Invitations::new(dir.path());
        let secret = store.invite("Alice", 10).unwrap();
        let barrier = Barrier::new(2);
        let accept = || {
            let handle = Invitations::new(dir.path());
            let device = format!("\n{}\u{7}", "é".repeat(130));
            barrier.wait();
            handle.accept(secret.as_str(), &device, 11)
        };
        let (first, second) = thread::scope(|scope| {
            let first = scope.spawn(accept);
            let second = scope.spawn(accept);
            (first.join().unwrap(), second.join().unwrap())
        });
        let (used, refused) = if first.is_ok() {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(used.unwrap(), "Alice");
        assert_eq!(refused.unwrap_err(), UNAVAILABLE);
        let entries = store.list(11).unwrap();
        assert!(!store.cancel(&entries[0].id).unwrap());
        assert_eq!(
            store.list(11).unwrap()[0].state,
            State::Used {
                when: 11,
                device: "é".repeat(120),
            }
        );
    }

    #[test]
    fn broken_store_is_left_in_place() {
        let dir = tempdir().unwrap();
        let store = Invitations::new(dir.path());
        fs::write(&store.0, "{").unwrap();
        let check_calls = |store: &Invitations| {
            assert!(store.invite("Alice", 0).is_err());
            assert!(store.look("unknown", 0).is_err());
            assert!(store.accept("unknown", "TV", 0).is_err());
            assert!(store.cancel("id").is_err());
            assert!(store.list(0).is_err());
        };
        check_calls(&store);
        assert_eq!(fs::read_to_string(&store.0).unwrap(), "{");
        let other_dir = tempdir().unwrap();
        let store = Invitations::new(other_dir.path());
        fs::create_dir(&store.0).unwrap();
        check_calls(&store);
        assert!(store.0.is_dir());
    }

    #[test]
    fn pending_cap_allows_replacement_and_old_entries_are_pruned() {
        let dir = tempdir().unwrap();
        let store = Invitations::new(dir.path());
        let entries = (0..100)
            .map(|i| Entry {
                invitation: Invitation {
                    id: i.to_string(),
                    name: format!("Guest {i}"),
                    made: 0,
                    state: State::Pending,
                },
                hash: [0; 32],
            })
            .collect::<Vec<_>>();
        write_json(&store.0, &entries).unwrap();
        assert!(store.invite("Extra", 1).is_err());
        store.invite("Guest 0", 1).unwrap();
        assert_eq!(store.list(1).unwrap().len(), 101);
        store.invite("Extra", 90 * DAY + 2).unwrap();
        assert_eq!(store.list(90 * DAY + 2).unwrap().len(), 1);
    }
}
