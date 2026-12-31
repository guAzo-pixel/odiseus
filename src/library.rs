//! Putting music and audiobooks in (spec: docs/specs/small-catalog.md, R9 to R12).
//!
//! The panel writes in no data folder. Each file goes through a process of its own, run by the
//! `odiseus` user, that can only write in the folder of that library.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::secrets::O_NOFOLLOW;

const O_NONBLOCK: i32 = 0o4000;

/// The ones that are filled from the panel: the app, and the role of its folder.
pub const LIBRARIES: [(&str, &str); 2] = [
    ("navidrome", "media.music"),
    ("audiobookshelf", "media.audiobooks"),
];

/// Where in the folder of its library what is added goes. The player of audiobooks only looks in
/// `books` and `podcasts`: what is left beside them is never heard.
pub fn within(app: &str, path: &str) -> String {
    match app {
        "audiobookshelf" => format!("books/{path}"),
        _ => path.to_owned(),
    }
}

/// What a file that is on its way is called. The apps do not read hidden files.
pub const COMING: &str = ".odiseus-coming-";
/// Folders inside folders.
const DEEP: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Took {
    /// It is there now, maybe with a number after its name.
    New,
    /// It was there already.
    Same,
    /// It is not sound, a cover or a list.
    Kind,
    /// It does not fit in the disk.
    Full,
    /// A file cannot be called that.
    Name,
    /// It did not arrive whole.
    Cut,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Answer {
    pub took: Took,
    /// How it is called in the end.
    pub name: String,
}

/// Is this what its name says: sound, a picture of a cover or a list of songs (R10).
fn taken(name: &str, head: &[u8]) -> bool {
    let Some((_, end)) = name.rsplit_once('.') else {
        return false;
    };
    let starts = |s: &[u8]| head.starts_with(s);
    let at = |from: usize, s: &[u8]| head.get(from..from + s.len()) == Some(s);
    // The frame of MPEG audio, as in an MP3 or an AAC without anything before.
    let frame = head.len() > 1 && head[0] == 0xff && head[1] & 0xe0 == 0xe0;
    match end.to_ascii_lowercase().as_str() {
        "mp3" => starts(b"ID3") || frame,
        "aac" => starts(b"ID3") || frame,
        "flac" => starts(b"fLaC") || starts(b"ID3"),
        "ogg" | "oga" | "opus" => starts(b"OggS"),
        "m4a" | "m4b" => at(4, b"ftyp"),
        "wav" => starts(b"RIFF") && at(8, b"WAVE"),
        "aif" | "aiff" => starts(b"FORM") && at(8, b"AIF"),
        "wma" => starts(&[0x30, 0x26, 0xb2, 0x75, 0x8e, 0x66, 0xcf, 0x11]),
        "ape" => starts(b"MAC "),
        "wv" => starts(b"wvpk"),
        "dsf" => starts(b"DSD "),
        "jpg" | "jpeg" => starts(&[0xff, 0xd8, 0xff]),
        "png" => starts(&[0x89, b'P', b'N', b'G']),
        "gif" => starts(b"GIF8"),
        "webp" => starts(b"RIFF") && at(8, b"WEBP"),
        // Lists are text: a program is full of zeros. UTF-16 begins with its mark.
        "m3u" | "m3u8" | "pls" | "cue" => {
            !head.contains(&0) || starts(&[0xff, 0xfe]) || starts(&[0xfe, 0xff])
        }
        _ => false,
    }
}

/// The folders and the name of what is sent, if a file can be called that.
fn parts(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path.split('/').collect();
    let good = |p: &&str| {
        // Room for the number that may come after.
        !p.is_empty() && p.len() <= 240 && !p.starts_with('.') && !p.chars().any(char::is_control)
    };
    (parts.len() <= DEEP && parts.iter().all(good)).then_some(parts)
}

/// "Song (2).mp3".
fn numbered(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((base, end)) => format!("{base} ({n}).{end}"),
        None => format!("{name} ({n})"),
    }
}

fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let other = fs::symlink_metadata(b)?;
    if !other.is_file() || fs::symlink_metadata(a)?.len() != other.len() {
        return Ok(false);
    }
    // Never wait for what was put there meanwhile.
    let open = |p: &Path| {
        let flags = O_NOFOLLOW | O_NONBLOCK;
        OpenOptions::new().read(true).custom_flags(flags).open(p)
    };
    let (mut x, mut y) = (open(a)?, open(b)?);
    let (mut p, mut q) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = x.read(&mut p)?;
        if n == 0 {
            return Ok(true);
        }
        y.read_exact(&mut q[..n])?;
        if p[..n] != q[..n] {
            return Ok(false);
        }
    }
}

/// Removes what a cut left behind, a day later.
fn clean(dir: &Path) {
    let old = SystemTime::now() - Duration::from_secs(24 * 3600);
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(COMING)
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t < old)
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Puts in `library` the `size` bytes of `from`, as `path`. Nothing is replaced, and `free` must
/// stay free in the disk.
pub fn take(
    library: &Path,
    path: &str,
    size: u64,
    (free, left): (u64, u64),
    mut from: impl Read,
) -> io::Result<Answer> {
    let named = |took, name: &str| Answer {
        took,
        name: name.to_owned(),
    };
    let Some(parts) = parts(path) else {
        return Ok(named(Took::Name, ""));
    };
    let (name, folders) = parts.split_last().expect("split gives at least one");
    let mut head = [0; 4096];
    let mut read = 0;
    while read < head.len() {
        match from.read(&mut head[read..])? {
            0 => break,
            n => read += n,
        }
    }
    if !taken(name, &head[..read]) {
        return Ok(named(Took::Kind, name));
    }
    if size.saturating_add(left) > free {
        return Ok(named(Took::Full, name));
    }
    let mut dir = library.to_path_buf();
    for folder in folders {
        dir.push(folder);
        match fs::create_dir(&dir) {
            Ok(()) => fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // Never through a link, and never over a file.
                if !fs::symlink_metadata(&dir)?.is_dir() {
                    return Ok(named(Took::Name, name));
                }
            }
            Err(e) => return Err(e),
        }
    }
    clean(library);
    let coming: PathBuf = library.join(format!("{COMING}{}", std::process::id()));
    let done = write_and_place(&coming, &dir, name, size, &head[..read], from);
    let _ = fs::remove_file(&coming);
    done
}

fn write_and_place(
    coming: &Path,
    dir: &Path,
    name: &str,
    size: u64,
    head: &[u8],
    from: impl Read,
) -> io::Result<Answer> {
    let mut to = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(O_NOFOLLOW)
        .open(coming)?;
    to.write_all(head)?;
    // One byte more than said, to know if more came.
    let rest = size.saturating_add(1).saturating_sub(head.len() as u64);
    let came = head.len() as u64 + io::copy(&mut from.take(rest), &mut to)?;
    if came != size {
        return Ok(Answer {
            took: Took::Cut,
            name: name.to_owned(),
        });
    }
    to.set_permissions(fs::Permissions::from_mode(0o644))?;
    to.sync_all()?;
    for n in 1..1000 {
        let called = if n == 1 {
            name.to_owned()
        } else {
            numbered(name, n)
        };
        let place = dir.join(&called);
        // A link never replaces.
        match fs::hard_link(coming, &place) {
            Ok(()) => {
                return Ok(Answer {
                    took: Took::New,
                    name: called,
                });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if same(coming, &place)? {
                    return Ok(Answer {
                        took: Took::Same,
                        name: called,
                    });
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Answer {
        took: Took::Name,
        name: name.to_owned(),
    })
}

/// Gives one file to a process that does `take` as the `odiseus` user, shut in everything but
/// the folder of the library. The bytes go by its input.
pub fn send(library: &Path, path: &str, size: u64, mut from: impl Read) -> Result<Answer, String> {
    let dir = library.to_string_lossy();
    let user = crate::server::USER;
    let mut child = Command::new("systemd-run")
        .args(["--quiet", "--pipe", "--wait", "--collect"])
        // A `$` in a name is part of the name.
        .arg("--expand-environment=no")
        .arg("--description=Odiseus puts a file in a library")
        .arg(format!("--uid={user}"))
        .arg(format!("--gid={user}"))
        .args([
            "--property=ProtectSystem=strict",
            "--property=PrivateNetwork=yes",
            "--property=PrivateTmp=yes",
            "--property=PrivateDevices=yes",
            "--property=NoNewPrivileges=yes",
            "--property=RuntimeMaxSec=6h",
        ])
        .arg(format!("--property=ReadWritePaths=\"{dir}\""))
        .arg(crate::service::PROGRAM)
        .args(["take", &dir, &size.to_string()])
        // After `--`, a name that begins with a dash is a name.
        .args(["--", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("systemd-run: {e}"))?;
    let mut to = child.stdin.take().expect("it was piped");
    // It may stop reading: then it says why.
    let _ = io::copy(&mut from, &mut to);
    drop(to);
    // What is left is read, or the browser would not hear the answer.
    let _ = io::copy(&mut from, &mut io::sink());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|_| {
        let why = String::from_utf8_lossy(&out.stderr);
        format!("putting a file in {dir}: {}", why.trim())
    })
}

/// How many songs or parts there are, without the covers and the lists.
pub fn sounds(library: &Path) -> u64 {
    fn count(dir: &Path, deep: usize, n: &mut u64) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') || *n >= 100_000 {
                continue;
            }
            if kind.is_dir() && deep < DEEP * 2 {
                count(&e.path(), deep + 1, n);
            } else if kind.is_file()
                && name.rsplit_once('.').is_some_and(|(_, end)| {
                    [
                        "mp3", "aac", "flac", "ogg", "oga", "opus", "m4a", "m4b", "wav", "aif",
                        "aiff", "wma", "ape", "wv", "dsf",
                    ]
                    .contains(&end)
                })
            {
                *n += 1;
            }
        }
    }
    let mut n = 0;
    count(library, 0, &mut n);
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &[u8] = b"ID3\x04 a song";

    fn put(dir: &Path, path: &str, bytes: &[u8]) -> (Took, String) {
        let a = take(dir, path, bytes.len() as u64, (1000, 10), bytes).unwrap();
        (a.took, a.name)
    }

    #[test]
    fn a_song_goes_in_its_folders_and_nothing_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(put(d, "Disc/one.mp3", SONG), (Took::New, "one.mp3".into()));
        assert_eq!(put(d, "Disc/one.mp3", SONG), (Took::Same, "one.mp3".into()));
        let other = b"ID3\x04 another";
        assert_eq!(
            put(d, "Disc/one.mp3", other),
            (Took::New, "one (2).mp3".into())
        );
        assert_eq!(
            put(d, "Disc/one.mp3", other),
            (Took::Same, "one (2).mp3".into())
        );
        assert_eq!(fs::read(d.join("Disc/one.mp3")).unwrap(), SONG);
        assert_eq!(sounds(d), 2);
    }

    #[test]
    fn a_book_goes_where_the_player_looks() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let book = within("audiobookshelf", "A book/part 1.mp3");
        assert_eq!(put(d, &book, SONG).0, Took::New);
        assert!(d.join("books/A book/part 1.mp3").is_file());
        assert_eq!(within("navidrome", "Disc/one.mp3"), "Disc/one.mp3");
        assert_eq!(
            put(d, &within("audiobookshelf", "../x.mp3"), SONG).0,
            Took::Name
        );
    }

    #[test]
    fn only_what_is_sound_a_cover_or_a_list_by_what_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(put(d, "song.mp3", b"\x7fELF\x02\x01\0\0").0, Took::Kind);
        assert_eq!(put(d, "run.sh", SONG).0, Took::Kind);
        assert_eq!(put(d, "list.m3u", b"\x7fELF\0\0").0, Took::Kind);
        assert_eq!(put(d, "list.m3u", b"#EXTM3U\none.mp3\n").0, Took::New);
        assert_eq!(put(d, "cover.jpg", b"\xff\xd8\xff\xe0 jpg").0, Took::New);
        assert_eq!(put(d, "book.m4b", b"\0\0\0\x20ftypM4B ").0, Took::New);
    }

    #[test]
    fn nothing_half_done_nothing_outside_and_the_disk_is_not_filled() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("music");
        fs::create_dir(&d).unwrap();
        for path in [
            "../x.mp3",
            "/x.mp3",
            "a//x.mp3",
            ".x.mp3",
            "a/.hidden/x.mp3",
        ] {
            assert_eq!(put(&d, path, SONG).0, Took::Name, "{path}");
        }
        std::os::unix::fs::symlink(dir.path(), d.join("out")).unwrap();
        assert_eq!(put(&d, "out/x.mp3", SONG).0, Took::Name);
        assert!(!dir.path().join("x.mp3").exists());
        let cut = take(&d, "cut.mp3", 100, (1000, 10), SONG).unwrap();
        assert_eq!(cut.took, Took::Cut);
        let more = take(&d, "more.mp3", 5, (1000, 10), SONG).unwrap();
        assert_eq!(more.took, Took::Cut);
        let full = take(&d, "full.mp3", 995, (1000, 10), SONG).unwrap();
        assert_eq!(full.took, Took::Full);
        let left: Vec<_> = fs::read_dir(&d).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "only the link: {left:?}");
    }

    /// By hand, as root on a system with systemd, with the program installed:
    /// `ODISEUS_LAB_LIBRARY=<a folder of the odiseus user> cargo test lab_a_song -- --ignored`.
    #[test]
    #[ignore = "needs systemd and root"]
    fn lab_a_song_goes_in_by_a_process_of_its_own() {
        let dir = PathBuf::from(std::env::var("ODISEUS_LAB_LIBRARY").unwrap());
        let song = [SONG, &vec![7; 3 << 20]].concat();
        let size = song.len() as u64;
        let put = |path: &str, size, bytes: &[u8]| send(&dir, path, size, bytes).unwrap().took;
        for path in ["A disc/-one \"two\".mp3", "$ong ${HOME} $$ %h.mp3"] {
            assert_eq!(put(path, size, &song), Took::New);
            assert_eq!(put(path, size, &song), Took::Same);
            assert!(dir.join(path).is_file(), "{path}");
        }
        assert_eq!(put("cut.mp3", size + 1, &song), Took::Cut);
        assert_eq!(put("run.mp3", size, &vec![0; song.len()]), Took::Kind);
        assert_eq!(sounds(&dir), 2);
    }
}
