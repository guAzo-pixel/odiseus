//! The disks of Windows. Looking opens them without permission to read or write. Only one that was chosen, that is
//! still the same and that nobody else is using is opened to write, and it is not let go until the end (P5).

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, MAX_PATH};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_NO_BUFFERING, FILE_FLAG_WRITE_THROUGH, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FindFirstVolumeW, FindNextVolumeW, FindVolumeClose,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

use crate::disks::{self, Disk, No};
use crate::record::Stick;

const DESCRIBE: u32 = 0x002d_1400;
const GEOMETRY: u32 = 0x0007_00a0;
const MEDIA: u32 = 0x002d_0800;
const LOOK_AGAIN: u32 = 0x0007_0140;
const PLACES: u32 = 0x0056_0000;
const LOCK: u32 = 0x0009_0018;
const LET_GO: u32 = 0x0009_0020;

/// Asks Windows something about what is open. What it answers is in the bytes it gives back.
fn ask(of: &File, what: u32, with: &[u8], room: usize) -> io::Result<Vec<u8>> {
    let mut answer = vec![0u8; room];
    let mut many = 0u32;
    // SAFETY: both places in memory live until it ends, with their real sizes, and it is not done in the background.
    let done = unsafe {
        DeviceIoControl(
            of.as_raw_handle(),
            what,
            with.as_ptr().cast::<c_void>(),
            with.len() as u32,
            answer.as_mut_ptr().cast::<c_void>(),
            room as u32,
            &raw mut many,
            std::ptr::null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    answer.truncate(many as usize);
    Ok(answer)
}

/// `access` 0 only asks: it cannot read nor write.
fn open(path: &str, access: u32, flags: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(flags)
        .open(path)
}

const READ_AND_WRITE: u32 = 0xc000_0000;

fn describe(number: u32, disk: &File) -> io::Result<Disk> {
    // `STORAGE_PROPERTY_QUERY` with zeros is the description of the device, in the standard way.
    let what = ask(disk, DESCRIBE, &[0; 12], 4096)?;
    let size = ask(disk, GEOMETRY, &[], 1024)?;
    let media = ask(disk, MEDIA, &[], 4)?;
    disks::read(number, &what, &size, &media).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The volumes of this computer, as `\\?\Volume{…}`, without the last bar.
fn volumes() -> io::Result<Vec<String>> {
    let mut name = [0u16; MAX_PATH as usize];
    let read = |name: &[u16]| {
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        String::from_utf16_lossy(&name[..end])
            .trim_end_matches('\\')
            .to_owned()
    };
    // SAFETY: it writes at most the size it is given, and ends in zero.
    let find = unsafe { FindFirstVolumeW(name.as_mut_ptr(), MAX_PATH) };
    if find == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut all = vec![read(&name)];
    // SAFETY: the same, and `find` is open until it is closed below.
    while unsafe { FindNextVolumeW(find, name.as_mut_ptr(), MAX_PATH) } != 0 {
        all.push(read(&name));
    }
    let why = io::Error::last_os_error();
    // SAFETY: it is open, and is not used again.
    unsafe { FindVolumeClose(find) };
    const NO_MORE: i32 = 18;
    // A list that is cut could hide one that has to be closed.
    if why.raw_os_error() == Some(NO_MORE) {
        Ok(all)
    } else {
        Err(why)
    }
}

fn disks_of(volume: &str) -> io::Result<Vec<u32>> {
    let places = ask(&open(volume, 0, 0)?, PLACES, &[], 8192)?;
    disks::read_extents(&places).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The volumes that have something on this disk, and whether that is sure: one that does not say where it is could
/// also be here, and one that is on more disks is not a stick's.
fn volumes_on(disk: u32) -> io::Result<(Vec<String>, bool)> {
    // It has no disk (a CD), it is empty, or it has just gone.
    const HARMLESS: [i32; 8] = [1, 2, 3, 21, 50, 433, 1112, 1167];
    let (mut here, mut sure) = (Vec::new(), true);
    for volume in volumes()? {
        match disks_of(&volume) {
            Ok(d) if d.contains(&disk) => {
                sure &= d.iter().all(|one| *one == disk);
                here.push(volume);
            }
            Ok(_) => {}
            Err(e) => sure &= e.raw_os_error().is_some_and(|c| HARMLESS.contains(&c)),
        }
    }
    Ok((here, sure))
}

/// Where the Windows that is running is.
fn of_windows() -> Option<Vec<u32>> {
    let mut path = [0u16; MAX_PATH as usize];
    // SAFETY: it writes at most the size it is given.
    let many = unsafe { GetSystemWindowsDirectoryW(path.as_mut_ptr(), MAX_PATH) } as usize;
    let path = std::ffi::OsString::from_wide(path.get(..many)?);
    let letter = path.to_str()?.get(..2).filter(|l| l.ends_with(':'))?;
    disks_of(&format!(r"\\.\{letter}")).ok()
}

/// One that is offered. While it is held, another one that takes its place is known to be another.
#[derive(Debug)]
pub struct Held {
    pub disk: Disk,
    watch: File,
}

impl Held {
    pub fn is_still_here(&self) -> bool {
        describe(self.disk.number, &self.watch).is_ok_and(|d| d == self.disk)
    }
}

/// Every stick by USB, and why it is not good when it is not. The disks inside are not in the list.
pub fn look(image: u64) -> Vec<(Held, Result<(), No>)> {
    let windows = of_windows();
    (0..64)
        .filter_map(|number| {
            let watch = open(&format!(r"\\.\PhysicalDrive{number}"), 0, 0).ok()?;
            let disk = describe(number, &watch).ok()?;
            let good = disks::is_good(&disk, windows.as_deref(), image);
            (good != Err(No::NotUsb)).then_some((Held { disk, watch }, good))
        })
        .collect()
}

/// How many files it has. `false` when there are more, or some could not be seen; `None` when it cannot be known.
pub fn files(disk: u32) -> Option<(u64, bool)> {
    let until = Instant::now() + Duration::from_secs(5);
    let mut many = 0;
    let (volumes, mut all) = volumes_on(disk).ok()?;
    if volumes.is_empty() {
        return None;
    }
    for volume in volumes {
        let first = PathBuf::from(format!(r"{volume}\"));
        std::fs::read_dir(&first).ok()?;
        let mut left = vec![first];
        while let Some(folder) = left.pop() {
            let Ok(inside) = std::fs::read_dir(folder) else {
                all = false;
                continue;
            };
            for one in inside {
                if Instant::now() > until {
                    return Some((many, false));
                }
                match one.and_then(|o| Ok((o.file_type()?, o))) {
                    // Windows makes this folder in each stick by itself.
                    Ok((_, o)) if o.file_name() == "System Volume Information" => {}
                    Ok((kind, o)) if kind.is_dir() => left.push(o.path()),
                    Ok(_) => many += 1,
                    Err(_) => all = false,
                }
            }
        }
    }
    Some((many, all))
}

#[derive(Debug)]
pub enum Busy {
    /// It is not the same one, or it is not there.
    Another,
    /// Some program is using it.
    Used,
    Other(io::Error),
}

/// The stick, only for this program: everything it had is closed.
#[derive(Debug)]
pub struct Taken {
    disk: File,
    size: u64,
    /// Windows cannot open what it had while these are held.
    _closed: Vec<File>,
}

/// Closes everything it has, and checks again that it is the same one, with the same opening that will write.
pub fn take(held: &Held, image: u64) -> Result<Taken, Busy> {
    take_if(held, |disk| {
        disks::is_good(disk, of_windows().as_deref(), image).is_ok()
    })
}

fn take_if(held: &Held, good: impl Fn(&Disk) -> bool) -> Result<Taken, Busy> {
    let number = held.disk.number;
    if !held.is_still_here() {
        return Err(Busy::Another);
    }
    let mut closed = Vec::new();
    let (volumes, sure) = volumes_on(number).map_err(Busy::Other)?;
    if !sure {
        return Err(Busy::Other(io::Error::other(
            "not all the volumes are known",
        )));
    }
    for volume in volumes {
        let volume = open(&volume, READ_AND_WRITE, 0).map_err(Busy::Other)?;
        // The antivirus and the like let it go after a moment.
        let until = Instant::now() + Duration::from_secs(10);
        while ask(&volume, LOCK, &[], 0).is_err() {
            if Instant::now() > until {
                return Err(Busy::Used);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        ask(&volume, LET_GO, &[], 0).map_err(Busy::Other)?;
        closed.push(volume);
    }
    let direct = FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH;
    let path = format!(r"\\.\PhysicalDrive{number}");
    let disk = open(&path, READ_AND_WRITE, direct).map_err(Busy::Other)?;
    let now = describe(number, &disk).map_err(|_| Busy::Another)?;
    // The old opening still answers: the number has not passed to another one meanwhile.
    if now != held.disk || !good(&now) || !held.is_still_here() {
        return Err(Busy::Another);
    }
    Ok(Taken {
        disk,
        size: now.size,
        _closed: closed,
    })
}

impl Stick for Taken {
    fn size(&self) -> u64 {
        self.size
    }
    fn write(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
        self.disk.seek(SeekFrom::Start(at))?;
        self.disk.write_all(bytes)
    }
    fn read(&mut self, at: u64, bytes: &mut [u8]) -> io::Result<()> {
        self.disk.seek(SeekFrom::Start(at))?;
        self.disk.read_exact(bytes)
    }
    fn settle(&mut self) -> io::Result<()> {
        self.disk.sync_all()
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        // So that Windows sees what it has now.
        let _ = ask(&self.disk, LOOK_AGAIN, &[], 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{self, Image, tests::an_image};

    #[test]
    fn the_disk_of_windows_is_known_and_never_offered() {
        let windows = of_windows().unwrap();
        assert!(!windows.is_empty());
        for (held, good) in look(1) {
            assert!(held.disk.usb);
            assert!(!windows.contains(&held.disk.number) || good.is_err());
        }
    }

    /// With a disk that is only a file, that CI makes: its number is in `ODISEUS_TEST_DISK`. Everything in it is
    /// erased, so it has to be small and not by USB, not to be anybody's.
    #[test]
    fn it_writes_a_real_disk_that_windows_was_using() {
        let Ok(number) = std::env::var("ODISEUS_TEST_DISK") else {
            return;
        };
        let number: u32 = number.parse().unwrap();
        let watch = open(&format!(r"\\.\PhysicalDrive{number}"), 0, 0).unwrap();
        let disk = describe(number, &watch).unwrap();
        println!("{disk:?}");
        let safe =
            |d: &Disk| !d.usb && d.size < 200 << 20 && !of_windows().unwrap().contains(&d.number);
        assert!(safe(&disk));
        // Neither this one nor the ones inside are in the list.
        assert!(look(1).iter().all(|(h, _)| h.disk.number != number));
        assert_eq!(files(number), Some((3, true)));
        let held = Held { disk, watch };
        assert!(held.is_still_here());

        // A program is using a file of it.
        let volume = volumes_on(number).unwrap().0.remove(0);
        let used = File::open(format!(r"{volume}\one.txt")).unwrap();
        assert!(matches!(take_if(&held, safe), Err(Busy::Used)));
        drop(used);
        assert!(matches!(take_if(&held, |_| false), Err(Busy::Another)));
        assert!(matches!(take(&held, 1), Err(Busy::Another)));
        let other = Held {
            disk: Disk {
                serial: "another".into(),
                ..held.disk.clone()
            },
            watch: open(&format!(r"\\.\PhysicalDrive{number}"), 0, 0).unwrap(),
        };
        assert!(matches!(take_if(&other, safe), Err(Busy::Another)));
        assert_eq!(files(number), Some((3, true)), "nothing changed until now");

        let (all, sum) = an_image((1 << 20) + 512 * 9);
        let known = Image {
            size: all.len() as u64,
            sha256: &sum,
        };
        let mut file = io::Cursor::new(all.clone());
        let place = record::check(&mut file, known, |_| true).unwrap();
        let mut taken = take_if(&held, safe).unwrap();
        // While it is written, nobody else can write in what it had.
        assert!(File::create(format!(r"{volume}\two.txt")).is_err());
        record::write(&mut file, known, (place, *b"en"), &mut taken, |_, _| true).unwrap();
        drop(taken);

        let mut now = open(&format!(r"\\.\PhysicalDrive{number}"), 0x8000_0000, 0).unwrap();
        let mut has = vec![0; all.len()];
        now.read_exact(&mut has).unwrap();
        let at = place as usize;
        assert_eq!(&has[at..at + 2], b"en");
        has[at..at + 2].copy_from_slice(b"es");
        assert!(has == all);
        assert_eq!(files(number), None);
    }
}
