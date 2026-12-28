//! Opens the window, and closes it at the end.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use odiseus_usb::drawn::Drawn;
use odiseus_usb::real::{Known, Real, of_system};
use odiseus_usb::record::Image;
use odiseus_usb::{served, talk};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFilesX86, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};

/// The image that a release gives it when it is built (`.github/workflows/release.yml`).
fn known() -> Option<Known> {
    let size = option_env!("ODISEUS_IMAGE_SIZE")?.parse().ok()?;
    let sha256 = option_env!("ODISEUS_IMAGE_SHA256").filter(|s| s.len() == 64)?;
    let url = option_env!("ODISEUS_IMAGE_URL").unwrap_or(concat!(
        "https://github.com/guAzo-pixel/odiseus/releases/download/v",
        env!("CARGO_PKG_VERSION"),
        "/odiseus-usb.img"
    ));
    Some(Known {
        image: Image { size, sha256 },
        url,
    })
}

/// For when there is no window to say it in.
fn say(text: &str) {
    let wide = |t: &str| -> Vec<u16> { OsString::from(t).encode_wide().chain([0]).collect() };
    let (text, title) = (wide(text), wide("Odiseus"));
    // SAFETY: both end in zero, and live until it is closed.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}

/// Where the programs are, said by Windows and not by the variables of who opened this one.
fn programs() -> Option<PathBuf> {
    let mut path = std::ptr::null_mut();
    // SAFETY: when it goes well it leaves a text that ends in zero, that is copied and given back once.
    unsafe {
        let done = SHGetKnownFolderPath(
            &FOLDERID_ProgramFilesX86,
            0,
            std::ptr::null_mut(),
            &raw mut path,
        );
        let found = (done == 0 && !path.is_null()).then(|| {
            let many = (0..).take_while(|i| *path.add(*i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, many)))
        });
        CoTaskMemFree(path.cast());
        found
    }
}

/// A window with only our pages, from the browser that every Windows brings; without it, a tab of the one there is.
/// Both let go of the administrator's permission by themselves.
fn open(address: &str, profile: &std::path::Path) -> Result<(), String> {
    let edge = programs().map(|p| p.join(r"Microsoft\Edge\Application\msedge.exe"));
    if let Some(edge) = edge.filter(|e| e.is_file()) {
        let mut own = OsString::from("--user-data-dir=");
        own.push(profile);
        let done = Command::new(edge)
            .arg(format!("--app={address}"))
            .arg(own)
            .args(["--no-first-run", "--no-default-browser-check"])
            .args(["--disable-extensions", "--window-size=1160,800"])
            .spawn();
        if done.is_ok() {
            return Ok(());
        }
    }
    let windows = of_system("").and_then(|s| s.parent().map(|w| w.join("explorer.exe")));
    let done = Command::new(windows.ok_or("there is no Windows")?)
        .arg(address)
        .spawn();
    done.map(drop).map_err(|e| e.to_string())
}

pub fn start() {
    let Some(known) = known() else {
        say(
            "Esta copia de Odiseus no está completa. Descárgala otra vez desde su página.\n\n\
             This copy of Odiseus is not complete. Download it again from its page.",
        );
        return;
    };
    if let Err(why) = run(known) {
        eprintln!("{why}");
        say(
            "No he podido abrir mi ventana. Reinicia el ordenador y prueba otra vez.\n\n\
             I could not open my window. Restart the computer and try again.",
        );
    }
}

fn run(known: Known) -> Result<(), String> {
    let (mut drawn, address) = Drawn::listen(&talk::hello())?;
    let profile = std::env::temp_dir().join(format!("odiseus-usb-{}", served::secret()?));
    open(&address, &profile)?;
    let came = drawn.wait();
    if came {
        // The error is that the window was closed, that is a way to end.
        let _ = talk::talk(&mut drawn, &mut Real::new(known));
        // Time for the last page to arrive.
        std::thread::sleep(Duration::from_secs(1));
    }
    drop(drawn);
    // The window is still closing its files.
    for _ in 0..20 {
        if !profile.exists() || std::fs::remove_dir_all(&profile).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if came {
        Ok(())
    } else {
        Err("the browser did not come".into())
    }
}
