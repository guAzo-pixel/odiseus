//! What `talk` asks for, done on this Windows.

use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
use windows_sys::Win32::System::SystemInformation::{
    FirmwareTypeUefi, GetFirmwareType, GetSystemDirectoryW,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::disks::{Disk, No};
use crate::record::{self, Image};
use crate::talk::{Lang, Stage, Trouble, Work};
use crate::windows::{self, Busy, Held};
use crate::{fetch, served};

/// The image of this version. Only this one is written.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub image: Image<'static>,
    pub url: &'static str,
}

pub struct Real {
    known: Known,
    /// The sticks since they were seen for the first time.
    held: Vec<Held>,
    file: Option<File>,
    /// Where the language is, once the whole image has been checked.
    checked: Option<u64>,
}

impl Real {
    pub fn new(known: Known) -> Self {
        Self {
            known,
            held: Vec::new(),
            file: None,
            checked: None,
        }
    }
}

/// A file that nobody else can open, and that goes away with this program, also if it is closed by force.
fn a_file() -> Result<File, String> {
    let name = format!("odiseus-usb-{}.img", served::secret()?);
    File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(std::env::temp_dir().join(name))
        .map_err(|e| e.to_string())
}

/// A program of Windows, by its whole path: another one with its name is never opened.
pub fn of_system(name: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = [0u16; 260];
    // SAFETY: it writes at most the size it is given.
    let many = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    let folder = path.get(..many).filter(|p| !p.is_empty())?;
    Some(PathBuf::from(std::ffi::OsString::from_wide(folder)).join(name))
}

fn quiet(name: &str, with: &[&str]) -> Result<Option<i32>, String> {
    let program = of_system(name).ok_or("Windows does not say where it is")?;
    let mut order = Command::new(program);
    order.args(with).creation_flags(CREATE_NO_WINDOW);
    let done = order.output().map_err(|e| format!("{name}: {e}"))?;
    Ok(done.status.code())
}

impl Work for Real {
    fn look(&mut self) -> Vec<(Disk, Result<(), No>)> {
        let mut old = std::mem::take(&mut self.held);
        let mut all = Vec::new();
        for (new, good) in windows::look(self.known.image.size) {
            all.push((new.disk.clone(), good));
            // The first opening is the one that knows if it has been changed since.
            let same = old
                .iter()
                .position(|o| o.disk == new.disk && o.is_still_here());
            self.held.push(same.map_or(new, |i| old.swap_remove(i)));
        }
        all
    }

    fn files(&mut self, disk: &Disk) -> Option<(u64, bool)> {
        windows::files(disk.number)
    }

    fn prepare(
        &mut self,
        disk: &Disk,
        lang: Lang,
        tick: &mut dyn FnMut(Stage, u8) -> bool,
    ) -> Result<(), Trouble> {
        let image = self.known.image;
        let said = |e: &dyn std::fmt::Debug| eprintln!("{e:?}");
        if self.file.is_none() {
            self.file = Some(a_file().map_err(|e| {
                said(&e);
                Trouble::Full
            })?);
        }
        let file = self.file.as_mut().ok_or(Trouble::Full)?;
        let place = if let Some(place) = self.checked {
            place
        } else {
            let got = fetch::fetch(self.known.url, file, image.size, |n| tick(Stage::Fetch, n));
            got.map_err(|e| {
                said(&e);
                match e {
                    fetch::Trouble::Cut(_) => Trouble::Cut,
                    fetch::Trouble::Full => Trouble::Full,
                    fetch::Trouble::Gone(_) => Trouble::Other,
                    fetch::Trouble::Stopped => Trouble::Stopped,
                }
            })?;
            match record::check(file, image, |n| tick(Stage::Check, n)) {
                Ok(place) => *self.checked.insert(place),
                Err(record::Trouble::Stopped) => return Err(Trouble::Stopped),
                Err(e) => {
                    said(&e);
                    // The next time it is downloaded whole.
                    let _ = file.set_len(0);
                    return Err(Trouble::Other);
                }
            }
        };
        let held = self.held.iter().find(|h| h.disk == *disk);
        let mut stick = windows::take(held.ok_or(Trouble::Another)?, image.size).map_err(|e| {
            said(&e);
            match e {
                Busy::Another => Trouble::Another,
                Busy::Used => Trouble::Used,
                // Nothing has been written, and another stick may do.
                Busy::Other(_) => Trouble::Used,
            }
        })?;
        let code = lang.code().as_bytes();
        let done = record::write(
            file,
            image,
            (place, [code[0], code[1]]),
            &mut stick,
            |written, read| match read {
                0 => tick(Stage::Write, written),
                n => tick(Stage::Read, n),
            },
        );
        done.map_err(|e| {
            said(&e);
            match e {
                record::Trouble::Stopped => Trouble::Stopped,
                record::Trouble::Stick(_) | record::Trouble::Bad => Trouble::Bad,
                record::Trouble::Other | record::Trouble::Reading(_) => {
                    self.checked = None;
                    let _ = file.set_len(0).and_then(|()| file.seek(SeekFrom::Start(0)));
                    Trouble::Other
                }
            }
        })
    }

    fn has_menu(&mut self) -> bool {
        let mut kind = 0;
        // SAFETY: it only writes in `kind`.
        unsafe { GetFirmwareType(&raw mut kind) != 0 && kind == FirmwareTypeUefi }
    }

    fn is_encrypted(&mut self) -> Option<bool> {
        let system = of_system("")?;
        let letter = system.to_str()?.get(..2)?;
        // Its answer is in the language of this Windows, but it can also say it with a number.
        let with = ["-status", letter, "-protectionaserrorlevel"];
        match quiet("manage-bde.exe", &with) {
            Ok(Some(0)) => Some(true),
            Ok(Some(1)) => Some(false),
            _ => None,
        }
    }

    /// With its menu, and without closing by force what has something to save.
    fn restart(&mut self) -> Result<(), String> {
        match quiet("shutdown.exe", &["/r", "/o", "/t", "0"])? {
            Some(0) => Ok(()),
            code => Err(format!("shutdown.exe: {code:?}")),
        }
    }
}
