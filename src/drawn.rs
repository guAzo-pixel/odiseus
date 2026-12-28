//! The drawn screens of the stick (docs/specs/usb-install.md, R20 and R20b): the pages of `letters` in a browser
//! that fills the screen of this computer (`served`).
//!
//! If it cannot start, or it stops answering, the same question goes on in letters.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

use crate::letters::{self, Console, Gone, Key, Page, Screen};
use crate::served::{LOOK, Window};

/// It opens the browser on the whole screen, and only that.
const FRAME: &str = "/usr/bin/cage";
const BROWSER: &str = "/usr/bin/cog";
const FOLDER: &str = "/run/odiseus-drawn";
/// For the trials: what is on the screen, in letters.
const NOW: &str = "/run/odiseus-now";

fn open() -> Result<Window, String> {
    for program in [FRAME, BROWSER] {
        if !Path::new(program).exists() {
            return Err(format!("{program} is not here"));
        }
    }
    let line = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    if line.split_whitespace().any(|w| w == "odiseus.letters") {
        return Err("somebody chose the letters".into());
    }
    let cards = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten();
    if !cards
        .into_iter()
        .any(|c| c.file_name().to_string_lossy().starts_with("card"))
    {
        return Err("there is no screen to draw on".into());
    }
    let (mut window, address) = Window::listen()?;
    std::fs::create_dir_all(FOLDER).map_err(|e| e.to_string())?;
    let only_us = std::os::unix::fs::PermissionsExt::from_mode(0o700);
    std::fs::set_permissions(FOLDER, only_us).map_err(|e| e.to_string())?;
    let frame = Command::new(FRAME)
        // With two screens, one of them, and not half on each.
        .args(["-m", "last", "--", BROWSER, &format!("{address}#opening")])
        .env("XDG_RUNTIME_DIR", FOLDER)
        .env("HOME", FOLDER)
        .env("LIBSEAT_BACKEND", "builtin")
        // Without the graphics card: the same on every computer. With it, or with its imitation, a picture
        // could be seen before it was finished, with black holes.
        .env("WLR_RENDERER", "pixman")
        .stdin(Stdio::null())
        .stdout(std::io::stderr())
        .spawn()
        .map_err(|e| format!("{FRAME}: {e}"))?;
    window.frame = Some(frame);
    Ok(window)
}

/// The browser, and with it the console, that it gives back.
struct Whole(Window);

impl Drop for Whole {
    fn drop(&mut self) {
        let Some(frame) = &mut self.0.frame else {
            return;
        };
        // Asked to, it gives the console back as it was.
        if let Some(pid) = i32::try_from(frame.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process(pid, Signal::TERM);
        }
        for _ in 0..50 {
            if !matches!(frame.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = frame.kill();
        let _ = frame.wait();
    }
}

/// Everything the browser is using stays in memory: the stick is about to be taken out.
pub fn stay_in_memory() {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return;
    };
    let mut files = std::collections::BTreeSet::new();
    for one in all.flatten() {
        let name = std::fs::read_to_string(one.path().join("comm")).unwrap_or_default();
        if !["cage", "cog", "WPE"].iter().any(|n| name.starts_with(n)) {
            continue;
        }
        let maps = std::fs::read_to_string(one.path().join("maps")).unwrap_or_default();
        // Address, rights, place, device, number and, when it is of a file, its path.
        let paths = maps.lines().filter_map(|l| l.split_whitespace().nth(5));
        files.extend(paths.filter(|p| p.starts_with("/usr/")).map(str::to_owned));
    }
    if files.is_empty() {
        return;
    }
    let list = Path::new(FOLDER).join("files");
    let files: Vec<String> = files.into_iter().collect();
    let all_of_it = ["-q", "-d", "-l", "-w", "-m", "1G", "-b"];
    let done = std::fs::write(&list, files.join("\n"))
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let done = Command::new("vmtouch").args(all_of_it).arg(&list).status();
            done.map_err(|e| e.to_string())
        });
    if !matches!(&done, Ok(s) if s.success()) {
        eprintln!("the drawn screens may not stay when the stick is taken out: {done:?}");
    }
}

/// Drawn while it can be, and in letters from then on.
pub struct Any {
    window: Option<Whole>,
    letters: Console,
    trial: bool,
}

impl Any {
    /// It says `waking` in letters until the browser is there, and asks nothing meanwhile.
    pub fn open(waking: &Page) -> Result<Self, String> {
        let mut letters = Console::open()?;
        letters.show(waking).map_err(|_| "there is no screen")?;
        let ready = open().map(Whole).and_then(|mut w| {
            while !w.0.came() {
                if !w.0.is_here() {
                    return Err("the browser did not start".into());
                }
                std::thread::sleep(LOOK);
            }
            Ok(w)
        });
        let window = match ready {
            Ok(window) => Some(window),
            Err(why) => {
                eprintln!("in letters: {why}");
                None
            }
        };
        Ok(Self {
            window,
            letters,
            trial: std::env::var_os("ODISEUS_TRIAL").is_some(),
        })
    }

    fn told(&self, page: &Page) {
        if self.trial {
            let _ = match self.window {
                Some(_) => std::fs::write(NOW, letters::plain(page)),
                None => std::fs::remove_file(NOW),
            };
        }
    }

    fn give_up(&mut self) {
        eprintln!("the drawn screens do not answer: it goes on in letters");
        self.window = None;
        self.letters.forget_typed();
    }
}

impl Screen for Any {
    fn speak(&mut self, lang: &'static str) {
        if let Some(window) = &mut self.window {
            window.0.lang = lang;
        }
    }

    fn show(&mut self, page: &Page) -> Result<(), Gone> {
        if self.window.as_mut().is_some_and(|w| !w.0.is_here()) {
            self.give_up();
        }
        self.told(page);
        if let Some(window) = &mut self.window {
            window.0.show(page);
        }
        // Under the drawn one, for when it goes away.
        self.letters.show(page)
    }

    fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
        self.show(page)?;
        if let Some(window) = &mut self.window {
            if let Ok(Some(key)) = window.0.ask(page, None) {
                return Ok(key);
            }
            self.give_up();
            self.told(page);
        }
        self.letters.ask(page)
    }

    fn rest(&mut self, page: &Page, time: Duration) -> Result<Option<Key>, Gone> {
        self.show(page)?;
        if let Some(window) = &mut self.window {
            if let Ok(key) = window.0.ask(page, Some(Instant::now() + time)) {
                return Ok(key);
            }
            self.give_up();
            self.told(page);
        }
        self.letters.rest(page, time)
    }
}
