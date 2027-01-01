//! The screen of a server that was installed with the stick (spec: docs/specs/usb-install.md, R28 to R30): how it
//! is, adding a device for whoever lost theirs, and a terminal for experts. And before, how it gets its name and
//! its first device (R21 to R27).

use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::install::{HALF, WHOLE};
use crate::letters::{Console, Drawing, Gone, Key, Page, Screen};
use crate::panel::NumberState;
use crate::stick::{Lang, choose, page, picked};
use crate::system::run;
use crate::welcome::{self, Asked, Naming, Step};
use crate::{lock, names, notices, panel, preflight, service};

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
/// Between two tries of what failed. Those of the certificates are counted.
const AGAIN: Duration = Duration::from_secs(20 * 60);
/// Nobody writes any more.
const WRITING: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct How {
    /// The whole name: `sea.duckdns.org`.
    pub name: Option<String>,
    /// It is pointed here, but what comes after was cut or failed.
    pub half: bool,
    /// Somebody can already enter.
    pub devices: bool,
    pub cable: bool,
    /// `None` until it is known.
    pub well: Option<bool>,
}

/// The server. The tests have their own.
pub trait World {
    fn how(&mut self) -> How;
    /// The address that adds a device. All the others are told that it was asked for.
    fn link(&mut self) -> Result<String, String>;
    /// The six digits that a computer writes to add itself. The same is told.
    fn number(&mut self) -> Result<String, String>;
    /// What became of this number.
    fn number_state(&mut self, number: &str) -> NumberState;
    /// The address where the phone gives the name, for the drawing.
    fn code(&mut self, l: Lang) -> Result<String, String>;
    /// The code of 20 signs that a computer gives the name with. The last drawing or code is the only one.
    fn computer_code(&mut self, l: Lang) -> Result<String, String>;
    /// Whether the last one still works.
    fn has_code(&self) -> bool;
    fn step(&self) -> Step;
    /// With what was written here, or to go on with what was left halfway.
    fn begin(&mut self, asked: Option<Asked>);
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
    // Of what was left halfway.
    let mut next = Instant::now();
    loop {
        if world.is_old() && !world.step().is_busy() {
            return Ok(End::Updated);
        }
        let how = world.how();
        let end = match (&how.name, how.devices) {
            _ if world.step().is_busy() => Some(name(screen, world, l, &mut next)?),
            (None, _) if how.cable => Some(name(screen, world, l, &mut next)?),
            (Some(_), false) => Some(enter(screen, world, l)?),
            _ => None,
        };
        match end {
            Some(true) => return Ok(End::Terminal),
            Some(false) => continue,
            None => {}
        }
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
            [l.t(
                "Pero no tengo red. Mira si el cable está bien puesto en el ordenador y en el router.",
                "But I have no network. Look if the cable is well in, at the computer and at the router.",
            )],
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

/// The page with a drawing for the phone.
fn drawing<const N: usize>(
    l: Lang,
    code: &[Vec<bool>],
    title: String,
    words: [String; N],
    options: &[String],
) -> Page {
    Page {
        drawing: Drawing::Code(code.to_vec()),
        ..page(l, title, words, options)
    }
}

/// What the screen shows to give the name: the code for a computer, or the drawing for a phone.
enum Shown {
    Signs(String),
    Drawing(Vec<Vec<bool>>),
}

/// The page of the project, as a person writes it.
const PAGE: &str = "guazo-pixel.github.io/odiseus";

/// R21 to R23, R26, and start-on-a-computer, R1: until there is a name, or no way of having one now. `true` if an
/// expert wants the terminal.
fn name(
    screen: &mut impl Screen,
    world: &mut impl World,
    l: Lang,
    next: &mut Instant,
) -> Result<bool, Gone> {
    let for_experts = l.t("Para expertos", "For experts");
    let mut shown = None;
    // The computer first; they can ask for the phone.
    let mut phone = false;
    // They want another name or key than the ones that were saved.
    let mut other = false;
    let mut until = Instant::now();
    let mut worked = false;
    loop {
        let (how, step) = (world.how(), world.step());
        // First, because the name can be there before what opens with it.
        if step.is_busy() {
            // A drawing is spent; a code is not until the name and the key are right.
            if phone {
                shown = None;
            }
            worked = true;
            // Also after what the phone began: the certificates that fail are counted.
            *next = Instant::now() + AGAIN;
            screen.rest(&busy(l, step), MOMENT / 10)?;
            continue;
        }
        if how.name.is_some() || !how.cable || world.is_old() {
            return Ok(false);
        }
        // It was saved, so there is only to go on with it.
        let ended = std::mem::take(&mut worked) && matches!(step, Step::Failed | Step::Waiting);
        // Nor does it stop trying for ever because they pressed it.
        if ended || Instant::now() >= until {
            other = false;
        }
        if how.half && !other {
            if Instant::now() >= *next {
                *next = Instant::now() + AGAIN;
                world.begin(None);
                continue;
            }
            let words = [if step == Step::NoKey {
                l.t(
                    "DuckDNS ya no acepta la clave de mi nombre. Dame otra, o ponme otro nombre.",
                    "DuckDNS no longer takes the key of my name. Give me another one, or another name.",
                )
            } else {
                l.t(
                    "Ya tengo nombre, pero no he podido terminar. **Lo intento yo solo cada 20 minutos.** Mira que haya internet.",
                    "I have a name, but I could not finish. **I try again by myself every 20 minutes.** Check that there is internet.",
                )
            }];
            let options = [
                l.t("Probar ahora", "Try now"),
                l.t("Usar otro nombre o clave", "Use another name or key"),
                for_experts.clone(),
            ];
            let title = l.t("Me falta poco.", "I am nearly there.");
            let mut ask = page(l, title, words, &options);
            ask.chosen = Some(usize::from(step == Step::NoKey));
            match screen.rest(&ask, LOOK)?.and_then(|key| picked(&ask, key)) {
                Some(Some(0)) => *next = Instant::now(),
                Some(Some(1)) => (other, until) = (true, Instant::now() + AGAIN),
                Some(Some(_)) if terminal_now(screen, world, l)? => return Ok(true),
                _ => {}
            }
            continue;
        }
        if shown.is_none() || !world.has_code() {
            let made = if phone {
                world
                    .code(l)
                    .and_then(|link| code(&link))
                    .map(Shown::Drawing)
            } else {
                world.computer_code(l).map(Shown::Signs)
            };
            shown = match made {
                Ok(made) => Some(made),
                Err(why) => {
                    eprintln!("{why}");
                    None
                }
            };
        }
        let Some(what) = &shown else {
            let words = [l.t(
                "El router todavía no me deja entrar en la red. Sigo probando yo solo.",
                "The router does not let me into the network yet. I keep trying by myself.",
            )];
            let title = l.t("Ya estoy en casa.", "I am home.");
            let ask = page(l, title, words, std::slice::from_ref(&for_experts));
            let key = screen.rest(&ask, LOOK)?;
            if let Some(Some(Some(_))) = key.map(|key| picked(&ask, key))
                && terminal_now(screen, world, l)?
            {
                return Ok(true);
            }
            continue;
        };
        let problem = match step {
            Step::NoName => Some(l.t("No encuentro ese nombre.", "I can't find that name.")),
            Step::NoKey => Some(l.t("La clave no es esa.", "That is not the key.")),
            Step::NoInternet => Some(l.t("No llego a internet.", "I can't reach the internet.")),
            Step::Failed => Some(l.t("No he podido terminar.", "I could not finish.")),
            _ => None,
        };
        let ask = match what {
            Shown::Signs(signs) => {
                // With the same code, the browser still has it and the name.
                let first = if problem.is_some() {
                    l.t(
                        "Vuelve al ordenador y pruébalo otra vez.",
                        "Go back to the computer and try again.",
                    )
                } else {
                    l.t(
                        "Allí se me maneja mejor.",
                        "I am easier to look after there.",
                    )
                };
                let words = [
                    first,
                    l.t("Abre esta página:", "Open this page:"),
                    format!("**{PAGE}**"),
                    l.t("y escribe este código:", "and write this code:"),
                    String::new(),
                    format!("**{signs}**"),
                    String::new(),
                    l.t(
                        "Vale 30 minutos y una sola vez.",
                        "It works once, for 30 minutes.",
                    ),
                ];
                let options = [
                    l.t("Hacer otro código", "Make another code"),
                    l.t("Prefiero el móvil", "I prefer the phone"),
                    for_experts.clone(),
                ];
                let title =
                    problem.unwrap_or_else(|| l.t("Ve a tu ordenador.", "Go to your computer."));
                page(l, title, words, &options)
            }
            Shown::Drawing(code) => {
                let words = [
                    l.t(
                        "Apunta con la cámara a este dibujo.",
                        "Point the camera at this drawing.",
                    ),
                    l.t(
                        "Vale 30 minutos y una sola vez.",
                        "It works once, for 30 minutes.",
                    ),
                ];
                let options = [
                    l.t("Hacer otro dibujo", "Make another one"),
                    l.t("No me funciona", "It does not work"),
                    l.t("Prefiero el ordenador", "I prefer the computer"),
                    for_experts.clone(),
                ];
                let title = problem.unwrap_or_else(|| l.t("Coge el móvil.", "Take your phone."));
                drawing(l, code, title, words, &options)
            }
        };
        let chosen = screen.rest(&ask, LOOK)?.and_then(|key| picked(&ask, key));
        match (chosen, phone) {
            (Some(None), _) => other = false,
            (Some(Some(0)), _) => shown = None,
            (Some(Some(1)), false) | (Some(Some(2)), true) => (phone, shown) = (!phone, None),
            (Some(Some(1)), true) => {
                let asked = write(screen, l)?;
                // The phone can have done it meanwhile.
                if let Some(asked) = asked.filter(|_| world.how().name.is_none()) {
                    world.begin(Some(asked));
                }
            }
            (Some(Some(_)), _) if terminal_now(screen, world, l)? => return Ok(true),
            _ => {}
        }
    }
}

/// Not if the phone brought the name meanwhile: this program would leave the work halfway.
fn terminal_now(screen: &mut impl Screen, world: &mut impl World, l: Lang) -> Result<bool, Gone> {
    Ok(expert(screen, l)? && !world.step().is_busy())
}

fn busy(l: Lang, step: Step) -> Page {
    let (title, words) = if step == Step::Trying {
        (
            l.t("Estoy probando el nombre.", "I am trying the name."),
            l.t("Son unos segundos.", "It takes some seconds."),
        )
    } else {
        (
            l.t("Ya tengo nombre.", "I have a name."),
            l.t(
                "Me estoy preparando. Tardo unos minutos: **no apagues el ordenador.**",
                "I am getting ready. It takes some minutes: **don't turn the computer off.**",
            ),
        )
    };
    Page {
        hint: l.t(
            "No hace falta que toques nada",
            "You don't need to touch anything",
        ),
        ..page(l, title, [words], &[])
    }
}

/// R27. What is written, or `None` to go back to the phone.
fn write(screen: &mut impl Screen, l: Lang) -> Result<Option<Asked>, Gone> {
    let words = [l.t(
        "Entra en **duckdns.org** con otro aparato y copia de allí las dos cosas. A la clave la llaman token.",
        "Go to **duckdns.org** on another device and copy the two things from there. They call the key token.",
    )];
    let mut ask = Page {
        fields: vec![
            (l.t("Nombre", "Name"), String::new()),
            (l.t("Clave", "Key"), String::new()),
        ],
        hint: l.t(
            "Enter sigue, Esc vuelve atrás",
            "Enter goes on, Esc goes back",
        ),
        ..page(l, l.t("Escríbelo aquí.", "Write it here."), words, &[])
    };
    loop {
        // What was written does not stay on the screen for ever.
        let Some(key) = screen.rest(&ask, WRITING)? else {
            return Ok(None);
        };
        let text = &mut ask.fields[ask.field].1;
        match key {
            Key::Enter if text.is_empty() => {}
            Key::Enter if ask.field == 0 => ask.field = 1,
            Key::Enter => {
                let [name, key] = [0, 1].map(|i| std::mem::take(&mut ask.fields[i].1));
                return Ok(Some(Asked { name, key }));
            }
            Key::Esc if ask.field == 0 => return Ok(None),
            Key::Esc => ask.field = 0,
            Key::Back => {
                text.pop();
            }
            // Neither of the two has capitals. A name can be longer than the page, but nobody writes one so.
            Key::Sign(c) if text.len() < 36 && (c.is_ascii_alphanumeric() || "-.".contains(c)) => {
                text.push(c.to_ascii_lowercase());
            }
            _ => {}
        }
    }
}

/// One way in, as it was made and until when it works.
enum Way {
    Number(String),
    Drawing(Vec<Vec<bool>>),
}

/// A number for a computer, or the drawing for a phone. Never both: the last one cancels the other.
fn way(world: &mut impl World, phone: bool) -> Option<(Way, Instant)> {
    let made = if phone {
        world.link().and_then(|link| code(&link)).map(Way::Drawing)
    } else {
        world.number().map(Way::Number)
    };
    match made {
        Ok(way) => Some((way, Instant::now() + LINK_LIFE)),
        Err(why) => {
            eprintln!("{why}");
            None
        }
    }
}

/// The name of the server, and the number to write there, in two groups of three.
fn number_words(l: Lang, how: &How, number: &str, on: String) -> [String; 10] {
    let name = how.name.clone().unwrap_or_default();
    let (first, last) = number.split_at(number.len().min(3));
    [
        on,
        String::new(),
        // With it, or a browser may go first without the padlock, where anybody answers.
        format!("**https://{name}**"),
        String::new(),
        l.t("y escribe este número:", "and write this number:"),
        String::new(),
        format!("**{first} {last}**"),
        String::new(),
        l.t(
            "Vale 15 minutos y una sola vez.",
            "It works once, for 15 minutes.",
        ),
        l.t(
            "**Quien lo use podrá verlo y cambiarlo todo.**",
            "**Whoever uses it can see and change everything.**",
        ),
    ]
}

/// R25 of usb-install, and start-on-a-computer, R7 to R9: the first device. `true` if an expert
/// wants the terminal.
fn enter(screen: &mut impl Screen, world: &mut impl World, l: Lang) -> Result<bool, Gone> {
    let (mut phone, mut wanted) = (false, true);
    let mut shown: Option<(Way, Instant)> = None;
    loop {
        let how = world.how();
        if how.name.is_none() || how.devices || world.is_old() {
            return Ok(false);
        }
        if wanted {
            shown = way(world, phone);
            wanted = shown.is_none();
        }
        let options = [
            if phone {
                l.t("Hacer otro dibujo", "Make another one")
            } else {
                l.t("Hacer otro número", "Make another one")
            },
            if phone {
                l.t("Prefiero el ordenador", "I prefer the computer")
            } else {
                l.t("Prefiero el móvil", "I prefer the phone")
            },
            l.t("Para expertos", "For experts"),
        ];
        let title = l.t("Ya tengo nombre.", "I have a name.");
        let over = |words: String, title: String| page(l, title, [words], &options);
        let ask = match &shown {
            Some((Way::Drawing(code), end)) if Instant::now() < *end => {
                let words = [
                    l.t(
                        "Para entrar por primera vez, apunta con la cámara a este dibujo.",
                        "To come in for the first time, point the camera at this drawing.",
                    ),
                    l.t(
                        "Vale 15 minutos y una sola vez.",
                        "It works once, for 15 minutes.",
                    ),
                ];
                drawing(l, code, title, words, &options)
            }
            // Not a new one by itself: whoever sees it can enter.
            Some((Way::Drawing(_), _)) => over(
                l.t(
                    "Han pasado los 15 minutos y no ha entrado nadie.",
                    "The 15 minutes are over and nobody came in.",
                ),
                l.t("Este dibujo ya no vale.", "This drawing no longer works."),
            ),
            Some((Way::Number(number), end)) => {
                let gone = || l.t("Este número ya no vale.", "This number no longer works.");
                match world.number_state(number) {
                    NumberState::Alive if Instant::now() < *end => {
                        let on = l.t("En tu ordenador, abre:", "On your computer, open:");
                        page(l, title, number_words(l, &how, number, on), &options)
                    }
                    NumberState::Used if Instant::now() < *end => over(
                        l.t(
                            "Ya han escrito el número. Guarda allí tu entrada. Si no has sido tú, haz otro.",
                            "The number was written. Save your way in there. If it was not you, make another one.",
                        ),
                        l.t("Sigue en tu ordenador.", "Go on at your computer."),
                    ),
                    NumberState::Cancelled => over(
                        l.t(
                            "Lo han escrito mal cinco veces.",
                            "It was written wrong five times.",
                        ),
                        gone(),
                    ),
                    _ => over(
                        l.t(
                            "Han pasado los 15 minutos, o se ha pedido otra forma de entrar.",
                            "The 15 minutes are over, or another way in was asked for.",
                        ),
                        gone(),
                    ),
                }
            }
            None => over(
                l.t(
                    "Me falta un momento. Sigo probando yo solo.",
                    "I need a moment. I keep trying by myself.",
                ),
                title,
            ),
        };
        match screen.rest(&ask, LOOK)?.and_then(|key| picked(&ask, key)) {
            Some(Some(0)) => wanted = true,
            Some(Some(1)) => (phone, wanted) = (!phone, true),
            Some(Some(_)) if expert(screen, l)? => return Ok(true),
            _ => {}
        }
    }
}

/// R29 of usb-install, and start-on-a-computer, R12.
fn add(screen: &mut impl Screen, world: &mut impl World, l: Lang) -> Result<(), Gone> {
    let mut phone = false;
    loop {
        let Some((made, end)) = way(world, phone) else {
            let words = [l.t(
                "Ahora no puedo. Espera un minuto y prueba otra vez.",
                "I can't now. Wait a minute and try again.",
            )];
            let title = l.t("No he podido.", "I could not.");
            choose(screen, &page(l, title, words, &[l.t("Volver", "Back")]))?;
            return Ok(());
        };
        let options = [
            l.t("Ya lo he hecho", "I have done it"),
            if phone {
                l.t("Hacer otro dibujo", "Make another one")
            } else {
                l.t("Hacer otro número", "Make another one")
            },
            if phone {
                l.t("Prefiero el ordenador", "I prefer the computer")
            } else {
                l.t("Prefiero el móvil", "I prefer the phone")
            },
        ];
        let next = loop {
            let how = world.how();
            let ask = match &made {
                Way::Drawing(code) => {
                    let words = [
                        l.t(
                            "Apunta con la cámara a este dibujo.",
                            "Point the camera at this drawing.",
                        ),
                        l.t(
                            "Vale 15 minutos y una sola vez. **Quien lo use podrá verlo y cambiarlo todo.**",
                            "It works once, for 15 minutes. **Whoever uses it can see and change everything.**",
                        ),
                    ];
                    let title = l.t("Coge el móvil.", "Take your phone.");
                    drawing(l, code, title, words, &options)
                }
                Way::Number(number) => {
                    let title = l.t("Añade un ordenador.", "Add a computer.");
                    match world.number_state(number) {
                        NumberState::Used => page(
                            l,
                            title,
                            [l.t("Ya lo han escrito.", "It has been written.")],
                            &options,
                        ),
                        NumberState::Cancelled => page(
                            l,
                            title,
                            [l.t(
                                "Lo han escrito mal cinco veces. Ya no vale.",
                                "It was written wrong five times. It no longer works.",
                            )],
                            &options,
                        ),
                        NumberState::Gone => page(
                            l,
                            title,
                            [l.t("Este número ya no vale.", "This number no longer works.")],
                            &options,
                        ),
                        NumberState::Alive => {
                            let on = l.t("En él, abre:", "There, open:");
                            page(l, title, number_words(l, &how, number, on), &options)
                        }
                    }
                }
            };
            // An old one is not left there for somebody who will not manage to enter.
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break None;
            }
            // The number is looked at again: five wrong ones cancel it.
            let wait = match made {
                Way::Number(_) => left.min(LOOK),
                Way::Drawing(_) => left,
            };
            match screen.rest(&ask, wait)? {
                None if matches!(made, Way::Number(_)) => {}
                None => break None,
                Some(key) => match picked(&ask, key) {
                    Some(None | Some(0)) => break None,
                    Some(Some(n)) => break Some(n),
                    None => {}
                },
            }
        };
        match next {
            None => return Ok(()),
            Some(2) => phone = !phone,
            Some(_) => {}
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
    naming: Naming,
    /// Whether the panel opened by its name, once. What comes before that can be cut.
    opened: bool,
    /// Only while there is no name.
    door: Option<welcome::Door>,
}

fn program() -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(service::PROGRAM).ok().map(|m| m.ino())
}

impl Real {
    /// The page at home, which is opened again if the router gave another address.
    fn door_open(&mut self, l: Lang) -> Result<&welcome::Door, String> {
        if self.door.as_ref().is_none_or(welcome::Door::is_old) {
            // First the one before leaves its place.
            self.door = None;
            self.door = Some(welcome::Door::open(&self.naming, l)?);
        }
        Ok(self.door.as_ref().ok_or("it was just made")?)
    }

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
            naming: Naming::new(Arc::new(welcome::work)),
            opened: false,
            door: None,
        }
    }
}

/// Makes a way in, and tells all the devices that it was asked for (R29 of usb-install).
fn telling(make: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    if let Err(e) = notices::ask(Path::new(notices::DIR)) {
        eprintln!("the devices will not be told: {e}");
    }
    let made = make()?;
    // Its timer does it anyway, but later.
    let tell = ["start", "--no-block", "odiseus-care.service"];
    if let Err(e) = run("systemctl", &tell, None, MOMENT) {
        eprintln!("{e}");
    }
    Ok(made)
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
        let how = How {
            cable: cable(),
            devices: true,
            half: false,
            name: None,
            well,
        };
        let name = match names::read(Path::new(STATE)) {
            Ok(None) => return how,
            Ok(Some(name)) if name.stage == names::Stage::Getting => {
                return How { half: true, ..how };
            }
            Ok(Some(name)) => {
                let file = Path::new(service::PANEL_FILE);
                // It was changing it for another one, and that was cut.
                if name.stage == names::Stage::Leaving && !panel::has_devices(file, &name.domain) {
                    return How { half: true, ..how };
                }
                name.domain
            }
            Err(_) => {
                return How {
                    name: Some("Odiseus".into()),
                    well: Some(false),
                    ..how
                };
            }
        };
        let devices = panel::has_devices(Path::new(service::PANEL_FILE), &name);
        if !devices && !self.opened {
            self.opened = !self.naming.step().is_busy() && names::panel_opens(&name);
            if !self.opened {
                return How { half: true, ..how };
            }
        }
        self.door = None;
        How {
            devices,
            name: Some(name),
            ..how
        }
    }

    fn code(&mut self, l: Lang) -> Result<String, String> {
        let naming = self.naming.clone();
        self.door_open(l)?.code(&naming, l)
    }

    fn computer_code(&mut self, l: Lang) -> Result<String, String> {
        {
            let naming = self.naming.clone();
            self.door_open(l)?.computer_code(&naming)
        }
    }

    fn has_code(&self) -> bool {
        self.naming.has_code() && self.door.as_ref().is_some_and(|door| !door.is_old())
    }

    fn step(&self) -> Step {
        self.naming.step()
    }

    fn begin(&mut self, asked: Option<Asked>) {
        self.naming.start(asked);
    }

    fn link(&mut self) -> Result<String, String> {
        telling(service::panel_link)
    }

    fn number(&mut self) -> Result<String, String> {
        telling(|| service::panel_number().map(|(number, _)| number))
    }

    fn number_state(&mut self, number: &str) -> NumberState {
        // A doubt does not take the number away from the screen.
        service::panel_number_state(number).unwrap_or(NumberState::Alive)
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

    #[derive(Default)]
    struct Fake {
        how: How,
        links: Vec<Result<String, String>>,
        numbers: Vec<Result<String, String>>,
        made: usize,
        step: Option<Step>,
        begun: Vec<String>,
        /// What became of the number; alive if nothing is said.
        became: Option<NumberState>,
        /// What there is after it is asked for a name.
        then: Option<How>,
    }

    impl World for Fake {
        fn how(&mut self) -> How {
            self.how.clone()
        }
        fn link(&mut self) -> Result<String, String> {
            self.made += 1;
            self.links.remove(0)
        }
        fn computer_code(&mut self, _: Lang) -> Result<String, String> {
            self.made += 1;
            Ok("0004 S4HM ASW9 NF6Y Y093".into())
        }
        fn number(&mut self) -> Result<String, String> {
            self.made += 1;
            self.numbers.remove(0)
        }
        fn number_state(&mut self, _: &str) -> NumberState {
            self.became.unwrap_or(NumberState::Alive)
        }
        fn code(&mut self, _: Lang) -> Result<String, String> {
            self.made += 1;
            Ok(format!(
                "https://guazo-pixel.github.io/odiseus/name/#es/192.168.100.100/{}",
                "a".repeat(43)
            ))
        }
        fn has_code(&self) -> bool {
            true
        }
        fn step(&self) -> Step {
            self.step.unwrap_or(Step::Waiting)
        }
        fn begin(&mut self, asked: Option<Asked>) {
            let asked = asked.map(|a| format!("{} {}", a.name, a.key));
            self.begun.push(asked.unwrap_or_default());
            self.how = self.then.take().unwrap_or(self.how.clone());
        }
        fn is_old(&self) -> bool {
            false
        }
    }

    fn how(name: bool, cable: bool, well: Option<bool>) -> How {
        How {
            name: name.then(|| "marea.duckdns.org".into()),
            devices: true,
            half: false,
            cable,
            well,
        }
    }

    fn number() -> Result<String, String> {
        Ok("482719".into())
    }

    /// The pages seen, how many ways in were made, and whether it ended in the terminal.
    fn after(keys: &str, how: How, links: Vec<Result<String, String>>) -> (Vec<Page>, usize, bool) {
        after_with(keys, how, links, vec![number(), number(), number()])
    }

    fn after_with(
        keys: &str,
        how: How,
        links: Vec<Result<String, String>>,
        numbers: Vec<Result<String, String>>,
    ) -> (Vec<Page>, usize, bool) {
        let mut hands = Hands(
            keys.chars().map(|c| (c != '.').then_some(c)).collect(),
            vec![],
        );
        let mut world = Fake {
            how,
            links,
            numbers,
            ..Fake::default()
        };
        let done = stay(&mut hands, &mut world, Lang::Es).is_ok();
        (hands.1, world.made, done)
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
            fn computer_code(&mut self, _: Lang) -> Result<String, String> {
                unreachable!()
            }
            fn number(&mut self) -> Result<String, String> {
                unreachable!()
            }
            fn number_state(&mut self, _: &str) -> NumberState {
                unreachable!()
            }
            fn code(&mut self, _: Lang) -> Result<String, String> {
                unreachable!()
            }
            fn has_code(&self) -> bool {
                unreachable!()
            }
            fn step(&self) -> Step {
                Step::Waiting
            }
            fn begin(&mut self, _: Option<Asked>) {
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
    fn a_way_in_is_only_made_when_it_is_asked_for() {
        let well = || how(true, true, Some(true));
        // Nobody touches it.
        assert_eq!(after("...", well(), vec![]).1, 0);
        let (seen, made, _) = after("1", well(), vec![]);
        let page = seen.last().unwrap();
        assert_eq!((page.title.as_str(), made), ("Añade un ordenador.", 1));
        assert!(page.words.contains(&"**482 719**".to_owned()), "{page:?}");
        assert!(
            page.words
                .contains(&"**https://marea.duckdns.org**".to_owned())
        );
        // The drawing is for the phone, and then another one, and it is done.
        let (seen, made, _) = after("132x1", well(), vec![link(), link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Soy marea. Todo va bien.", 3)
        );
        let (seen, made, _) = after("13", well(), vec![link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Coge el móvil.", 2)
        );
        let (seen, ..) = after_with("1", well(), vec![], vec![Err("busy".into())]);
        assert_eq!(seen.last().unwrap().title, "No he podido.");
        // Without a network there is nothing to ask for.
        assert_eq!(after("1", how(false, false, None), vec![]).1, 0);
    }

    #[test]
    fn the_pages_of_the_number_fit_in_both_languages() {
        for l in [Lang::Es, Lang::En] {
            for devices in [false, true] {
                for became in [
                    NumberState::Alive,
                    NumberState::Used,
                    NumberState::Cancelled,
                    NumberState::Gone,
                ] {
                    let keys = if devices {
                        vec![Some('1'), None]
                    } else {
                        vec![None]
                    };
                    // `Hands` fails if a page does not fit.
                    let mut hands = Hands(keys, vec![]);
                    let how = How {
                        name: Some(format!("{}.duckdns.org", "m".repeat(32))),
                        devices,
                        ..how(true, true, Some(true))
                    };
                    let mut world = Fake {
                        how,
                        numbers: vec![number()],
                        became: Some(became),
                        ..Fake::default()
                    };
                    let _ = stay(&mut hands, &mut world, l);
                    assert_eq!(world.made, 1);
                }
            }
        }
    }

    #[test]
    fn the_pages_of_the_code_fit_in_both_languages() {
        let steps = [Step::Waiting, Step::NoName, Step::NoKey, Step::NoInternet];
        for l in [Lang::Es, Lang::En] {
            for step in steps {
                // `Hands` fails if a page does not fit.
                let mut hands = Hands(vec![None], vec![]);
                let mut world = Fake {
                    how: how(false, true, None),
                    step: Some(step),
                    ..Fake::default()
                };
                let _ = stay(&mut hands, &mut world, l);
                assert!(!hands.1.is_empty());
            }
        }
    }

    #[test]
    fn five_wrong_ones_and_the_screen_says_so() {
        let mut hands = Hands(vec![Some('1'), None], vec![]);
        let mut world = Fake {
            how: how(true, true, Some(true)),
            numbers: vec![number()],
            became: Some(NumberState::Cancelled),
            ..Fake::default()
        };
        let _ = stay(&mut hands, &mut world, Lang::Es);
        let page = hands.1.last().unwrap();
        assert!(page.words[0].contains("cinco veces"), "{page:?}");
        // No other one by itself.
        assert_eq!(world.made, 1);
    }

    #[test]
    fn the_first_device_is_a_computer_with_a_number_unless_the_phone_is_chosen() {
        let first = || How {
            devices: false,
            ..how(true, true, None)
        };
        let (seen, made, _) = after("..", first(), vec![]);
        assert_eq!((seen[0].title.as_str(), made), ("Ya tengo nombre.", 1));
        assert_eq!(seen[0].words[0], "En tu ordenador, abre:");
        assert!(seen[0].words.contains(&"**482 719**".to_owned()));
        // The phone, and back.
        let (seen, made, _) = after("22", first(), vec![link()]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Ya tengo nombre.", 3)
        );
        assert!(
            seen.last()
                .unwrap()
                .words
                .contains(&"**482 719**".to_owned())
        );
        // It is made again by itself only if it could not.
        let (_, made, _) = after_with("..", first(), vec![], vec![Err("busy".into()), number()]);
        assert_eq!(made, 2);
    }

    #[test]
    fn the_terminal_is_never_one_key_away() {
        let well = || how(true, true, Some(true));
        for keys in ["2", "2\n", "2<", "21"] {
            assert!(!after(keys, well(), vec![]).2, "{keys}");
        }
        assert!(after("22", well(), vec![]).2);
        assert!(after("12", how(false, false, None), vec![]).2);
        // Nor before it has a name, or a device.
        assert!(!after("3", how(false, true, None), vec![]).2);
        assert!(after("32", how(false, true, None), vec![]).2);
        let empty = || How {
            devices: false,
            ..well()
        };
        assert!(!after("3", empty(), vec![]).2);
        assert!(after("32", empty(), vec![]).2);
    }

    #[test]
    fn from_no_name_to_the_first_device() {
        // It stays there without a key, and makes another one when it is asked for.
        let (seen, made, _) = after("...", how(false, true, None), vec![]);
        assert_eq!((seen[0].title.as_str(), made), ("Ve a tu ordenador.", 1));
        assert!(
            seen[0]
                .words
                .contains(&"**0004 S4HM ASW9 NF6Y Y093**".to_owned())
        );
        assert_eq!(after("1", how(false, true, None), vec![]).1, 2);
        // The phone, and back to the computer.
        let (seen, made, _) = after("2.", how(false, true, None), vec![]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Coge el móvil.", 2)
        );
        let (seen, made, _) = after("23.", how(false, true, None), vec![]);
        assert_eq!(
            (seen.last().unwrap().title.as_str(), made),
            ("Ve a tu ordenador.", 3)
        );
    }

    #[test]
    fn it_is_written_with_the_keyboard() {
        let run = |keys: &str| {
            let mut hands = Hands(keys.chars().map(Some).collect(), vec![]);
            let mut world = Fake {
                how: how(false, true, None),
                then: Some(how(true, true, Some(true))),
                ..Fake::default()
            };
            let _ = stay(&mut hands, &mut world, Lang::Es);
            (world.begun, hands.1)
        };
        let (begun, seen) = run("22\nMAR?EA\n0A-1\n");
        assert_eq!(begun, ["marea 0a-1"]);
        assert_eq!(seen.last().unwrap().title, "Soy marea. Todo va bien.");
        // Going back, to correct the name and to leave.
        assert_eq!(run("22MAREA\n<S\n1\n").0, ["mareas 1"]);
        assert!(run("22MAREA<").0.is_empty());
    }

    #[test]
    fn what_was_left_halfway_goes_on_by_itself() {
        let half = How {
            half: true,
            ..how(false, true, None)
        };
        let mut hands = Hands(vec![None, Some('1')], vec![]);
        let mut world = Fake {
            how: half,
            ..Fake::default()
        };
        let _ = stay(&mut hands, &mut world, Lang::Es);
        // Once when it starts, and again because it was asked.
        assert_eq!(world.begun, ["", ""]);
        assert_eq!(hands.1[0].title, "Me falta poco.");
        // While it works, no key does anything.
        let mut hands = Hands("123\n".chars().map(Some).collect(), vec![]);
        world.step = Some(Step::Working);
        assert!(stay(&mut hands, &mut world, Lang::Es).is_err());
        assert_eq!(world.begun.len(), 2);
        // Another name, when its key no longer works: Enter is for that.
        let mut hands = Hands("\n22SEA\n1\n".chars().map(Some).collect(), vec![]);
        world.step = Some(Step::NoKey);
        world.begun.clear();
        let _ = stay(&mut hands, &mut world, Lang::Es);
        assert_eq!(world.begun, ["", "sea 1"]);
        assert!(hands.1[0].words[0].contains("clave"));
        assert_eq!(hands.1[1].title, "La clave no es esa.");
        // Also after it failed for something else.
        let mut hands = Hands(vec![Some('2'), None], vec![]);
        world.step = Some(Step::Failed);
        let _ = stay(&mut hands, &mut world, Lang::Es);
        assert_eq!(hands.1[1].options[0], "Hacer otro código");
    }
}
