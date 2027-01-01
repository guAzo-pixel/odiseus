//! Opens the window, and closes it at the end.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use odiseus_usb::drawn::Drawn;
use odiseus_usb::real::{Known, Real, of_system};
use odiseus_usb::record::Image;
use odiseus_usb::{served, talk};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_QUERY, TokenPrimary,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowTextW,
    GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindowVisible,
    MB_ICONINFORMATION, MB_OK, MessageBoxW, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindowAsync,
};
use windows_sys::core::{BOOL, GUID};

const TO_OPEN: u32 = TOKEN_ASSIGN_PRIMARY
    | TOKEN_DUPLICATE
    | TOKEN_IMPERSONATE
    | TOKEN_QUERY
    | TOKEN_ADJUST_DEFAULT
    | TOKEN_ADJUST_SESSIONID;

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

/// The person whose desktop this is. This program is the administrator, that can even be somebody else: what it opens
/// must not be.
struct Person(HANDLE);

impl Drop for Person {
    fn drop(&mut self) {
        // SAFETY: it is ours, and nobody uses it after.
        unsafe { CloseHandle(self.0) };
    }
}

impl Person {
    fn here() -> Option<Self> {
        // SAFETY: each handle is checked, and closed once.
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(GetShellWindow(), &raw mut id);
            let desktop = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if id == 0 || desktop.is_null() {
                return None;
            }
            let mut token = std::ptr::null_mut();
            let opened = OpenProcessToken(desktop, TOKEN_DUPLICATE | TOKEN_QUERY, &raw mut token);
            CloseHandle(desktop);
            if opened == 0 {
                return None;
            }
            let (mut own, all) = (std::ptr::null_mut(), TO_OPEN);
            let (level, kind) = (SecurityImpersonation, TokenPrimary);
            let done = DuplicateTokenEx(token, all, std::ptr::null(), level, kind, &raw mut own);
            CloseHandle(token);
            (done != 0).then_some(Self(own))
        }
    }

    /// One of their folders, said by Windows and not by the variables of who opened this program.
    fn folder(&self, which: &GUID) -> Option<PathBuf> {
        let mut path = std::ptr::null_mut();
        // SAFETY: when it goes well it leaves a text that ends in zero, that is copied and given back once.
        unsafe {
            let done = SHGetKnownFolderPath(which, 0, self.0, &raw mut path);
            let found = (done == 0 && !path.is_null()).then(|| {
                let many = (0..).take_while(|i| *path.add(*i) != 0).count();
                PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, many)))
            });
            CoTaskMemFree(path.cast());
            found
        }
    }

    /// Opens a program with their permissions and their variables. Nothing in `with` may have quotes.
    fn open(&self, program: &Path, with: &[OsString]) -> Result<(), String> {
        let path: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
        let mut line = OsString::from("\"");
        line.push(program);
        line.push("\"");
        for one in with {
            line.push(" \"");
            line.push(one);
            line.push("\"");
        }
        let mut line: Vec<u16> = line.encode_wide().chain([0]).collect();
        // SAFETY: the texts end in zero and live until the end, and what it gives is given back once.
        unsafe {
            let mut variables = std::ptr::null_mut();
            if CreateEnvironmentBlock(&raw mut variables, self.0, 0) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let start = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                ..std::mem::zeroed()
            };
            let mut made: PROCESS_INFORMATION = std::mem::zeroed();
            let done = CreateProcessWithTokenW(
                self.0,
                0,
                path.as_ptr(),
                line.as_mut_ptr(),
                CREATE_UNICODE_ENVIRONMENT,
                variables,
                std::ptr::null(),
                &raw const start,
                &raw mut made,
            );
            let why = std::io::Error::last_os_error();
            DestroyEnvironmentBlock(variables);
            if done == 0 {
                return Err(why.to_string());
            }
            CloseHandle(made.hProcess);
            CloseHandle(made.hThread);
        }
        Ok(())
    }
}

/// A window with only our pages, from the browser that almost every Windows brings. Its folder is taken away at the end.
fn window(person: &Person, address: &str) -> Result<PathBuf, String> {
    let edge = person
        .folder(&FOLDERID_ProgramFilesX86)
        .map(|p| p.join(r"Microsoft\Edge\Application\msedge.exe"))
        .filter(|e| e.is_file())
        .ok_or("there is no Edge")?;
    let own = person
        .folder(&FOLDERID_LocalAppData)
        .ok_or("there is no folder for it")?
        .join(format!(r"Temp\odiseus-usb-{}", served::secret()?));
    let mut profile = OsString::from("--user-data-dir=");
    profile.push(&own);
    let mut with = vec![format!("--app={address}").into(), profile];
    with.extend(["--no-first-run", "--no-default-browser-check"].map(OsString::from));
    with.extend(["--disable-extensions", "--window-size=1160,800"].map(OsString::from));
    person.open(&edge, &with)?;
    Ok(own)
}

/// A tab of the browser there is.
fn tab(person: Option<&Person>, address: &str) -> Result<(), String> {
    let explorer = of_system("").and_then(|s| s.parent().map(|w| w.join("explorer.exe")));
    let explorer = explorer.ok_or("there is no Windows")?;
    if person.is_some_and(|p| p.open(&explorer, &[address.into()]).is_ok()) {
        return Ok(());
    }
    // It passes the address to the one of the desktop, that is not the administrator.
    let done = Command::new(explorer).arg(address).spawn();
    done.map(drop).map_err(|e| e.to_string())
}

/// The title of `src/drawn/index.html`. The page of the download and the panel are only `Odiseus`, and are often open.
const TITLE: &str = "Odiseus USB";

/// The window that shows our page, and not a folder that is called the same.
fn is_ours(title: &str, class: &str) -> bool {
    title.starts_with(TITLE) && class != "CabinetWClass"
}

unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
    let (mut title, mut class) = ([0u16; 64], [0u16; 64]);
    // SAFETY: both have the room that is said, and `found` is the one of `in_front`, that waits for this to end.
    unsafe {
        let long = GetWindowTextW(window, title.as_mut_ptr(), 64).max(0) as usize;
        let wide = GetClassNameW(window, class.as_mut_ptr(), 64).max(0) as usize;
        let (title, class) = (&title[..long], &class[..wide]);
        let ours = is_ours(
            &String::from_utf16_lossy(title),
            &String::from_utf16_lossy(class),
        );
        if ours && IsWindowVisible(window) != 0 {
            *(found as *mut HWND) = window;
            return 0;
        }
    }
    1
}

/// Our page can open in a browser that was behind other windows, and then it seems that nothing has happened.
fn in_front() {
    for _ in 0..20 {
        let mut ours: HWND = std::ptr::null_mut();
        // SAFETY: `ours` lives until it ends, and a window that closes meanwhile only makes the calls fail.
        unsafe {
            EnumWindows(Some(look), &raw mut ours as LPARAM);
            if !ours.is_null() {
                if IsIconic(ours) != 0 {
                    ShowWindowAsync(ours, SW_RESTORE);
                }
                SetForegroundWindow(ours);
                // Nothing here waits for that window, which could be hung.
                // Windows does not always give the focus. To be seen above the others, always.
                if GetForegroundWindow() != ours {
                    let only_order = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                    SetWindowPos(ours, HWND_TOPMOST, 0, 0, 0, 0, only_order);
                    SetWindowPos(ours, HWND_NOTOPMOST, 0, 0, 0, 0, only_order);
                }
                return;
            }
        }
        // The title comes a little after the page.
        std::thread::sleep(Duration::from_millis(150));
    }
}

pub fn start() {
    // What Windows loads from now on does not come from the folder of the downloads.
    // SAFETY: it only changes where they are looked for.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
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
    let person = Person::here();
    let own = person.as_ref().map(|p| window(p, &address));
    let own = own.and_then(|w| w.inspect_err(|e| eprintln!("{e}")).ok());
    if own.is_none() || !drawn.wait(Duration::from_secs(25)) {
        tab(person.as_ref(), &address)?;
    }
    let came = drawn.wait(Duration::from_secs(120));
    if came {
        in_front();
    }
    if came && talk::talk(&mut drawn, &mut Real::new(known)).is_ok() {
        drawn.stay();
    }
    drop(drawn);
    // The window is still closing its files.
    for _ in 0..20 {
        let Some(own) = own.as_ref().filter(|o| o.exists()) else {
            break;
        };
        if std::fs::remove_dir_all(own).is_ok() {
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

#[cfg(test)]
mod tests {
    use super::{TITLE, is_ours};

    #[test]
    fn our_page_is_told_from_the_others_and_from_a_folder() {
        let page = include_str!("../../src/drawn/index.html");
        assert!(page.contains(&format!("<title>{TITLE}</title>")));
        assert!(is_ours(
            "Odiseus USB \u{2014} Mozilla Firefox",
            "MozillaWindowClass"
        ));
        assert!(is_ours("Odiseus USB", "Chrome_WidgetWin_1"));
        // The page of the download.
        assert!(!is_ours(
            "Odiseus \u{2014} Mozilla Firefox",
            "MozillaWindowClass"
        ));
        assert!(!is_ours("Odiseus USB", "CabinetWClass"));
        assert!(!is_ours("My photos", "Chrome_WidgetWin_1"));
    }
}
