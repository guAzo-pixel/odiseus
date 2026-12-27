//! Erasing the chosen disk and installing Ubuntu on it (docs/specs/usb-install.md, R13 to R18).
//!
//! The only part of the stick that writes, and only after `stick::ask`. **Everything reaches the disk
//! through its `by-diskseq` path**: the kernel gives each disk a number when it is plugged in and never
//! uses it again, so if that disk goes away the path is gone too, and no other one can take its place.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::computer::{self, Disk, Judged};
use crate::system::run;

const FROM: &str = "https://cloud-images.ubuntu.com/minimal/releases/resolute/release";
const IMAGE: &str = "ubuntu-26.04-minimal-cloudimg-amd64.img";
/// Canonical's keys for these images, taken from Ubuntu's own package when the stick is built.
const KEYS: &str = "/usr/share/odiseus/ubuntu-images.gpg";
/// In memory: this system has no disk.
const HERE: &str = "/tmp/odiseus";
const ON: &str = "/mnt";
/// More than the image or its list will ever be.
const MOST: u64 = 2 << 30;
const MOMENT: Duration = Duration::from_secs(60);
const LONG: Duration = Duration::from_secs(30 * 60);
/// The names of the partition, to know a disk of ours when it is seen again (R18, R19).
pub const HALF: &str = "odiseus-half";
pub const WHOLE: &str = "odiseus";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Internet went away. It can go on from where it was.
    Cut(String),
    /// The signature is not Canonical's, or the image is not the one it signed.
    False,
    /// The disks are not the ones that were chosen from.
    Changed,
    Other(String),
}

fn other(e: impl std::fmt::Display) -> Trouble {
    Trouble::Other(e.to_string())
}

/// What is being downloaded. It is kept between tries.
#[derive(Default)]
pub struct Download {
    wanted: Option<String>,
    got: u64,
    sum: Sha256,
}

impl Download {
    /// Gets the image and proves that it is Canonical's. `tick` receives from 0 to 100.
    pub fn go(&mut self, tick: &mut dyn FnMut(u8)) -> Result<PathBuf, Trouble> {
        self.get(FROM, Path::new(HERE), Path::new(KEYS), tick)
    }

    fn get(
        &mut self,
        from: &str,
        here: &Path,
        keys: &Path,
        tick: &mut dyn FnMut(u8),
    ) -> Result<PathBuf, Trouble> {
        fs::create_dir_all(here).map_err(other)?;
        let image = here.join("image");
        let wanted = match &self.wanted {
            Some(w) => w.clone(),
            None => {
                let (list, signature) = (here.join("list"), here.join("list.gpg"));
                for (name, file) in [("SHA256SUMS", &list), ("SHA256SUMS.gpg", &signature)] {
                    let mut text = Vec::new();
                    let answer = agent().get(&format!("{from}/{name}")).call().map_err(cut)?;
                    let mut body = answer.into_reader().take(1 << 20);
                    body.read_to_end(&mut text).map_err(cut)?;
                    fs::write(file, text).map_err(other)?;
                }
                let w = signed(&list, &signature, keys)?;
                *self = Self {
                    wanted: Some(w.clone()),
                    ..Self::default()
                };
                File::create(&image).map_err(other)?;
                w
            }
        };
        self.more(&format!("{from}/{IMAGE}"), &image, tick)?;
        let sum = std::mem::take(self).sum.finalize();
        let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
        if sum != wanted {
            let _ = fs::remove_file(&image);
            return Err(Trouble::False);
        }
        Ok(image)
    }

    /// From where it was, until the end.
    fn more(&mut self, url: &str, image: &Path, tick: &mut dyn FnMut(u8)) -> Result<(), Trouble> {
        let asked = agent()
            .get(url)
            .set("Range", &format!("bytes={}-", self.got));
        let answer = asked.call().map_err(cut)?;
        if self.got > 0 && answer.status() != 206 {
            // It does not know how to go on, so it starts again.
            (self.got, self.sum) = (0, Sha256::new());
            File::create(image).map_err(other)?;
        }
        let left: u64 = answer
            .header("Content-Length")
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| Trouble::Cut("the size of the image is not known".into()))?;
        let all = self.got + left;
        if all > MOST {
            return Err(Trouble::False);
        }
        let mut file = File::options().append(true).open(image).map_err(other)?;
        let mut body = answer.into_reader();
        let mut buf = vec![0; 1 << 18];
        while self.got < all {
            let n = body.read(&mut buf).map_err(cut)?;
            if n == 0 {
                return Err(Trouble::Cut("the download ended before its time".into()));
            }
            file.write_all(&buf[..n]).map_err(other)?;
            self.sum.update(&buf[..n]);
            self.got += n as u64;
            tick((self.got * 100 / all).min(100) as u8);
        }
        Ok(())
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
}

fn cut(e: impl std::fmt::Display) -> Trouble {
    Trouble::Cut(e.to_string())
}

/// The sum of the image, from a list that Canonical signed.
fn signed(list: &Path, signature: &Path, keys: &Path) -> Result<String, Trouble> {
    let [k, s, l] = [keys, signature, list].map(|p| p.to_string_lossy().into_owned());
    let said = run("gpgv", &["--keyring", &k, &s, &l], None, MOMENT).map_err(other)?;
    if !said.ok() {
        return Err(Trouble::False);
    }
    let list = fs::read_to_string(list).map_err(other)?;
    sum_of(&list, IMAGE).ok_or(Trouble::False)
}

fn sum_of(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let (sum, file) = l.split_once(' ')?;
        let is = file.trim_start().trim_start_matches('*') == name;
        (is && sum.len() == 64).then(|| sum.to_owned())
    })
}

/// R14: the same disks, none of them unplugged for a moment, and the chosen one with what it had.
fn still(chosen: &Judged, all: &[Disk], now: &[Judged]) -> bool {
    let known = |d: &Disk| (d.seq, d.serial.clone(), d.size, d.place.clone());
    let mut before: Vec<_> = all.iter().map(known).collect();
    let mut after: Vec<_> = now.iter().map(|j| known(&j.disk)).collect();
    before.sort();
    after.sort();
    let same = now.iter().filter(|j| {
        j.disk.seq == chosen.disk.seq
            && j.disk.mark.is_some()
            && j.disk.mark == chosen.disk.mark
            && j.cannot.is_none()
    });
    chosen.disk.seq > 0 && chosen.cannot.is_none() && before == after && same.count() == 1
}

/// Runs something and says what failed.
fn go(program: &str, args: &[&str], limit: Duration) -> Result<String, Trouble> {
    let said = run(program, args, None, limit).map_err(other)?;
    if said.ok() {
        return Ok(said.stdout);
    }
    let last = said.stderr.trim().lines().last().unwrap_or_default();
    Err(Trouble::Other(format!("{program}: {last}")))
}

/// The chosen disk. The kernel's name (`sda`) is never used.
struct Target {
    path: String,
}

/// The partitions of Ubuntu's image that have something to mount.
struct Parts {
    root: u32,
    boot: Option<u32>,
    efi: u32,
}

impl Target {
    fn part(&self, n: u32) -> String {
        format!("{}-part{n}", self.path)
    }

    /// Lets it be written, also its partitions, which appear read-only each time the table changes. No other disk.
    fn writable(&self) -> Result<(), Trouble> {
        go("udevadm", &["settle", "--timeout=30"], MOMENT)?;
        go("blockdev", &["--setrw", &self.path], MOMENT)?;
        for n in 1..=16 {
            let part = self.part(n);
            if Path::new(&part).exists() {
                go("blockdev", &["--setrw", &part], MOMENT)?;
            }
        }
        Ok(())
    }

    fn parts(&self) -> Result<Parts, Trouble> {
        let ask = [
            "--noheadings",
            "--raw",
            "--output",
            "PARTN,LABEL",
            &self.path,
        ];
        parts(&go("lsblk", &ask, MOMENT)?).ok_or_else(|| other("Ubuntu's image has other parts"))
    }
}

fn parts(list: &str) -> Option<Parts> {
    let of = |label: &str| {
        list.lines().find_map(|l| {
            let (n, name) = l.trim().split_once(' ')?;
            (name == label).then(|| n.parse().ok())?
        })
    };
    Some(Parts {
        root: of("cloudimg-rootfs")?,
        boot: of("BOOT"),
        efi: of("UEFI")?,
    })
}

/// Checks everything again and erases. **From the first `wipefs` there is no way back.**
/// `tick` receives from 0 to 100.
pub fn erase(
    chosen: &Judged,
    all: &[Disk],
    image: &Path,
    tick: &mut dyn FnMut(u8),
) -> Result<(), Trouble> {
    // Until the first `wipefs`, any failure leaves everything as it was.
    let now = computer::look().map_err(|_| Trouble::Changed)?;
    if !still(chosen, all, &now.disks) {
        return Err(Trouble::Changed);
    }
    let disk = Target {
        path: format!("/dev/disk/by-diskseq/{}", chosen.disk.seq),
    };
    let image = image.to_string_lossy().into_owned();
    disk.writable().map_err(|_| Trouble::Changed)?;
    tick(5);
    go("wipefs", &["--all", "--force", &disk.path], MOMENT)?;
    let copy = [
        "convert", "-n", "-f", "qcow2", "-O", "raw", "-t", "none", "-T", "none", &image, &disk.path,
    ];
    go("qemu-img", &copy, LONG)?;
    tick(70);
    // Its table is of a smaller disk, and every copy of the image has the same numbers: two of them in one
    // computer would be confused when it starts.
    go(
        "sgdisk",
        &["--move-second-header", "--randomize-guids", &disk.path],
        MOMENT,
    )?;
    go("partprobe", &[&disk.path], MOMENT)?;
    disk.writable()?;
    let p = disk.parts()?;
    let n = p.root.to_string();
    go(
        "sgdisk",
        &["--change-name", &format!("{n}:{HALF}"), &disk.path],
        MOMENT,
    )?;
    let grow = ["--partno", &n, "--force", "--no-reread", &disk.path];
    let said = run("sfdisk", &grow, Some(", +\n"), MOMENT).map_err(other)?;
    if !said.ok() {
        return Err(Trouble::Other(format!("sfdisk: {}", said.stderr.trim())));
    }
    go("partprobe", &[&disk.path], MOMENT)?;
    disk.writable()?;
    tick(80);
    let root = disk.part(p.root);
    // 1 is that it repaired something, which is not a failure.
    let check = run("e2fsck", &["-f", "-y", &root], None, LONG).map_err(other)?;
    if check.status > 1 {
        return Err(Trouble::Other(format!("e2fsck: {}", check.stderr.trim())));
    }
    go("resize2fs", &[&root], LONG)?;
    for part in [Some(p.root), p.boot].into_iter().flatten() {
        let part = disk.part(part);
        let check = run("e2fsck", &["-f", "-y", &part], None, LONG).map_err(other)?;
        if check.status > 1 {
            return Err(Trouble::Other(format!("e2fsck: {}", check.stderr.trim())));
        }
        go("tune2fs", &["-U", "random", &part], MOMENT)?;
    }
    let new: String = fs::read_to_string("/proc/sys/kernel/random/uuid").map_err(other)?;
    let new = new[..8].to_uppercase();
    go("fatlabel", &["-i", &disk.part(p.efi), &new], MOMENT)?;
    // What the system remembers of these partitions is what Ubuntu would write down to start.
    let real = fs::canonicalize(&disk.path).map_err(other)?;
    let real = real.file_name().unwrap_or_default().to_string_lossy().into_owned();
    go("udevadm", &["trigger", "--settle", "--action=change", "--subsystem-match=block", &format!("--parent-match=/sys/class/block/{real}")], MOMENT)?;
    disk.writable()?;
    let _ = fs::remove_file(&image);
    tick(100);
    Ok(())
}

/// What is done inside the new Ubuntu. `$1` is the disk, and it says how it goes as `percent:N`.
const INSIDE: &str = include_str!("install-inside.sh");

/// The drivers, how it starts and Odiseus, on the disk that `erase` left. It can be repeated.
pub fn finish(chosen: &Judged, tick: &mut dyn FnMut(u8)) -> Result<(), Trouble> {
    let disk = Target {
        path: format!("/dev/disk/by-diskseq/{}", chosen.disk.seq),
    };
    let done = inside(&disk, tick);
    // Whatever happened, nothing stays open on it.
    let _ = run("sync", &[], None, LONG);
    let closed = go("umount", &["--recursive", ON], LONG);
    done?;
    closed?;
    let p = disk.parts()?;
    let whole = format!("{}:{WHOLE}", p.root);
    go("sgdisk", &["--change-name", &whole, &disk.path], MOMENT)?;
    if Path::new("/sys/firmware/efi/efivars").exists() {
        // Without it, a computer with another system in another disk could go on starting that one. Some
        // computers do not let it be written; they start the disk anyway if it is the only one.
        let _ = starts_first(&disk, p.efi);
    }
    go("sync", &[], LONG)?;
    tick(100);
    Ok(())
}

fn inside(disk: &Target, tick: &mut dyn FnMut(u8)) -> Result<(), Trouble> {
    let p = disk.parts()?;
    if run("findmnt", &[ON], None, MOMENT).is_ok_and(|o| o.ok()) {
        go("umount", &["--recursive", ON], LONG)?;
    }
    go("mount", &[&disk.part(p.root), ON], MOMENT)?;
    if let Some(boot) = p.boot {
        go("mount", &[&disk.part(boot), &format!("{ON}/boot")], MOMENT)?;
    }
    let efi = format!("{ON}/boot/efi");
    fs::create_dir_all(&efi).map_err(other)?;
    go("mount", &[&disk.part(p.efi), &efi], MOMENT)?;
    for dir in ["dev", "proc", "sys", "run"] {
        let to = format!("{ON}/{dir}");
        go(
            "mount",
            &["--rbind", "--make-rslave", &format!("/{dir}"), &to],
            MOMENT,
        )?;
    }
    fs::copy("/proc/self/exe", format!("{ON}/usr/local/bin/odiseus")).map_err(other)?;
    let log = File::create(format!("{HERE}/log")).map_err(other)?;
    let mut child = Command::new("chroot")
        .args([ON, "sh", "-c", INSIDE, "inside", &disk.path])
        .env("LC_ALL", "C.UTF-8")
        .env(
            "PATH",
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(other)?;
    let mut last = String::new();
    for line in BufReader::new(child.stdout.take().expect("piped")).split(b'\n') {
        let line = String::from_utf8_lossy(&line.map_err(other)?).into_owned();
        if let Some(n) = percent(&line) {
            tick(n);
        } else if let Some(step) = line.strip_prefix("step:") {
            last = step.to_owned();
        }
    }
    if child.wait().map_err(other)?.success() {
        return Ok(());
    }
    let log = fs::read(format!("{HERE}/log")).unwrap_or_default();
    let log = String::from_utf8_lossy(&log).into_owned();
    let why = format!("{last}: {}", log.trim().lines().last().unwrap_or_default());
    // The only step that needs internet.
    Err(if last == "drivers" {
        Trouble::Cut(why)
    } else {
        Trouble::Other(why)
    })
}

/// What apt says of itself: half of it is to download, and half to install.
fn percent(line: &str) -> Option<u8> {
    let mut parts = line.split(':');
    let (what, _, n) = (parts.next()?, parts.next()?, parts.next()?);
    let n = n.trim().parse::<f32>().ok()?.clamp(0.0, 100.0);
    match what {
        "dlstatus" => Some((n * 0.45) as u8),
        "pmstatus" => Some((45.0 + n * 0.45) as u8),
        _ => None,
    }
}

/// Puts the new disk the first in the list of the computer. The other entries stay.
fn starts_first(disk: &Target, efi: u32) -> Result<(), Trouble> {
    for line in go("efibootmgr", &[], MOMENT)?.lines() {
        if let Some(n) = old_entry(line) {
            go("efibootmgr", &["--bootnum", n, "--delete-bootnum"], MOMENT)?;
        }
    }
    let real = fs::canonicalize(&disk.path).map_err(other)?;
    let (real, efi) = (real.to_string_lossy().into_owned(), efi.to_string());
    let add = [
        "--create",
        "--disk",
        &real,
        "--part",
        &efi,
        "--label",
        "Odiseus",
        "--loader",
        r"\EFI\BOOT\BOOTX64.EFI",
    ];
    go("efibootmgr", &add, MOMENT).map(|_| ())
}

/// The number of an entry of ours from another time: `Boot0003* Odiseus HD(...)`.
fn old_entry(line: &str) -> Option<&str> {
    let (n, name) = line.strip_prefix("Boot")?.split_at_checked(4)?;
    let name = name.trim_start_matches('*').trim_start();
    let ours = name.split(['\t', ' ']).next() == Some("Odiseus");
    (ours && n.chars().all(|c| c.is_ascii_hexdigit())).then_some(n)
}

/// The place of the stick in the list of the kernel, which goes away when it is taken out.
pub fn where_the_stick_is() -> Option<PathBuf> {
    let line = fs::read_to_string("/proc/cmdline").ok()?;
    let part = fs::canonicalize(computer::asked_for(&line)?).ok()?;
    Some(Path::new("/sys/class/block").join(part.file_name()?))
}

/// Everything this program can still need stays in memory: the stick is about to be taken out.
pub fn stay_in_memory() {
    use rustix::mm::{MlockAllFlags, mlockall};
    let _ = mlockall(MlockAllFlags::CURRENT | MlockAllFlags::FUTURE);
}

pub fn restart() {
    // Not with a program, because it could be on the stick that is no longer there.
    rustix::fs::sync();
    if let Err(e) = rustix::system::reboot(rustix::system::RebootCommand::Restart) {
        eprintln!("it cannot restart: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn disk(seq: u64, serial: &str) -> Disk {
        Disk {
            seq,
            serial: serial.into(),
            size: 240_000_000_000,
            place: format!("port-{serial}"),
            mark: Some("abc".into()),
            ..Disk::default()
        }
    }

    fn judged(disks: &[Disk]) -> Vec<Judged> {
        computer::judge(disks.to_vec(), Some("STICK1")).0
    }

    #[test]
    fn only_the_same_disks_untouched_can_be_erased() {
        let all = [disk(5, "AAAA1"), disk(6, "BBBB2")];
        let chosen = judged(&all).remove(0);
        assert!(still(&chosen, &all, &judged(&all)));
        // Listed in another order it is still the same.
        assert!(still(
            &chosen,
            &all,
            &judged(&[all[1].clone(), all[0].clone()])
        ));
        type Change = fn(&mut Vec<Disk>);
        let changes: [Change; 9] = [
            |d| d[0].seq = 9,
            |d| d[1].seq = 9,
            |d| d[0].serial = "CCCC3".into(),
            |d| d[0].size += 1,
            |d| d[0].place = "other".into(),
            |d| d[0].mark = Some("other".into()),
            |d| d[0].mark = None,
            |d| drop(d.pop()),
            |d| d.push(disk(7, "DDDD4")),
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut now = all.to_vec();
            change(&mut now);
            assert!(!still(&chosen, &all, &judged(&now)), "change {i}");
        }
        // Without its marks, two unknowns are not the same.
        let mut blind = all.to_vec();
        blind[0].mark = None;
        assert!(!still(&judged(&blind)[0], &blind, &judged(&blind)));
        let none = [disk(0, "AAAA1")];
        assert!(!still(&judged(&none)[0], &none, &judged(&none)));
    }

    #[test]
    fn what_other_programs_say() {
        let sum = "a".repeat(64);
        let list = format!("{} *other.img\n{sum} *{IMAGE}\n", "b".repeat(64));
        assert_eq!(sum_of(&list, IMAGE), Some(sum));
        assert_eq!(sum_of(&format!("short *{IMAGE}"), IMAGE), None);
        assert_eq!(
            sum_of(&format!("{} *x{IMAGE}", "a".repeat(64)), IMAGE),
            None
        );
        let p = parts("\n1 cloudimg-rootfs\n13 BOOT\n14 \n15 UEFI\n").unwrap();
        assert_eq!((p.root, p.boot, p.efi), (1, Some(13), 15));
        assert!(parts("1 other\n15 UEFI").is_none());
        assert_eq!(percent("dlstatus:1:50.0:Retrieving"), Some(22));
        assert_eq!(percent("pmstatus:linux:100.0:Installing"), Some(90));
        assert_eq!(percent("Get:1 http://archive"), None);
        assert_eq!(old_entry("Boot0003* Odiseus\tHD(15,GPT)"), Some("0003"));
        for not_ours in [
            "Boot0001* Windows Boot Manager\tHD(1)",
            "BootOrder: 0003",
            "BootCurrent: 0003",
        ] {
            assert_eq!(old_entry(not_ours), None);
        }
    }

    /// Answers each connection with the next text, and says what was asked.
    fn server(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let answer = |a: String| {
                let (mut c, _) = l.accept().unwrap();
                let mut lines = BufReader::new(c.try_clone().unwrap()).lines();
                let head: Vec<String> = lines
                    .by_ref()
                    .map(Result::unwrap)
                    .take_while(|l| !l.is_empty())
                    .collect();
                c.write_all(a.as_bytes()).unwrap();
                head.join("\n").to_lowercase()
            };
            answers.into_iter().map(answer).collect()
        });
        (url, asked)
    }

    #[test]
    fn a_download_that_is_cut_goes_on_and_has_to_be_the_signed_one() {
        let t = tempfile::tempdir().unwrap();
        let hello = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        for (wanted, right) in [(hello.to_owned(), true), ("0".repeat(64), false)] {
            let (url, asked) = server(vec![
                "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhel".into(),
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nConnection: close\r\n\r\nlo"
                    .into(),
            ]);
            File::create(t.path().join("image")).unwrap();
            let mut d = Download {
                wanted: Some(wanted),
                ..Download::default()
            };
            let mut try_it = || d.get(&url, t.path(), Path::new("/none"), &mut |_| ());
            assert!(matches!(try_it(), Err(Trouble::Cut(_))));
            let end = try_it();
            assert!(asked.join().unwrap()[1].contains("range: bytes=3-"));
            if right {
                assert_eq!(fs::read_to_string(end.unwrap()).unwrap(), "hello");
            } else {
                assert_eq!(end, Err(Trouble::False));
                assert!(!t.path().join("image").exists());
            }
        }
    }

    /// In the lab: `cargo test -- --ignored signature`, with the real list of Canonical.
    #[test]
    #[ignore = "needs internet, gpgv and ubuntu-cloudimage-keyring"]
    fn only_the_signature_of_canonical_is_good() {
        let t = tempfile::tempdir().unwrap();
        let (list, signature) = (t.path().join("l"), t.path().join("s"));
        for (name, to) in [("SHA256SUMS", &list), ("SHA256SUMS.gpg", &signature)] {
            let mut body = agent()
                .get(&format!("{FROM}/{name}"))
                .call()
                .unwrap()
                .into_reader();
            std::io::copy(&mut body, &mut File::create(to).unwrap()).unwrap();
        }
        let ubuntu = Path::new("/usr/share/keyrings/ubuntu-cloudimage-keyring.gpg");
        assert!(signed(&list, &signature, ubuntu).is_ok());
        let others = Path::new("/usr/share/keyrings/ubuntu-archive-keyring.gpg");
        assert_eq!(signed(&list, &signature, others), Err(Trouble::False));
        let changed = fs::read_to_string(&list).unwrap().replacen('a', "b", 1);
        fs::write(&list, changed).unwrap();
        assert_eq!(signed(&list, &signature, ubuntu), Err(Trouble::False));
    }
}
