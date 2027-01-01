//! A server goes on with its lid closed (docs/specs/system-service.md, R8). Without this a
//! laptop suspends when it is shut, and nothing in it answers.

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use crate::system;

/// A drop-in, so that no file of the system is edited.
const OURS: &str = "usr/local/lib/systemd/logind.conf.d/10-odiseus.conf";
const TEXT: &str = "\
# Written by Odiseus, so that this server goes on with its lid closed. To choose otherwise, set
# HandleLidSwitch= in /etc/systemd/logind.conf: Odiseus then takes this file away.
[Login]
HandleLidSwitch=ignore
HandleLidSwitchExternalPower=ignore
HandleLidSwitchDocked=ignore
";
/// Where somebody can have chosen what the lid does. What comes with Ubuntu, in /usr/lib, is
/// not a choice of theirs.
const MAIN: [&str; 2] = ["etc/systemd/logind.conf", "run/systemd/logind.conf"];
const DROP_INS: [&str; 3] = [
    "etc/systemd/logind.conf.d",
    "run/systemd/logind.conf.d",
    "usr/local/lib/systemd/logind.conf.d",
];

/// Writes the drop-in, or takes it away if somebody chose by hand, and tells logind if it
/// changed. A problem here is said and nothing else: it must not stop what asked for it.
pub fn keep_awake() {
    match write(Path::new("/")) {
        Ok(false) => {}
        Ok(true) => {
            let args = ["reload", "systemd-logind"];
            let told = system::run("systemctl", &args, None, Duration::from_secs(30));
            if !told.is_ok_and(|out| out.ok()) {
                eprintln!("what the lid does changes when the server is next restarted");
            }
        }
        Err(e) => eprintln!("closing the lid may suspend this server: {e}"),
    }
}

/// Whether something changed under `root`.
fn write(root: &Path) -> Result<bool, String> {
    let path = root.join(OURS);
    let failed = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let now = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(failed(e)),
    };
    // Somebody edited our file: it is theirs now, to keep.
    if now.as_deref().is_some_and(|text| text != TEXT) {
        return Ok(false);
    }
    // A rule for one key alone would change what the others do for them, so all or nothing.
    // Their lines in the main file would lose to a drop-in, so ours cannot stay.
    if chosen_by_hand(root, &path)? {
        if now.is_none() {
            return Ok(false);
        }
        return fs::remove_file(&path).map(|()| true).map_err(failed);
    }
    if now.is_some() {
        return Ok(false);
    }
    let dir = path.parent().expect("inside a folder");
    fs::create_dir_all(dir).map_err(failed)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    tmp.write_all(TEXT.as_bytes()).map_err(failed)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o644))
        .map_err(failed)?;
    tmp.persist(&path).map_err(|e| failed(e.error))?;
    Ok(true)
}

fn chosen_by_hand(root: &Path, ours: &Path) -> Result<bool, String> {
    let mut files: Vec<_> = MAIN.iter().map(|file| root.join(file)).collect();
    for dir in DROP_INS {
        match fs::read_dir(root.join(dir)) {
            Ok(entries) => files.extend(
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "conf") && p != ours),
            ),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read {dir}: {e}")),
        }
    }
    Ok(files.iter().any(|file| {
        fs::read_to_string(file).is_ok_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("HandleLidSwitch"))
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn a_closed_lid_is_ignored_and_saying_it_again_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        // What Ubuntu ships: only comments.
        put(d.path(), MAIN[0], "[Login]\n#HandleLidSwitch=suspend\n");
        assert!(write(d.path()).unwrap());
        assert_eq!(fs::read_to_string(d.path().join(OURS)).unwrap(), TEXT);
        assert!(!write(d.path()).unwrap());
    }

    #[test]
    fn what_was_chosen_by_hand_wins_also_when_chosen_later() {
        for file in [
            MAIN[0],
            MAIN[1],
            "etc/systemd/logind.conf.d/mine.conf",
            "run/systemd/logind.conf.d/50-x.conf",
        ] {
            let d = tempfile::tempdir().unwrap();
            assert!(write(d.path()).unwrap());
            put(d.path(), file, "[Login]\n  HandleLidSwitch=suspend\n");
            assert!(write(d.path()).unwrap(), "{file}");
            assert!(!d.path().join(OURS).exists(), "{file}");
            assert!(!write(d.path()).unwrap(), "{file}");
        }
    }

    #[test]
    fn our_file_edited_by_hand_is_left_as_it_is() {
        let d = tempfile::tempdir().unwrap();
        let mine = "[Login]\nHandleLidSwitch=suspend\n";
        put(d.path(), OURS, mine);
        assert!(!write(d.path()).unwrap());
        put(d.path(), MAIN[0], "HandleLidSwitch=lock\n");
        assert!(!write(d.path()).unwrap());
        assert_eq!(fs::read_to_string(d.path().join(OURS)).unwrap(), mine);
    }

    #[test]
    fn other_settings_of_logind_change_nothing() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), MAIN[0], "[Login]\nHandlePowerKey=ignore\n");
        put(
            d.path(),
            "etc/systemd/logind.conf.d/a.txt",
            "HandleLidSwitch=suspend\n",
        );
        assert!(write(d.path()).unwrap());
        assert!(d.path().join(OURS).exists());
    }
}
