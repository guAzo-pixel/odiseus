//! The screen of a server that was installed with the stick (spec: docs/specs/usb-install.md, R28 to R30): how it
//! is, adding a device for whoever lost theirs, and a terminal for experts.

use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::install::{HALF, WHOLE};
use crate::letters::{Console, Drawing, Gone, Page, Screen};
use crate::stick::{Lang, choose, page, picked};
use crate::system::run;
use crate::{lock, names, notices, preflight, service};

/// What the stick leaves written: the language of the person.
pub const LANGUAGE: &str = "/var/lib/odiseus/language";
/// The Linux account of an expert. Until they choose its password, nobody can enter with it.
pub const EXPERT: &str = "owner";
const MOMENT: Duration = Duration::from_secs(20);
/// How often it is looked at again.
const LOOK: Duration = Duration::from_secs(5);
const DOCTOR: Duration = Duration::from_secs(30 * 60);
/// When it was not well, or could not be known.
const SOON: Duration = Duration::from_secs(10 * 60);
/// The apps take some minutes to start with the computer.
const START: f32 = 600.0;
const OLD: Duration = Duration::from_secs(45 * 60);
const STATE: &str = "/srv/odiseus/state";
/// The installation leaves it at its end.
const ENDED: &str = "/var/lib/odiseus/moved-in";
/// And this one, until the expert chooses a password.
const NEVER: &str = "/var/lib/odiseus/no-password-yet";
/// As the link itself.
const LINK_LIFE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct How {
    /// The whole name: `sea.duckdns.org`.
    pub name: Option<String>,
    pub cable: bool,
    /// `None` until it is known.
    pub well: Option<bool>,
}

/// The server. The tests have their own.
pub trait World {
    fn how(&mut self) -> How;
    /// The address that adds a device. All the others are told that it was asked for.
    fn link(&mut self) -> Result<String, String>;
    /// Odiseus was updated, and this is still the one from before.
    fn is_old(&self) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Terminal,
    Updated,
}

/// Until an expert asks for a terminal, or there is a new Odiseus.
pub fn stay(screen: &mut impl Screen, world: &mut impl World, l: Lang) -> Result<End, Gone> {
    loop {
        if world.is_old() {
            return Ok(End::Updated);
        }
        let how = world.how();
        let first = greeting(l, &how);
        let Some(key) = screen.rest(&first, LOOK)? else {
            continue;
        };
        match (picked(&first, key), how.name.is_some()) {
            (Some(Some(0)), true) => add(screen, world, l)?,
            (Some(Some(_)), _) if expert(screen, l)? => return Ok(End::Terminal),
            _ => {}
        }
    }
}

fn greeting(l: Lang, how: &How) -> Page {
    let expert = l.t("Para expertos", "For experts");
    let Some(name) = &how.name else {
        return page(
            l,
            l.t("Ya estoy en casa.", "I am home."),
            [l.t("Todavía no tengo nombre.", "I have no name yet.")],
            &[expert],
        );
    };
    let mut name = name.split('.').next().unwrap_or(name).to_owned();
    // A longer one would go over the drawing.
    if name.chars().count() > 16 {
        name = name.chars().take(15).chain(['…']).collect();
    }
    let on = l.t(
        "Esta pantalla se puede apagar. El ordenador, déjalo encendido.",
        "This screen can be turned off. Leave the computer on.",
    );
    let (title, words) = match (how.cable, how.well) {
        (false, _) => (
            l.t(
                &format!("Soy {name}. No tengo red."),
                &format!("I am {name}. I have no network."),
            ),
            l.t(
                "Mira si el cable está bien puesto en el ordenador y en el router.",
                "Look if the cable is well in, at the computer and at the router.",
            ),
        ),
        (true, Some(false)) => (
            l.t(
                &format!("Soy {name}. Algo no va bien."),
                &format!("I am {name}. Something is wrong."),
            ),
            l.t(
                "Entra en Odiseus con tu móvil o tu ordenador. Ahí te digo qué pasa y cómo arreglarlo.",
                "Open Odiseus on your phone or computer. There I tell you what it is and how to fix it.",
            ),
        ),
        (true, Some(true)) => (
            l.t(
                &format!("Soy {name}. Todo va bien."),
                &format!("I am {name}. All is well."),
            ),
            on,
        ),
        (true, None) => (l.t(&format!("Soy {name}."), &format!("I am {name}.")), on),
    };
    let add = l.t("Añadir un dispositivo", "Add a device");
    page(l, title, [words], &[add, expert])
}

/// R29.
fn add(screen: &mut impl Screen, world: &mut impl World, l: Lang) -> Result<(), Gone> {
    loop {
        let code = world.link().and_then(|link| code(&link));
        let code = match code {
            Ok(code) => code,
            Err(why) => {
                eprintln!("{why}");
                let words = [l.t(
                    "Ahora no puedo. Espera un minuto y prueba otra vez.",
                    "I can't now. Wait a minute and try again.",
                )];
                let title = l.t("No he podido.", "I could not.");
                choose(screen, &page(l, title, words, &[l.t("Volver", "Back")]))?;
                return Ok(());
            }
        };
        let options = [
            l.t("Ya lo he hecho", "I have done it"),
            l.t("Hacer otro dibujo", "Make another one"),
        ];
        let ask = Page {
            drawing: Drawing::Code(code),
            ..page(
                l,
                l.t("Coge el móvil.", "Take your phone."),
                [
                    l.t(
                        "Apunta con la cámara a este dibujo.",
                        "Point the camera at this drawing.",
                    ),
                    l.t(
                        "Vale 15 minutos y una sola vez. **Quien lo use podrá verlo y cambiarlo todo.**",
                        "It works once, for 15 minutes. **Whoever uses it can see and change everything.**",
                    ),
                ],
                &options,
            )
        };
        let end = Instant::now() + LINK_LIFE;
        let again = loop {
            // An old one is not left there for a phone that will not manage to enter.
            let left = end.saturating_duration_since(Instant::now());
            match screen.rest(&ask, left)?.map(|key| picked(&ask, key)) {
                None | Some(Some(None | Some(0))) => break false,
                Some(Some(Some(_))) => break true,
                Some(None) => {}
            }
        };
        if !again {
            return Ok(());
        }
    }
}

/// The rows of a QR code, `true` where it is dark.
pub fn code(link: &str) -> Result<Vec<Vec<bool>>, String> {
    let code = qrcode::QrCode::with_error_correction_level(link, qrcode::EcLevel::L)
        .map_err(|e| e.to_string())?;
    let wide = code.width();
    let dark: Vec<bool> = (code.to_colors().iter())
        .map(|c| *c == qrcode::Color::Dark)
        .collect();
    Ok(dark.chunks(wide).map(<[bool]>::to_vec).collect())
}

/// R30. Whether they want it.
fn expert(screen: &mut impl Screen, l: Lang) -> Result<bool, Gone> {
    let words = [
        l.t(
            "Aquí se escriben órdenes de Linux. Para el día a día no hace falta.",
            "Here you write Linux commands. You don't need it day to day.",
        ),
        l.t(
            &format!("Tu usuario es **{EXPERT}**. La primera vez eliges su contraseña: apúntala, porque yo no la guardo."),
            &format!("Your user is **{EXPERT}**. The first time you choose its password: write it down, because I don't keep it."),
        ),
    ];
    let options = [
        l.t("Volver", "Back"),
        l.t("Abrir el terminal", "Open the terminal"),
    ];
    let title = l.t("Para expertos.", "For experts.");
    Ok(choose(screen, &page(l, title, words, &options))? == Some(1))
}

/// Whether all is well, and when it was seen.
type Seen = Option<(bool, Instant)>;

struct Real {
    well: Arc<Mutex<Seen>>,
    /// The number of its file: an update puts another one in its place.
    program: Option<u64>,
}

fn program() -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(service::PROGRAM).ok().map(|m| m.ino())
}

impl Real {
    fn new() -> Self {
        let well = Arc::new(Mutex::new(None));
        let write = Arc::clone(&well);
        // Apart, because it can take a minute, and the keys do not wait.
        std::thread::spawn(move || {
            loop {
                let now = is_well(Path::new(STATE)).filter(|well| *well || !is_starting());
                if let Some(now) = now {
                    let seen = Some((now, Instant::now()));
                    *write.lock().unwrap_or_else(PoisonError::into_inner) = seen;
                }
                // Nothing else can be done with the apps while it looks, so not often.
                std::thread::sleep(if now == Some(true) { DOCTOR } else { SOON });
            }
        });
        Self {
            well,
            program: program(),
        }
    }
}

/// What was seen long ago is not known now.
fn still(seen: Seen, now: Instant) -> Option<bool> {
    seen.filter(|(_, at)| now.duration_since(*at) < OLD)
        .map(|(well, _)| well)
}

/// `None` if it cannot be known now, because something else is being done, such as a backup.
fn is_well(state: &Path) -> Option<bool> {
    let there = |file: &str| state.join(file).try_exists();
    if let (Ok(false), Ok(false)) = (there("odiseus.db"), there(preflight::INSTALLED)) {
        // There are no apps yet.
        return Some(true);
    }
    let busy = || lock::is_busy(&state.join("lock"));
    let was_busy = busy();
    let time = Duration::from_secs(300);
    let said = run(service::PROGRAM, &["doctor", "--json"], None, time);
    let said = said.map(|o| o.stdout).unwrap_or_default();
    match serde_json::from_str::<serde_json::Value>(&said) {
        Ok(said) => Some(said["problems"].as_u64() == Some(0)),
        Err(_) if was_busy || busy() => None,
        // It could not even look.
        Err(_) => Some(false),
    }
}

fn is_starting() -> bool {
    let up = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let up = up.split(' ').next().and_then(|s| s.parse::<f32>().ok());
    up.is_some_and(|s| s < START)
}

/// Whether some real card has its cable in.
fn cable() -> bool {
    let cards = std::fs::read_dir("/sys/class/net").into_iter().flatten();
    cards.flatten().any(|card| {
        let card = card.path();
        card.join("device").exists()
            && std::fs::read_to_string(card.join("carrier")).is_ok_and(|c| c.trim() == "1")
    })
}

impl World for Real {
    fn how(&mut self) -> How {
        let well = still(
            *self.well.lock().unwrap_or_else(PoisonError::into_inner),
            Instant::now(),
        );
        let (name, well) = match names::read(Path::new(STATE)) {
            Ok(name) => (name.map(|n| n.domain), well),
            Err(_) => (Some("Odiseus".into()), Some(false)),
        };
        How {
            name,
            cable: cable(),
            well,
        }
    }

    fn link(&mut self) -> Result<String, String> {
        if let Err(e) = notices::ask(Path::new(notices::DIR)) {
            eprintln!("the devices will not be told: {e}");
        }
        let link = service::panel_link()?;
        // Its timer does it anyway, but later.
        let tell = ["start", "--no-block", "odiseus-care.service"];
        if let Err(e) = run("systemctl", &tell, None, MOMENT) {
            eprintln!("{e}");
        }
        Ok(link)
    }

    fn is_old(&self) -> bool {
        program() != self.program
    }
}

/// `odiseus screen`, on the first console.
pub fn start() -> Result<(), String> {
    let l = Lang::from_code(&std::fs::read_to_string(LANGUAGE).unwrap_or_default());
    let whole = whole().unwrap_or_else(|e| {
        eprintln!("{e}");
        true
    });
    let mut screen = Console::open()?;
    let end = if whole {
        stay(&mut screen, &mut Real::new(), l)
    } else {
        cut(&mut screen, l)
    };
    // It leaves the console as it was, for the programs that come now.
    drop(screen);
    match end {
        Ok(End::Terminal) => terminal(l),
        Ok(End::Updated) => Ok(()),
        Err(Gone) => Err("the screen went away".to_owned()),
    }
}

/// The installation was cut, and what there is starts, but it is not all there.
fn cut(screen: &mut impl Screen, l: Lang) -> Result<End, Gone> {
    let words = [l.t(
        "No terminé de instalarme. Apaga el ordenador, pon el USB y empieza otra vez.",
        "I did not finish moving in. Turn the computer off, put the stick in and start again.",
    )];
    let ask = Page {
        drawing: Drawing::Boat(0.55),
        hint: String::new(),
        ..page(
            l,
            l.t("Me he quedado a medias.", "I was left halfway."),
            words,
            &[],
        )
    };
    loop {
        screen.ask(&ask)?;
    }
}

/// Whether the installation ended. It can be cut just before the disk says so, and then it is said now.
fn whole() -> Result<bool, String> {
    let ask = |args: &[&str]| {
        let said = run(args[0], &args[1..], None, MOMENT).map_err(|e| e.to_string())?;
        Ok::<_, String>(said.stdout.trim().to_owned())
    };
    let part = ask(&["findmnt", "--noheadings", "--output", "SOURCE", "/"])?;
    let of = |what: &str| ask(&["lsblk", "--noheadings", "--nodeps", "--output", what, &part]);
    if of("PARTLABEL")? != HALF {
        return Ok(true);
    }
    if !Path::new(ENDED).exists() {
        return Ok(false);
    }
    let disk = format!("/dev/{}", of("PKNAME")?);
    let args = ["--part-label", &disk, &of("PARTN")?, WHOLE];
    let said = run("sfdisk", &args, None, MOMENT).map_err(|e| e.to_string())?;
    if said.ok() {
        Ok(true)
    } else {
        Err(format!("sfdisk: {}", said.stderr.trim()))
    }
}

/// Whether the password can be chosen here: only if nobody ever did, and Linux says the same. `passwd` does not
/// ask root for the one there was, so with any doubt it is not offered.
fn is_first(never: &Path, status: &str) -> bool {
    never.exists() && status.split(' ').take(2).eq([EXPERT, "L"])
}

/// This program becomes the terminal, and when it ends its service starts the screen again. The programs of
/// Linux ask for the password: it does not go through here.
fn terminal(l: Lang) -> Result<(), String> {
    // What they ask goes to the errors, which are not seen on the screen but in the log.
    let on_screen = |program: &str, args: &[&str]| {
        let out = std::io::stdout().as_fd().try_clone_to_owned();
        let mut command = Command::new(program);
        command.args(args).stderr(out.map_err(|e| e.to_string())?);
        Ok::<_, String>(command)
    };
    let status = run("passwd", &["--status", EXPERT], None, MOMENT);
    let status = status.map(|said| said.stdout).unwrap_or_default();
    if status.split(' ').nth(1) == Some("P") {
        // Somebody chose it in another way.
        let _ = std::fs::remove_file(NEVER);
    }
    if is_first(Path::new(NEVER), &status) {
        println!(
            "{}\n",
            l.t(
                "Elige una contraseña larga. Al escribirla no se ve nada: es normal.",
                "Choose a long password. Nothing is seen while you write it: that is normal.",
            )
        );
        let done = on_screen("passwd", &[EXPERT])?.status();
        if !done.map_err(|e| e.to_string())?.success() {
            println!(
                "\n{}",
                l.t(
                    "No ha cambiado nada. Pulsa Enter para volver.",
                    "Nothing has changed. Press Enter to go back.",
                )
            );
            let _ = std::io::stdin().read_line(&mut String::new());
            return Ok(());
        }
        std::fs::remove_file(NEVER).map_err(|e| e.to_string())?;
    }
    println!(
        "\n{}\n",
        l.t(
            "Escribe tu contraseña para entrar. Para volver a Odiseus, escribe exit.",
            "Write your password to go in. To go back to Odiseus, write exit.",
        )
    );
    Err(on_screen("login", &[EXPERT])?.exec().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::letters::Key;

    /// Presses these keys, and then the screen goes away.
    struct Hands(Vec<Option<char>>, Vec<Page>);

    impl Screen for Hands {
        fn show(&mut self, page: &Page) -> Result<(), Gone> {
            assert!(page.rows() <= 23, "{page:?}");
            self.1.push(page.clone());
            Ok(())
        }
        fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
            self.rest(page, LOOK)?.ok_or(Gone)
        }
        fn rest(&mut self, page: &Page, _: Duration) -> Result<Option<Key>, Gone> {
            self.show(page)?;
            if self.0.is_empty() {
                return Err(Gone);
            }
            Ok(self.0.remove(0).map(|c| match c {
                '\n' => Key::Enter,
                '<' => Key::Esc,
                c => Key::Sign(c),
            }))
        }
    }

    struct Fake(How, Vec<Result<String, String>>, usize);

    impl World for Fake {
        fn how(&mut self) -> How {
            self.0.clone()
        }
        fn link(&mut self) -> Result<String, String> {
            self.2 += 1;
            self.1.remove(0)
        }
        fn is_old(&self) -> bool {
            false
        }
    }

    fn how(name: bool, cable: bool, well: Option<bool>) -> How {
        How {
            name: name.then(|| "marea.duckdns.org".into()),
            cable,
            well,
        }
    }

    /// The pages seen, how many links were made, and whether it ended in the terminal.
    fn after(keys: &str, how: How, links: Vec<Result<String, String>>) -> (Vec<Page>, usize, bool) {
        let mut hands = Hands(
            keys.chars().map(|c| (c != '.').then_some(c)).collect(),
            vec![],
        );
        let mut world = Fake(how, links, 0);
        let done = stay(&mut hands, &mut world, Lang::Es).is_ok();
        (hands.1, world.2, done)
    }

    fn link() -> Result<String, String> {
        // As long as the longest name that DuckDNS gives.
        Ok(format!(
            "https://{}.duckdns.org/#link={}",
            "m".repeat(32),
            "a".repeat(43)
        ))
    }

    #[test]
    fn a_password_that_exists_is_never_changed_here() {
        let t = tempfile::tempdir().unwrap();
        let never = t.path().join("never");
        let locked = "owner L 2026-12-27 0 99999 7 -1\n";
        // Somebody chose one, and then the account was locked.
        assert!(!is_first(&never, locked));
        std::fs::write(&never, "").unwrap();
        assert!(is_first(&never, locked));
        for doubt in [
            "",
            "owner P 2026-12-27",
            "owner NP 2026-12-27",
            "error: L",
            "root L",
        ] {
            assert!(!is_first(&never, doubt), "{doubt}");
        }
    }

    #[test]
    fn it_does_not_say_that_all_is_well_without_knowing() {
        let now = Instant::now();
        assert_eq!(still(Some((true, now)), now + SOON), Some(true));
        assert_eq!(still(Some((true, now)), now + OLD), None);
        assert_eq!(still(None, now), None);
        let t = tempfile::tempdir().unwrap();
        assert_eq!(is_well(t.path()), Some(true));
        // There were apps, and what is known of them is gone.
        std::fs::write(t.path().join(preflight::INSTALLED), "").unwrap();
        assert_eq!(is_well(t.path()), Some(false));
        let _lock = lock::acquire(&t.path().join("lock")).unwrap();
        assert_eq!(is_well(t.path()), None);
    }

    #[test]
    fn a_new_odiseus_takes_its_place() {
        struct Old;
        impl World for Old {
            fn how(&mut self) -> How {
                How::default()
            }
            fn link(&mut self) -> Result<String, String> {
                unreachable!()
            }
            fn is_old(&self) -> bool {
                true
            }
        }
        let mut hands = Hands(vec![], vec![]);
        assert_eq!(stay(&mut hands, &mut Old, Lang::Es), Ok(End::Updated));
    }

    #[test]
    fn it_says_how_it_is() {
        for (how, says) in [
            (how(true, true, Some(true)), "Soy marea. Todo va bien."),
            (how(true, true, Some(false)), "Soy marea. Algo no va bien."),
            (how(true, false, Some(true)), "Soy marea. No tengo red."),
            // It never says that all is well before it looked.
            (how(true, true, None), "Soy marea."),
            (how(false, true, Some(true)), "Ya estoy en casa."),
        ] {
            assert_eq!(greeting(Lang::Es, &how).title, says);
        }
        for (l, well) in [(Lang::Es, false), (Lang::En, false), (Lang::En, true)] {
            for cable in [true, false] {
                let name = Some(format!("{}.duckdns.org", "m".repeat(63)));
                let how = How {
                    name,
                    ..how(true, cable, Some(well))
                };
                // The boat has its highest point in that row, further to the right.
                assert!(greeting(l, &how).title.chars().count() <= 42);
            }
        }
    }

    #[test]
    fn a_link_is_only_made_when_it_is_asked_for() {
        let well = || how(true, true, Some(true));
        // Nobody touches it.
        assert_eq!(after("...", well(), vec![]).1, 0);
        let (seen, made, _) = after("1", well(), vec![link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Coge el móvil.", 1)
        );
        // Another drawing, a key that is nothing, and it is done.
        let (seen, made, _) = after("12x1", well(), vec![link(), link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Soy marea. Todo va bien.", 2)
        );
        // Its time ends.
        let (seen, made, _) = after("1.", well(), vec![link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Soy marea. Todo va bien.", 1)
        );
        let (seen, ..) = after("1", well(), vec![Err("busy".into())]);
        assert_eq!(seen.last().unwrap().title, "No he podido.");
        // Without a name there is no link to ask for.
        assert_eq!(after("1", how(false, true, None), vec![]).1, 0);
    }

    #[test]
    fn the_terminal_is_never_one_key_away() {
        let well = || how(true, true, Some(true));
        for keys in ["2", "2\n", "2<", "21"] {
            assert!(!after(keys, well(), vec![]).2, "{keys}");
        }
        assert!(after("22", well(), vec![]).2);
        assert!(after("12", how(false, true, None), vec![]).2);
    }
}
