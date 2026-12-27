//! What the installer on the stick sees of a computer and its disks (docs/specs/usb-install.md, R5 to R14).
//!
//! **Nothing here writes.** Disks are opened only to read, and never mounted. What is seen (`Seen`, `Disk`)
//! is kept apart from what is thought of it (`judge`), so that the rules can be tested without disks.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::system::{Output, run};
use crate::{install, preflight};

const LIMIT: Duration = Duration::from_secs(20);
/// Ubuntu, the apps and some room. A disk sold as 32 GB can have a little less.
const SMALLEST: u64 = 31_000_000_000;
const MIB: u64 = 1 << 20;
/// Some 20 seconds in a slow disk that is blank; with something, it ends at once.
const PLACES: u64 = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Seen {
    pub computer: Computer,
    pub disks: Vec<Judged>,
    /// The place in `disks` of the one that comes already chosen.
    pub suggested: Option<usize>,
    /// Several are as good, so none is suggested.
    pub tie: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Computer {
    /// In MB, and the size it was sold with, in GB.
    pub memory: u64,
    pub sold_as: u64,
    /// x86-64-v2, for finding faces in the photos.
    pub finds_faces: bool,
    pub uefi: bool,
    pub cable: Cable,
    /// Disks that a mode of the computer (Intel's RAID) keeps out of sight.
    pub hidden_disks: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cable {
    /// There is no card for a cable, or this system does not know it.
    #[default]
    NoCard,
    Unplugged,
    Plugged,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Disk {
    /// Of this start only (`sda`): never what a disk is followed by.
    pub name: String,
    pub model: String,
    pub serial: String,
    pub size: u64,
    /// The number the kernel gave it when it was plugged in, and gives to no other.
    pub seq: u64,
    /// The connector.
    pub place: String,
    /// By USB, or a card.
    pub outside: bool,
    pub fast: bool,
    /// What it says of itself, if it does.
    pub healthy: Option<bool>,
    pub parts: Vec<Part>,
    /// Belongs to a group of disks, or something is using it.
    pub group: bool,
    /// Odiseus was put in it before.
    pub ours: Option<Ours>,
    /// Its sectors are of another size, and Ubuntu's image does not start in it.
    pub unsuited: bool,
    pub blank: Blank,
    /// SHA-256 of its start and its end, to know that it is still the same one. Two disks without it
    /// are never the same.
    pub mark: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ours {
    /// The installation did not end.
    Half,
    Whole,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blank {
    Proved,
    No,
    #[default]
    CannotTell,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub kind: Kind,
    pub size: u64,
    pub used: Option<u64>,
    /// It was not closed well, so there can be more than `used`.
    pub at_least: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Windows,
    Linux,
    Files,
    /// Encrypted: what it has cannot be known.
    Locked,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Judged {
    #[serde(flatten)]
    pub disk: Disk,
    /// Why it cannot be chosen.
    pub cannot: Option<Cannot>,
    /// Why it is better not to choose it, the most serious first.
    pub against: Vec<Against>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cannot {
    /// It is not known which one is the stick, so it could be any.
    StickNotFound,
    NoSerial,
    SameSerial,
    Group,
    TooSmall,
    Unsuited,
    /// Its start or its end cannot be read, so it could not be known again.
    Unreadable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Against {
    Failing,
    HasThings,
    Locked,
    CannotTell,
    Outside,
}

/// The rules R10 to R12. `stick` is the serial of the stick, or `None` when it is not known which one it is.
pub fn judge(disks: Vec<Disk>, stick: Option<&str>) -> (Vec<Judged>, Option<usize>, bool) {
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(s) = stick {
        times.insert(s.to_owned(), 1);
    }
    for d in &disks {
        *times.entry(d.serial.clone()).or_default() += 1;
    }
    let all: Vec<Judged> = disks
        .into_iter()
        .map(|disk| {
            let cannot = if stick.is_none() {
                Some(Cannot::StickNotFound)
            } else if filler(&disk.serial) {
                Some(Cannot::NoSerial)
            } else if times[&disk.serial] > 1 {
                Some(Cannot::SameSerial)
            } else if disk.group {
                Some(Cannot::Group)
            } else if disk.size < SMALLEST {
                Some(Cannot::TooSmall)
            } else if disk.unsuited {
                Some(Cannot::Unsuited)
            } else if disk.mark.is_none() || disk.seq == 0 {
                Some(Cannot::Unreadable)
            } else {
                None
            };
            let locked = disk.parts.iter().any(|p| p.kind == Kind::Locked);
            let mut against = Vec::new();
            for (yes, why) in [
                (disk.healthy == Some(false), Against::Failing),
                (!disk.parts.is_empty(), Against::HasThings),
                (locked, Against::Locked),
                (
                    disk.parts.is_empty() && disk.blank != Blank::Proved,
                    Against::CannotTell,
                ),
                (disk.outside, Against::Outside),
            ] {
                if yes {
                    against.push(why);
                }
            }
            Judged {
                disk,
                cannot,
                against,
            }
        })
        .collect();
    // `Proved` is asked for again here: nothing else may let a disk come chosen.
    let mut good: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let j = &all[i];
            j.cannot.is_none() && j.against.is_empty() && j.disk.blank == Blank::Proved
        })
        .collect();
    if good.iter().any(|&i| all[i].disk.fast) {
        good.retain(|&i| all[i].disk.fast);
    }
    match good[..] {
        [one] => (all, Some(one), false),
        _ => (all, None, good.len() > 1),
    }
}

/// Some adapters give no serial, or one that they all share.
fn filler(serial: &str) -> bool {
    let known: Vec<char> = serial.chars().filter(char::is_ascii_alphanumeric).collect();
    known.len() < 4 || known.iter().all(|c| *c == known[0]) || "0123456789ABCDEF".contains(serial)
}

/// Looks at everything. It takes some seconds.
pub fn look() -> Result<Seen, String> {
    let stick = stick();
    let listed = said(run("lsblk", &LSBLK, None, LIMIT), "lsblk")?;
    let mut disks = Vec::new();
    for d in blocks(&listed)? {
        if d.is_disk() && Some(&d.kname) != stick.as_ref() {
            disks.push(read(&d));
        }
    }
    let its_serial = stick.as_ref().map(|s| {
        let listed = blocks(&listed).unwrap_or_default();
        let serial = listed.iter().find(|b| b.kname == *s);
        serial.map(serial_of).unwrap_or_default()
    });
    let (disks, suggested, tie) = judge(disks, its_serial.as_deref());
    Ok(Seen {
        computer: computer(Path::new("/")),
        disks,
        suggested,
        tie,
    })
}

const LSBLK: [&str; 5] = [
    "--json",
    "--bytes",
    "--tree",
    "--output",
    "KNAME,TYPE,SIZE,TRAN,ROTA,RM,MODEL,SERIAL,FSTYPE,PARTTYPE,PARTLABEL,LOG-SEC",
];

#[derive(Debug, Deserialize)]
struct Block {
    kname: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
    tran: Option<String>,
    #[serde(default)]
    rota: bool,
    #[serde(default)]
    rm: bool,
    model: Option<String>,
    serial: Option<String>,
    fstype: Option<String>,
    parttype: Option<String>,
    partlabel: Option<String>,
    #[serde(rename = "log-sec")]
    sector: Option<u64>,
    #[serde(default)]
    children: Vec<Block>,
}

impl Block {
    /// A real one, with something in it: not memory, nor an empty reader of cards, nor the parts an
    /// eMMC keeps for starting.
    fn is_disk(&self) -> bool {
        let n = &self.kname;
        let ours = ["zram", "ram", "loop", "nbd", "fd", "md", "dm-", "sr"];
        self.kind == "disk"
            && self.size.unwrap_or(0) > 0
            && !ours.iter().any(|p| n.starts_with(p))
            && !(n.starts_with("mmcblk") && (n.contains("boot") || n.contains("rpmb")))
    }
}

fn blocks(json: &str) -> Result<Vec<Block>, String> {
    #[derive(Deserialize)]
    struct All {
        blockdevices: Vec<Block>,
    }
    serde_json::from_str::<All>(json)
        .map(|a| a.blockdevices)
        .map_err(|e| format!("the list of disks cannot be read: {e}"))
}

fn said(r: Result<Output, crate::system::RunError>, what: &str) -> Result<String, String> {
    match r {
        Ok(o) if o.ok() => Ok(o.stdout),
        Ok(o) => Err(format!("{what} failed: {}", o.stderr.trim())),
        Err(e) => Err(e.to_string()),
    }
}

/// The disk this system started from: the one that is mounted has to be the one asked for at the start.
fn stick() -> Option<String> {
    let line = std::fs::read_to_string("/proc/cmdline").ok()?;
    let asked = std::fs::canonicalize(asked_for(&line)?).ok()?;
    let find = ["--noheadings", "--output", "SOURCE", "/run/live/medium"];
    let part = said(run("findmnt", &find, None, LIMIT), "findmnt").ok()?;
    if std::fs::canonicalize(part.trim()).ok()? != asked {
        return None;
    }
    let whole = [
        "--noheadings",
        "--nodeps",
        "--output",
        "PKNAME",
        part.trim(),
    ];
    let disk = said(run("lsblk", &whole, None, LIMIT), "lsblk").ok()?;
    Some(disk.trim().to_owned()).filter(|d| !d.is_empty())
}

pub(crate) fn asked_for(cmdline: &str) -> Option<&str> {
    let mut all = cmdline.split_whitespace();
    all.find_map(|w| w.strip_prefix("live-media="))
        .filter(|p| p.starts_with("/dev/disk/by-uuid/"))
}

/// What udev knows of a disk.
struct Named(String);

impl Named {
    fn new(kname: &str) -> Self {
        let dev = format!("/dev/{kname}");
        let ask = ["info", "-q", "property", "-n", &dev];
        Self(said(run("udevadm", &ask, None, LIMIT), "udevadm").unwrap_or_default())
    }

    fn of(&self, key: &str) -> String {
        let mut lines = self.0.lines();
        let value = lines.find_map(|l| l.strip_prefix(key)?.strip_prefix('='));
        value.unwrap_or_default().trim().to_owned()
    }
}

fn serial_of(b: &Block) -> String {
    let short = Named::new(&b.kname).of("ID_SERIAL_SHORT");
    if short.is_empty() {
        b.serial.as_deref().unwrap_or_default().trim().to_owned()
    } else {
        short
    }
}

/// In a slot that things are plugged into and taken out of, such as Thunderbolt: some part of the way to it says so.
fn pluggable(way: &Path) -> bool {
    way.ancestors().any(|p| {
        std::fs::read_to_string(p.join("removable")).is_ok_and(|t| t.trim() == "removable")
    })
}

fn read(b: &Block) -> Disk {
    let dev = format!("/dev/{}", b.kname);
    let named = Named::new(&b.kname);
    let of = |key: &str| named.of(key);
    let way = std::fs::canonicalize(format!("/sys/block/{}", b.kname)).unwrap_or_default();
    let text = |s: &Option<String>| s.as_deref().unwrap_or_default().trim().to_owned();
    let card = std::fs::read_to_string(format!("/sys/block/{}/device/type", b.kname))
        .is_ok_and(|t| t.trim() == "SD");
    let size = b.size.unwrap_or(0);
    let signs = signs(&dev);
    let (zeros, mark) = match File::open(&dev) {
        Ok(f) => (only_zeros(&f, size), mark(&f, size)),
        Err(_) => (None, None),
    };
    Disk {
        name: b.kname.clone(),
        model: text(&b.model),
        serial: serial_of(b),
        size,
        seq: std::fs::read_to_string(format!("/sys/block/{}/diskseq", b.kname))
            .ok()
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0),
        place: of("ID_PATH"),
        outside: b.rm
            || b.tran.as_deref() == Some("usb")
            || of("ID_BUS") == "usb"
            || card
            || pluggable(&way),
        fast: !b.rota,
        healthy: health(&dev),
        group: in_group(b),
        ours: ours(b),
        unsuited: b.sector != Some(512),
        blank: blank(b.children.is_empty(), signs.as_deref(), zeros),
        parts: parts(b),
        mark,
    }
}

fn ours(b: &Block) -> Option<Ours> {
    b.children
        .iter()
        .find_map(|p| match p.partlabel.as_deref() {
            Some(install::WHOLE) => Some(Ours::Whole),
            Some(install::HALF) => Some(Ours::Half),
            _ => None,
        })
}

/// Every known mark on the disk itself, or `None` if it could not be looked at.
fn signs(dev: &str) -> Option<Vec<String>> {
    // Only the kinds: a strange name of a disk could make the answer unreadable.
    let ask = ["--no-act", "--noheadings", "--output", "TYPE", dev];
    let kinds = said(run("wipefs", &ask, None, LIMIT), "wipefs").ok()?;
    let kinds = kinds.lines().map(str::trim).filter(|l| !l.is_empty());
    Some(kinds.map(str::to_owned).collect())
}

/// R10: it has to be proved.
fn blank(no_parts: bool, signs: Option<&[String]>, zeros: Option<bool>) -> Blank {
    match (no_parts, signs, zeros) {
        (true, Some([]), Some(true)) => Blank::Proved,
        (false, _, _) | (_, Some([_, ..]), _) => Blank::No,
        _ => Blank::CannotTell,
    }
}

/// Its start, its end and `PLACES` between them. Less than what there is from one place to the next (120 MB
/// in a disk of 240 GB) could be missed. `None` if something cannot be read.
fn only_zeros(f: &File, size: u64) -> Option<bool> {
    let mut places = vec![(0, 4 * MIB), (size.saturating_sub(4 * MIB), 4 * MIB)];
    places.extend((1..=PLACES).map(|i| (size / (PLACES + 2) * i / 4096 * 4096, 64 << 10)));
    let mut buf = Vec::new();
    for (at, n) in places {
        buf.resize(n.min(size - at) as usize, 1);
        f.read_exact_at(&mut buf, at).ok()?;
        if buf.iter().any(|b| *b != 0) {
            return Some(false);
        }
    }
    Some(true)
}

fn mark(f: &File, size: u64) -> Option<String> {
    let n = MIB.min(size);
    let mut buf = vec![0; n as usize];
    let mut sum = Sha256::new();
    for at in [0, size - n] {
        f.read_exact_at(&mut buf, at).ok()?;
        sum.update(&buf);
    }
    Some(sum.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn health(dev: &str) -> Option<bool> {
    // Its exit code tells other things too, so only what it says is looked at.
    let said = run("smartctl", &["--json", "--health", dev], None, LIMIT).ok()?;
    healthy(&said.stdout)
}

fn healthy(json: &str) -> Option<bool> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v["smart_status"]["passed"].as_bool()
}

const GROUPS: [&str; 4] = [
    // LDM, of Windows's dynamic disks: its data, and its list.
    "af9b60a0-1431-4f62-bc68-3311714a69ad",
    "5808c8aa-7e8f-42e0-85d2-e1e90434cfb3",
    // Storage Spaces.
    "e75caf8f-f680-4cee-afa3-b001e56efc2d",
    // The same dynamic disks, in the old table.
    "0x42",
];

/// Part of a RAID, LVM, ZFS or Windows's own groups; or something is using it.
fn in_group(b: &Block) -> bool {
    let kind = b.fstype.as_deref().unwrap_or_default();
    kind.ends_with("_member")
        || matches!(kind, "bcache" | "bcachefs" | "ceph_bluestore" | "drbd")
        || (kind == "btrfs" && !alone(Path::new(&format!("/dev/{}", b.kname))))
        || GROUPS.contains(
            &b.parttype
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
                .as_str(),
        )
        || !matches!(b.kind.as_str(), "disk" | "part")
        || b.children.iter().any(in_group)
}

/// A btrfs that is only on this disk. If it cannot be known, it is not.
fn alone(dev: &Path) -> bool {
    let mut top = [0; 0x90];
    let read = File::open(dev).and_then(|f| f.read_exact_at(&mut top, 0x10000));
    read.is_ok() && top[0x40..0x48] == *b"_BHRfS_M" && top[0x88..0x90] == 1u64.to_le_bytes()
}

/// Parts for starting, that nobody keeps things in.
const OF_THE_SYSTEM: [&str; 4] = [
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    "21686148-6449-6e6f-744e-656564454649",
];

fn parts(b: &Block) -> Vec<Part> {
    let mut found = Vec::new();
    let itself = std::iter::once(b).filter(|b| b.fstype.is_some() && b.children.is_empty());
    for p in b.children.iter().chain(itself) {
        let kind = p.parttype.as_deref().unwrap_or_default().to_lowercase();
        if OF_THE_SYSTEM.contains(&kind.as_str()) || kind == "0x5" || kind == "0xf" {
            continue;
        }
        let dev = format!("/dev/{}", p.kname);
        let (kind, used, at_least) = match p.fstype.as_deref().unwrap_or_default() {
            "ntfs" => ntfs(&dev),
            "ext2" | "ext3" | "ext4" => {
                let said = said(run("dumpe2fs", &["-h", &dev], None, LIMIT), "dumpe2fs");
                let (used, at_least) = said.map(|t| ext(&t)).unwrap_or_default();
                (Kind::Linux, used, at_least)
            }
            "xfs" | "btrfs" | "f2fs" | "swap" => (Kind::Linux, None, false),
            "vfat" | "exfat" | "hfs" | "hfsplus" | "apfs" => (Kind::Files, None, false),
            "BitLocker" | "crypto_LUKS" => (Kind::Locked, None, false),
            _ => (Kind::Unknown, None, false),
        };
        found.push(Part {
            kind,
            size: p.size.unwrap_or(0),
            used,
            at_least,
        });
    }
    found
}

/// Without `--force` it refuses one that was not closed well, and that is how it is known. Windows can be
/// asleep instead of off, which is not seen from here, so its number is always "at least".
fn ntfs(dev: &str) -> (Kind, Option<u64>, bool) {
    let ask = |args: &[&str]| said(run("ntfsinfo", args, None, LIMIT), "ntfsinfo").ok();
    let clean = ask(&["--mft", dev]);
    let at_least = clean.is_none();
    let used = clean
        .or_else(|| ask(&["--force", "--mft", dev]))
        .and_then(|t| ntfs_used(&t));
    let top = said(run("ntfsls", &["--force", dev], None, LIMIT), "ntfsls").unwrap_or_default();
    let windows = top
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("windows"));
    let kind = if windows { Kind::Windows } else { Kind::Files };
    (kind, used, used.is_some() && (at_least || windows))
}

/// The number after `key:`.
fn number(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(key)?.trim_start().strip_prefix(':')?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

fn ntfs_used(text: &str) -> Option<u64> {
    let all = number(text, "Volume Size in Clusters")?;
    let free = number(text, "Free Clusters")?;
    all.checked_sub(free)?
        .checked_mul(number(text, "Cluster Size")?)
}

fn ext(text: &str) -> (Option<u64>, bool) {
    let used = || {
        let all = number(text, "Block count")?;
        let free = number(text, "Free blocks")?;
        all.checked_sub(free)?
            .checked_mul(number(text, "Block size")?)
    };
    let clean = text
        .lines()
        .filter_map(|l| l.strip_prefix("Filesystem state:"))
        .any(|state| state.trim() == "clean");
    (used(), !clean || text.contains("needs_recovery"))
}

fn computer(root: &Path) -> Computer {
    let text = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let memory = preflight::memory();
    Computer {
        memory,
        sold_as: preflight::sold_as(memory),
        finds_faces: finds_faces(&text("proc/cpuinfo")),
        uefi: root.join("sys/firmware/efi").exists(),
        cable: cable(&root.join("sys/class/net")),
        hidden_disks: hidden_disks(&root.join("sys/bus/pci/drivers/ahci")),
    }
}

fn finds_faces(cpuinfo: &str) -> bool {
    let flags = cpuinfo
        .lines()
        .find_map(|l| l.strip_prefix("flags")?.split_once(':'))
        .map(|(_, f)| f.split_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    ["cx16", "lahf_lm", "popcnt", "ssse3", "sse4_1", "sse4_2"]
        .iter()
        .all(|f| flags.contains(f))
}

/// Of the real cards that are not wifi, the best news.
fn cable(net: &Path) -> Cable {
    let mut best = Cable::NoCard;
    for card in std::fs::read_dir(net).into_iter().flatten().flatten() {
        let p = card.path();
        let is = |f: &str, v: &str| std::fs::read_to_string(p.join(f)).is_ok_and(|t| t.trim() == v);
        if !p.join("device").exists() || p.join("wireless").exists() || !is("type", "1") {
            continue;
        }
        if is("carrier", "1") {
            return Cable::Plugged;
        }
        best = Cable::Unplugged;
    }
    best
}

/// The driver counts the disks that Intel's RAID mode keeps for itself.
fn hidden_disks(ahci: &Path) -> bool {
    std::fs::read_dir(ahci)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| std::fs::read_to_string(d.path().join("remapped_nvme")).ok())
        .any(|n| n.trim().parse::<u32>().is_ok_and(|n| n > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(serial: &str) -> Disk {
        Disk {
            serial: serial.into(),
            size: 240_000_000_000,
            fast: true,
            blank: Blank::Proved,
            seq: 1,
            mark: Some("abc".into()),
            ..Disk::default()
        }
    }

    fn part(kind: Kind) -> Part {
        Part {
            kind,
            size: 1,
            used: None,
            at_least: false,
        }
    }

    #[test]
    fn only_a_blank_and_healthy_disk_inside_comes_chosen() {
        let (all, chosen, _) = judge(vec![disk("AB12")], Some("STICK1"));
        assert_eq!((chosen, all[0].cannot), (Some(0), None));
        type Change = fn(&mut Disk);
        let bad: [(Change, Against); 5] = [
            (|d| d.healthy = Some(false), Against::Failing),
            (
                |d| {
                    d.blank = Blank::No;
                    d.parts = vec![part(Kind::Windows)];
                },
                Against::HasThings,
            ),
            (|d| d.blank = Blank::CannotTell, Against::CannotTell),
            // A table with nothing in it.
            (|d| d.blank = Blank::No, Against::CannotTell),
            (|d| d.outside = true, Against::Outside),
        ];
        for (change, why) in bad {
            let mut d = disk("AB12");
            change(&mut d);
            let (all, chosen, tie) = judge(vec![d], Some("STICK1"));
            assert_eq!((chosen, tie), (None, false), "{why:?}, even alone");
            assert_eq!(all[0].against, [why]);
            assert_eq!(all[0].cannot, None, "one can still choose it");
        }
    }

    #[test]
    fn what_could_be_confused_cannot_be_chosen() {
        let why = |disks, stick: bool| {
            let (all, chosen, _) = judge(disks, stick.then_some("STICK1"));
            assert_eq!(chosen, None);
            all[0].cannot
        };
        assert_eq!(why(vec![disk("AB12")], false), Some(Cannot::StickNotFound));
        for s in ["", "0000000000", "0123456789ABCDEF", "-", "A1"] {
            assert_eq!(why(vec![disk(s)], true), Some(Cannot::NoSerial), "{s}");
        }
        let two = vec![disk("AB12"), disk("AB12")];
        assert_eq!(why(two, true), Some(Cannot::SameSerial));
        let like_the_stick = vec![disk("STICK1")];
        assert_eq!(why(like_the_stick, true), Some(Cannot::SameSerial));
        let mut d = disk("AB12");
        d.group = true;
        assert_eq!(why(vec![d.clone()], true), Some(Cannot::Group));
        d.group = false;
        d.size = 16_000_000_000;
        assert_eq!(why(vec![d], true), Some(Cannot::TooSmall));
    }

    #[test]
    fn the_fast_one_wins_and_a_tie_chooses_none() {
        let mut slow = disk("SLOW1");
        slow.fast = false;
        let (_, chosen, tie) = judge(vec![slow.clone(), disk("FAST1")], Some("STICK1"));
        assert_eq!((chosen, tie), (Some(1), false));
        let (_, chosen, tie) = judge(vec![slow, disk("FAST1"), disk("FAST2")], Some("STICK1"));
        assert_eq!((chosen, tie), (None, true));
        assert_eq!(judge(vec![], Some("STICK1")).1, None);
    }

    #[test]
    fn blank_has_to_be_proved() {
        let none: &[String] = &[];
        let gpt = ["gpt".to_owned()];
        assert_eq!(blank(true, Some(none), Some(true)), Blank::Proved);
        assert_eq!(blank(true, Some(none), Some(false)), Blank::CannotTell);
        assert_eq!(blank(true, Some(none), None), Blank::CannotTell);
        assert_eq!(blank(true, None, Some(true)), Blank::CannotTell);
        assert_eq!(blank(true, Some(&gpt), Some(true)), Blank::No);
        assert_eq!(blank(false, Some(none), Some(true)), Blank::No);
    }

    #[test]
    fn zeros_are_looked_for_all_over_the_disk() {
        let f = tempfile::tempfile().unwrap();
        let size = 600 * MIB;
        f.set_len(size).unwrap();
        assert_eq!(only_zeros(&f, size), Some(true));
        let before = mark(&f, size);
        for at in [0, size / (PLACES + 2) * 100 / 4096 * 4096, size - 1] {
            f.write_all_at(&[7], at).unwrap();
            assert_eq!(only_zeros(&f, size), Some(false), "{at}");
            f.write_all_at(&[0], at).unwrap();
        }
        f.write_all_at(&[7], size - 1).unwrap();
        assert_ne!(mark(&f, size), before);
        assert_eq!(
            only_zeros(&f, size + MIB),
            None,
            "cannot be read to its end"
        );
    }

    #[test]
    fn the_list_of_disks_is_understood() {
        let all = blocks(
            r#"{"blockdevices":[
            {"kname":"sda","type":"disk","size":500107862016,"tran":"sata","rota":true,"rm":false,"model":"WDC WD5000","serial":"WD-1","fstype":null,"parttype":null,"pkname":null,"children":[
              {"kname":"sda1","type":"part","size":104857600,"tran":null,"rota":true,"rm":false,"model":null,"serial":null,"fstype":"vfat","parttype":"c12a7328-f81f-11d2-ba4b-00a0c93ec93b","pkname":"sda"},
              {"kname":"sda2","type":"part","size":400000000000,"tran":null,"rota":true,"rm":false,"model":null,"serial":null,"fstype":"BitLocker","parttype":"ebd0a0a2-b9e5-4433-87c0-68b6b72699c7","pkname":"sda"}]},
            {"kname":"sdb","type":"disk","size":500107862016,"tran":"sata","rota":true,"rm":false,"model":null,"serial":null,"fstype":null,"parttype":null,"pkname":null,"children":[
              {"kname":"sdb1","type":"part","size":1,"tran":null,"rota":true,"rm":false,"model":null,"serial":null,"fstype":"linux_raid_member","parttype":null,"pkname":"sdb","children":[
                {"kname":"md0","type":"raid1","size":1,"tran":null,"rota":true,"rm":false,"model":null,"serial":null,"fstype":"ext4","parttype":null,"pkname":"sdb1"}]}]},
            {"kname":"zram0","type":"disk","size":4096,"tran":null,"rota":false,"rm":false,"model":null,"serial":null,"fstype":null,"parttype":null,"pkname":null},
            {"kname":"mmcblk0boot0","type":"disk","size":4096,"tran":null,"rota":false,"rm":false,"model":null,"serial":null,"fstype":null,"parttype":null,"pkname":null},
            {"kname":"sdc","type":"disk","size":0,"tran":"usb","rota":true,"rm":true,"model":"Reader","serial":null,"fstype":null,"parttype":null,"pkname":null},
            {"kname":"sr0","type":"rom","size":1073741312,"tran":"sata","rota":true,"rm":true,"model":null,"serial":null,"fstype":null,"parttype":null,"pkname":null}]}"#,
        )
        .unwrap();
        let real: Vec<_> = all.iter().filter(|b| b.is_disk()).collect();
        assert_eq!(real.len(), 2);
        assert!(!in_group(real[0]) && in_group(real[1]));
        let found = parts(real[0]);
        assert_eq!(found.len(), 1, "not the one for starting");
        assert_eq!(found[0].kind, Kind::Locked);
        for t in GROUPS {
            let b =
                format!(r#"{{"blockdevices":[{{"kname":"a","type":"part","parttype":"{t}"}}]}}"#);
            assert!(in_group(&blocks(&b).unwrap()[0]), "{t}");
        }
    }

    #[test]
    fn what_is_in_use() {
        let ntfs = "Volume Information \n\tCluster Size: 4096\n\tVolume Size in Clusters: 1000\n\
                    MFT Information \n\tFree Clusters: 400 (40.0%)\n";
        assert_eq!(ntfs_used(ntfs), Some(600 * 4096));
        assert_eq!(ntfs_used("nothing"), None);
        let e = "Filesystem features:      has_journal extent\nFilesystem state:         clean\n\
                 Block count:              1000\nFree blocks:              900\n\
                 Block size:               4096\n";
        assert_eq!(ext(e), (Some(409_600), false));
        assert!(ext(&e.replace(" clean", " not clean")).1);
        assert!(ext(&e.replace("extent", "needs_recovery")).1);
        assert_eq!(healthy(r#"{"smart_status":{"passed":false}}"#), Some(false));
        let f = tempfile::NamedTempFile::new().unwrap();
        for (disks, is) in [(1u64, true), (2, false)] {
            let at = |b: &[u8], n: u64| f.as_file().write_all_at(b, 0x10000 + n).unwrap();
            at(b"_BHRfS_M", 0x40);
            at(&disks.to_le_bytes(), 0x88);
            assert_eq!(alone(f.path()), is);
        }
        assert!(!alone(Path::new("/nowhere")));
        assert_eq!(healthy(r#"{"smartctl":{}}"#), None);
    }

    #[test]
    fn the_computer() {
        assert!(finds_faces(
            "flags\t\t: cx16 lahf_lm popcnt ssse3 sse4_1 sse4_2 avx\n"
        ));
        assert!(!finds_faces("flags\t\t: cx16 lahf_lm ssse3\n") && !finds_faces(""));
        let t = tempfile::tempdir().unwrap();
        let card = |name: &str, carrier: &str, wifi: bool| {
            let p = t.path().join(name);
            std::fs::create_dir_all(p.join("device")).unwrap();
            std::fs::write(p.join("type"), "1\n").unwrap();
            std::fs::write(p.join("carrier"), carrier).unwrap();
            if wifi {
                std::fs::create_dir(p.join("wireless")).unwrap();
            }
        };
        assert_eq!(cable(t.path()), Cable::NoCard);
        card("wlan0", "1\n", true);
        assert_eq!(cable(t.path()), Cable::NoCard);
        card("eth0", "0\n", false);
        assert_eq!(cable(t.path()), Cable::Unplugged);
        card("eth1", "1\n", false);
        assert_eq!(cable(t.path()), Cable::Plugged);
        let asked = "boot=live live-media=/dev/disk/by-uuid/AB-12 quiet";
        assert_eq!(asked_for(asked), Some("/dev/disk/by-uuid/AB-12"));
        assert_eq!(asked_for("boot=live live-media=removable"), None);
        let slot = t.path().join("slot/disk/block");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(slot.join("removable"), "0\n").unwrap();
        assert!(!pluggable(&slot));
        std::fs::write(t.path().join("slot/removable"), "removable\n").unwrap();
        assert!(pluggable(&slot));
        let ahci = t.path().join("ahci");
        std::fs::create_dir_all(ahci.join("0000:00:17.0")).unwrap();
        assert!(!hidden_disks(&ahci));
        std::fs::write(ahci.join("0000:00:17.0/remapped_nvme"), "1\n").unwrap();
        assert!(hidden_disks(&ahci));
    }
}
