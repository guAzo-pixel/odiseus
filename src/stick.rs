//! The questions of the stick: from the first hello to the disk that is going to be erased
//! (docs/specs/usb-install.md, R4 to R12). **Nothing here writes on a disk**: that is `install`.

use std::time::Duration;

use crate::computer::{self, Against, Blank, Cable, Cannot, Judged, Kind, Ours, Seen};
use crate::drawn::Any;
use crate::letters::{Drawing, Gone, Key, Page, Screen, Thing};
use crate::moving;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    /// The same thing in both languages.
    pub fn t(self, es: &str, en: &str) -> String {
        if self == Self::Es { es } else { en }.to_owned()
    }

    pub fn code(self) -> &'static str {
        if self == Self::Es { "es" } else { "en" }
    }

    pub fn from_code(code: &str) -> Self {
        // In the stick, the rest of the file only says what it is.
        if code.split_whitespace().next() == Some("en") {
            Self::En
        } else {
            Self::Es
        }
    }

    fn word(self) -> &'static str {
        if self == Self::Es { "BORRAR" } else { "ERASE" }
    }
}

/// What the questions need from the computer. The tests have their own.
pub trait World {
    fn look(&mut self) -> Result<Seen, String>;
    fn online(&mut self) -> bool;
}

struct Real;

impl World for Real {
    fn look(&mut self) -> Result<Seen, String> {
        computer::look()
    }

    fn online(&mut self) -> bool {
        online()
    }
}

/// Where Ubuntu is downloaded from. The cable can take some seconds after it is plugged in.
pub fn online() -> bool {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .build();
    let there = |how: &str| {
        let url = format!("{how}://cloud-images.ubuntu.com/");
        agent.head(&url).call().ok()
    };
    (0..5).any(|i| {
        std::thread::sleep(Duration::from_secs(2 * i.min(1)));
        if there("https").is_some() {
            return true;
        }
        // An old computer can have lost its clock, and then no certificate is good. What is downloaded
        // is proved by its signature, not by this.
        if let Some(date) = there("http").and_then(|a| a.header("Date").map(String::from)) {
            let _ = crate::system::run("date", &["--set", &date], None, Duration::from_secs(5));
        }
        there("https").is_some()
    })
}

thread_local! {
    /// Whether another try already erased a disk, since the computer was turned on.
    pub static ERASED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Always true, also after a try that was left halfway.
pub fn nothing_erased(l: Lang) -> String {
    if ERASED.get() {
        l.t(
            "Esta vez no he borrado nada.",
            "This time I have erased nothing.",
        )
    } else {
        l.t("No he borrado nada.", "I have erased nothing.")
    }
}

/// `odiseus stick start`, on the first console.
pub fn start() -> Result<(), String> {
    // The program that prepares the stick leaves the language in it.
    let code = std::fs::read_to_string("/run/live/medium/odiseus-language").unwrap_or_default();
    let mut screen = Any::open(&waking(Lang::from_code(&code)))?;
    let mut all = || -> Result<(), Gone> {
        let l = language(&mut screen, Lang::from_code(&code))?;
        loop {
            let (disk, seen) = ask(&mut screen, &mut Real, l)?;
            moving::move_in(&mut screen, l, &mut moving::Real::new(disk, &seen, l))?;
        }
    };
    all().map_err(|_| "the screen went away".to_owned())
}

fn waking(l: Lang) -> Page {
    Page {
        title: l.t("Me estoy despertando.", "I am waking up."),
        words: vec![l.t(
            "Dame un momento. No toques nada.",
            "Give me a moment. Don't touch anything.",
        )],
        hint: l.t(
            "No hace falta que toques nada",
            "You don't need to touch anything",
        ),
        drawing: Drawing::Boat(0.31),
        ..Page::default()
    }
}

/// Asks everything. It ends only with a disk whose button was pressed and whose word was written, and
/// all that was seen then.
pub fn ask(
    screen: &mut impl Screen,
    world: &mut impl World,
    l: Lang,
) -> Result<(Judged, Seen), Gone> {
    loop {
        screen.show(&waking(l))?;
        let seen = match world.look() {
            Ok(seen) => seen,
            Err(why) => {
                eprintln!("{why}");
                let words = [
                    l.t(
                        "Apaga el ordenador y vuelve a encenderlo.",
                        "Turn the computer off and on again.",
                    ),
                    nothing_erased(l),
                ];
                let title = l.t("No puedo mirar los discos.", "I can't look at the disks.");
                choose(
                    screen,
                    &page(l, title, words, &[l.t("Mirar otra vez", "Look again")]),
                )?;
                continue;
            }
        };
        if let Some((problem, help)) = problem(l, &seen, || world.online()) {
            // The first option looks again; the second explains, and comes back to the same place.
            while choose(screen, &problem)? == Some(1) {
                choose(screen, &help)?;
            }
            continue;
        }
        if choose(screen, &greeting(l, &seen))?.is_none() {
            continue;
        }
        if !again(screen, l, &seen)? {
            continue;
        }
        if let Some(disk) = pick(screen, l, &seen)? {
            return Ok((disk, seen));
        }
    }
}

/// R19: when Odiseus already lives here, whether to lose what it keeps.
fn again(screen: &mut impl Screen, l: Lang, seen: &Seen) -> Result<bool, Gone> {
    if !seen.disks.iter().any(|d| d.disk.ours == Some(Ours::Whole)) {
        return Ok(true);
    }
    let words = [l.t(
        "Ya estoy instalado en este ordenador. Si empezamos otra vez, **se pierden las fotos y los archivos** que me diste.",
        "I am already installed on this computer. If we start again, **the photos and files are lost** that you gave me.",
    )];
    let options = [
        l.t("Dejarlo como está", "Leave it as it is"),
        l.t("Empezar de cero", "Start from scratch"),
    ];
    let title = l.t("Aquí ya vivo yo.", "I already live here.");
    if choose(screen, &page(l, title, words, &options))? == Some(1) {
        return Ok(true);
    }
    let words = [
        l.t(
            "Saca el USB. Después apaga el ordenador y vuelve a encenderlo.",
            "Take the stick out. Then turn the computer off and on again.",
        ),
        l.t(
            "Me encontrarás como siempre, con todas tus cosas.",
            "You will find me as always, with all your things.",
        ),
    ];
    let title = if ERASED.get() {
        l.t("Lo dejo como está.", "I leave it as it is.")
    } else {
        l.t("No he tocado nada.", "I have touched nothing.")
    };
    choose(screen, &page(l, title, words, &[l.t("Volver", "Back")]))?;
    Ok(false)
}

fn language(screen: &mut impl Screen, first: Lang) -> Result<Lang, Gone> {
    let langs = match first {
        Lang::Es => [Lang::Es, Lang::En],
        Lang::En => [Lang::En, Lang::Es],
    };
    let names = langs.map(|l| if l == Lang::Es { "Español" } else { "English" }.to_owned());
    let page = page(
        first,
        first.t("Hola. Soy Odiseus.", "Hello. I am Odiseus."),
        [first.t("¿En qué idioma hablamos?", "Which language shall we speak?")],
        &names,
    );
    screen.speak(first.code());
    loop {
        if let Some(i) = choose(screen, &page)? {
            screen.speak(langs[i].code());
            return Ok(langs[i]);
        }
    }
}

/// A page with buttons, the first one in yellow.
pub(crate) fn page<const N: usize>(
    l: Lang,
    title: String,
    words: [String; N],
    options: &[String],
) -> Page {
    Page {
        title,
        words: words.into(),
        options: options.to_vec(),
        chosen: Some(0),
        hint: l.t(
            "Pulsa el número, o Enter para el amarillo",
            "Press the number, or Enter for the yellow one",
        ),
        ..Page::default()
    }
}

/// The number of the option, or `None` to go back.
pub(crate) fn choose(screen: &mut impl Screen, page: &Page) -> Result<Option<usize>, Gone> {
    loop {
        if let Some(what) = picked(page, screen.ask(page)?) {
            return Ok(what);
        }
    }
}

/// What a key means on a page, if it means something: the number of an option, or `None` to go back.
pub(crate) fn picked(page: &Page, key: Key) -> Option<Option<usize>> {
    match key {
        Key::Enter if page.chosen.is_some() => Some(page.chosen),
        Key::Esc => Some(None),
        Key::Sign(c) => {
            let n = c.to_digit(10).unwrap_or(0) as usize;
            (1..=page.options.len()).contains(&n).then(|| Some(n - 1))
        }
        _ => None,
    }
}

/// What stops the installation (R3, R5, R6), and the page that explains how to solve it.
fn problem(l: Lang, seen: &Seen, online: impl FnOnce() -> bool) -> Option<(Page, Page)> {
    let c = &seen.computer;
    let nothing = nothing_erased(l);
    let again = l.t("Mirar otra vez", "Look again");
    let fix = l.t("¿Se puede arreglar?", "Can it be fixed?");
    let back = [l.t("Volver", "Back")];
    let (drawing, first, help) = if c.sold_as < 4 {
        let words = [
            l.t(
                &format!(
                    "A este ordenador le falta memoria: tiene {} GB y necesito 4.",
                    c.sold_as
                ),
                &format!(
                    "This computer is short of memory: it has {} GB and I need 4.",
                    c.sold_as
                ),
            ),
            l.t(
                "Apágalo, quita el USB y todo sigue como estaba.",
                "Turn it off, take the stick out and all is as it was.",
            ),
        ];
        let help = [
            l.t(
                "Muchos ordenadores admiten más memoria. En una tienda de informática te dicen si el tuyo puede.",
                "Many computers take more memory. A computer shop can tell you if yours does.",
            ),
            l.t(
                "Si no, prueba con otro: el USB te vale igual.",
                "If not, try another one: the same stick will do.",
            ),
        ];
        (
            Drawing::Thing(Thing::Memory),
            page(
                l,
                l.t("Aquí no quepo.", "I don't fit here."),
                words,
                &[again, fix],
            ),
            page(l, l.t("A veces sí.", "Sometimes, yes."), help, &back),
        )
    } else if c.cable == Cable::NoCard {
        let words = [
            l.t(
                "No encuentro dónde se enchufa el cable de internet, o no conozco esa pieza.",
                "I can't find where the internet cable goes, or I don't know that part.",
            ),
            nothing,
        ];
        let help = [
            l.t(
                "Hay adaptadores de cable de internet a USB que cuestan poco. Enchufa uno y miramos otra vez.",
                "There are cheap adapters from internet cable to USB. Plug one in and we look again.",
            ),
            l.t(
                "Si no, prueba con otro ordenador: el USB te vale igual.",
                "If not, try another computer: the same stick will do.",
            ),
        ];
        (
            Drawing::Thing(Thing::Cable),
            page(
                l,
                l.t("No me llega internet.", "I get no internet."),
                words,
                &[again, fix],
            ),
            page(
                l,
                l.t("Suele tener arreglo.", "It usually can."),
                help,
                &back,
            ),
        )
    } else if c.cable == Cable::Unplugged || !online() {
        let words = [
            l.t(
                "Lo necesito para seguir. Mira que el cable esté bien metido por los dos lados.",
                "I need it to go on. Check that the cable is well in at both ends.",
            ),
            nothing,
        ];
        let help = [
            l.t(
                "Apaga y enciende la caja de internet de casa y espera dos minutos.",
                "Turn your internet box at home off and on, and wait two minutes.",
            ),
            l.t(
                "Prueba con otro cable, o en otro agujero de la caja.",
                "Try another cable, or another socket of the box.",
            ),
        ];
        let fine = l.t("El cable está bien", "The cable is fine");
        (
            Drawing::Thing(Thing::Cable),
            page(
                l,
                l.t("No me llega internet.", "I get no internet."),
                words,
                &[again, fine],
            ),
            page(l, l.t("Prueba esto.", "Try this."), help, &back),
        )
    } else if seen.disks.is_empty() {
        let (title, why) = if c.hidden_disks {
            (
                l.t("Me esconde sus discos.", "It hides its disks from me."),
                l.t(
                    "Este ordenador guarda sus discos de una forma que no me deja verlos.",
                    "This computer keeps its disks in a way that doesn't let me see them.",
                ),
            )
        } else {
            (
                l.t("No veo ningún disco.", "I see no disk."),
                l.t(
                    "Puede que esté suelto, o que este ordenador no tenga.",
                    "It may be loose, or this computer may have none.",
                ),
            )
        };
        let help = [
            l.t(
                "Al encender, entra en los ajustes del ordenador: suele ser la tecla F2 o Supr. Busca «SATA» o «VMD» y elige «AHCI», o apaga «VMD».",
                "When you turn it on, go into the computer's settings: usually F2 or Del. Look for «SATA» or «VMD» and choose «AHCI», or turn «VMD» off.",
            ),
            l.t(
                "Si dentro hay un Windows que quieres conservar, no lo cambies: dejaría de arrancar.",
                "If there is a Windows inside that you want to keep, don't change it: it would stop starting.",
            ),
        ];
        (
            Drawing::Boat(0.31),
            page(l, title, [why, nothing], &[again, fix]),
            page(l, l.t("A veces sí.", "Sometimes, yes."), help, &back),
        )
    } else {
        return None;
    };
    Some((Page { drawing, ..first }, help))
}

/// R5 and R6: what this computer can do.
fn greeting(l: Lang, seen: &Seen) -> Page {
    let c = &seen.computer;
    let go = [l.t("Seguir", "Go on")];
    let mut words = Vec::new();
    let title = if c.sold_as == 6 {
        words.push(l.t(
            "Con 6 GB de memoria caben **tus fotos y tus películas**. Con las dos, las fotos no se buscarán por caras. Lo eliges al final, en el móvil.",
            "With 6 GB of memory **your photos and your films** fit. With both, the photos are not searched by faces. You choose at the end, on the phone.",
        ));
        l.t("Aquí quepo, pero justo.", "I fit here, just about.")
    } else if c.sold_as < 8 {
        words.push(l.t(
            &format!("Con {} GB de memoria puedo con tus archivos y **una cosa más: tus fotos o tus películas**. Lo eliges al final, en el móvil.", c.sold_as),
            &format!("With {} GB of memory I can keep your files and **one more thing: your photos or your films**. You choose at the end, on the phone.", c.sold_as),
        ));
        l.t("Aquí quepo, pero justo.", "I fit here, just about.")
    } else if c.finds_faces {
        words.push(l.t(
            &format!(
                "Tiene **{} GB de memoria**, de sobra, y el internet llega bien.",
                c.sold_as
            ),
            &format!(
                "It has **{} GB of memory**, plenty, and the internet arrives well.",
                c.sold_as
            ),
        ));
        l.t("Me gusta este ordenador.", "I like this computer.")
    } else {
        l.t("Me vale, con un pero.", "It will do, with a but.")
    };
    if !c.finds_faces {
        words.push(l.t(
            "El procesador es de los antiguos. Guardaré tus fotos igual, pero **no sabré buscarlas por caras**.",
            "The processor is an old one. I will keep your photos all the same, but **I won't be able to find them by faces**.",
        ));
    }
    Page {
        words,
        drawing: Drawing::Thing(Thing::Computer),
        ..page(l, title, [], &go)
    }
}

/// `None` is to look at everything again.
fn pick(screen: &mut impl Screen, l: Lang, seen: &Seen) -> Result<Option<Judged>, Gone> {
    // The recommended one is the 1; the ones that cannot be chosen go last.
    let mut order: Vec<usize> = (0..seen.disks.len()).collect();
    order.sort_by_key(|&i| (seen.suggested != Some(i), seen.disks[i].cannot.is_some()));
    let disks: Vec<&Judged> = order.iter().take(9).map(|&i| &seen.disks[i]).collect();
    let list = listing(l, seen, &disks);
    loop {
        let Some(n) = choose(screen, &list)? else {
            return Ok(None);
        };
        let d = disks[n];
        if d.cannot.is_some() || !d.against.is_empty() {
            let stay = choose(screen, &advice(l, d))?;
            // The second button is only there when it can be chosen.
            if stay != Some(1) || d.cannot.is_some() {
                continue;
            }
        }
        if confirm(screen, l, d)? {
            return Ok(Some(d.clone()));
        }
    }
}

fn listing(l: Lang, seen: &Seen, disks: &[&Judged]) -> Page {
    let mut words = Vec::new();
    let half = |d: &&Judged| d.disk.ours == Some(Ours::Half) && d.cannot.is_none();
    let title = if seen.suggested.is_some() {
        let d = disks[0];
        let fast = if d.disk.fast {
            l.t(", rápido,", ", fast,")
        } else {
            String::new()
        };
        words.push(l.t(
            &format!(
                "Es el **1, un disco de {}**{fast} y no veo nada guardado en él.",
                size(l, d.disk.size)
            ),
            &format!(
                "It is **1, a {} disk**{fast} and I see nothing kept in it.",
                size(l, d.disk.size)
            ),
        ));
        l.t("He encontrado un buen sitio.", "I have found a good place.")
    } else if let Some(n) = disks.iter().position(half) {
        words.push(l.t(
            &format!(
                "En el **{}** me estaba instalando. Elígelo y empiezo otra vez.",
                n + 1
            ),
            &format!(
                "I was moving into **{}**. Choose it and I start again.",
                n + 1
            ),
        ));
        l.t(
            "La otra vez me quedé a medias.",
            "Last time I was left halfway.",
        )
    } else if seen.tie {
        words.push(l.t(
            "Hay más de un disco igual de bueno, y no veo nada guardado en ellos. Elige tú: el que tenga más sitio suele ser mejor.",
            "More than one disk is as good, and I see nothing kept in them. You choose: the one with more room is usually better.",
        ));
        l.t("¿Dónde me quedo?", "Where do I stay?")
    } else {
        words.push(l.t(
            "No te recomiendo ninguno. Apágalo, copia lo que quieras guardar y vuelve cuando quieras.",
            "I don't suggest any. Turn it off, copy what you want to keep and come back whenever you like.",
        ));
        if disks
            .iter()
            .all(|d| d.against.contains(&Against::HasThings))
        {
            l.t(
                "Todos los discos tienen cosas.",
                "All the disks have things.",
            )
        } else {
            l.t("No veo un buen sitio.", "I don't see a good place.")
        }
    };
    if seen.computer.hidden_disks {
        words.push(l.t(
            "Hay algún disco más, que este ordenador no me deja ver.",
            "There is some other disk, that this computer doesn't let me see.",
        ));
    }
    if seen.disks.len() > disks.len() {
        words.push(l.t(
            "Hay más de nueve discos, y los demás no salen aquí.",
            "There are more than nine disks, and the others are not here.",
        ));
    }
    let first = usize::from(seen.suggested.is_some());
    if disks.len() < 5 {
        words.push(String::new());
        words.extend(
            disks
                .iter()
                .enumerate()
                .skip(first)
                .map(|(i, d)| brief(l, i + 1, d)),
        );
    }
    let options: Vec<String> = disks
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if i < first {
                l.t("Quédate en el 1", "Stay in 1")
            } else {
                match ending(&d.disk.serial) {
                    _ if disks.len() > 4 => format!("{}: {}", name(l, d), tag(l, d)),
                    Some(end) => format!("{} ({end})", name(l, d)),
                    None => name(l, d),
                }
            }
        })
        .collect();
    let hint = if first == 1 {
        l.t(
            "Pulsa el número, o Enter para el amarillo",
            "Press the number, or Enter for the yellow one",
        )
    } else {
        l.t(
            "Pulsa un número para ver ese disco. Esc mira otra vez",
            "Press a number to see that disk. Esc looks again",
        )
    };
    Page {
        words,
        chosen: seen.suggested.map(|_| 0),
        hint,
        drawing: Drawing::Disks(
            disks
                .iter()
                .enumerate()
                .take(3)
                .map(|(i, d)| (size(l, d.disk.size), i < first))
                .collect(),
        ),
        ..page(l, title, [], &options)
    }
}

fn has(d: &Judged, kind: Kind) -> bool {
    d.disk.parts.iter().any(|p| p.kind == kind)
}

/// For the buttons, when there are too many disks for a line about each.
fn tag(l: Lang, d: &Judged) -> String {
    if d.cannot.is_some() {
        l.t("no sirve", "no use")
    } else if d.against.contains(&Against::Failing) {
        l.t("falla", "failing")
    } else if d.against.contains(&Against::HasThings) {
        l.t("con cosas", "has things")
    } else if d.against.contains(&Against::CannotTell) {
        l.t("no lo sé", "can't tell")
    } else {
        l.t("nada visto", "nothing seen")
    }
}

/// One line for the list.
fn brief(l: Lang, n: usize, d: &Judged) -> String {
    if d.cannot.is_some() {
        l.t(
            &format!("El **{n}** no lo puedo usar."),
            &format!("I can't use **{n}**."),
        )
    } else if d.against.contains(&Against::Failing) {
        let and = if d.disk.parts.is_empty() {
            String::new()
        } else {
            l.t("tiene cosas y ", "has things and ")
        };
        l.t(
            &format!("El **{n}** {and}avisa de que falla."),
            &format!("**{n}** {and}warns of failure."),
        )
    } else if d.disk.ours == Some(Ours::Whole) {
        l.t(
            &format!("En el **{n}** ya vivo yo."),
            &format!("I already live in **{n}**."),
        )
    } else if d.disk.ours == Some(Ours::Half) {
        l.t(
            &format!("En el **{n}** me quedé a medias."),
            &format!("I was left halfway in **{n}**."),
        )
    } else if has(d, Kind::Windows) {
        l.t(
            &format!("En el **{n}** vive tu Windows."),
            &format!("Your Windows lives in **{n}**."),
        )
    } else if has(d, Kind::Locked) {
        l.t(
            &format!("El **{n}** está cerrado con clave."),
            &format!("**{n}** is locked with a key."),
        )
    } else if d.against.contains(&Against::HasThings) {
        l.t(
            &format!("En el **{n}** hay cosas guardadas."),
            &format!("**{n}** has things kept in it."),
        )
    } else if d.against.contains(&Against::CannotTell) {
        l.t(
            &format!("Del **{n}** no sé si guarda algo."),
            &format!("I can't tell if **{n}** holds something."),
        )
    } else if d.disk.outside {
        l.t(
            &format!("El **{n}** está conectado por fuera."),
            &format!("**{n}** is plugged in from outside."),
        )
    } else {
        let speed = if d.disk.fast {
            l.t("rápido", "fast")
        } else {
            l.t("de los lentos", "a slow one")
        };
        l.t(
            &format!("El **{n}** está vacío a la vista, y es {speed}."),
            &format!("I see nothing in **{n}**, and it is {speed}."),
        )
    }
}

/// Everything it has, as far as can be known (R7, R9).
fn holds(l: Lang, d: &Judged) -> String {
    let mut all = Vec::new();
    if has(d, Kind::Windows) {
        all.push(l.t(
            "Aquí están **tu Windows, tus programas y tus documentos**.",
            "**Your Windows, your programs and your documents** are here.",
        ));
    }
    match d.disk.ours {
        Some(Ours::Whole) => all.push(l.t(
            "Aquí **ya vivo yo, con las fotos y los archivos** que me diste.",
            "**I already live here, with the photos and files** you gave me.",
        )),
        Some(Ours::Half) => all.push(l.t(
            "Aquí **me quedé a medias** la última vez.",
            "**I was left halfway** here last time.",
        )),
        None => {}
    }
    if has(d, Kind::Linux) && d.disk.ours.is_none() {
        all.push(l.t(
            "Hay **un sistema Linux o sus archivos**.",
            "There is **a Linux system or its files**.",
        ));
    }
    if has(d, Kind::Locked) {
        all.push(if d.disk.parts.iter().all(|p| p.kind == Kind::Locked) {
            l.t(
                "Está **cerrado con clave** y no sé qué tiene.",
                "It is **locked with a key** and I don't know what it holds.",
            )
        } else {
            l.t(
                "Una parte está **cerrada con clave** y no sé qué tiene.",
                "A part is **locked with a key** and I don't know what it holds.",
            )
        });
    }
    if has(d, Kind::Files) || has(d, Kind::Unknown) {
        all.push(if all.is_empty() {
            l.t(
                "Hay **cosas guardadas** en él.",
                "There are **things kept** in it.",
            )
        } else {
            l.t(
                "Hay **más cosas guardadas**.",
                "There are **more things kept**.",
            )
        });
    }
    if !all.is_empty() {
        all.join(" ")
    } else if d.disk.blank == Blank::Proved {
        l.t("No veo nada guardado en él.", "I see nothing kept in it.")
    } else {
        l.t(
            "**No puedo saber si tiene algo.**",
            "**I cannot tell if it holds something.**",
        )
    }
}

/// How much is in use, the kind of disk, its health and its number.
fn details(l: Lang, d: &Judged) -> String {
    let k = &d.disk;
    let mut all = Vec::new();
    let known: Vec<u64> = k.parts.iter().filter_map(|p| p.used).collect();
    if !known.is_empty() {
        let used = size(l, known.iter().sum());
        let at_least = known.len() < k.parts.len() || k.parts.iter().any(|p| p.at_least);
        all.push(if at_least {
            l.t(
                &format!("Tiene al menos {used} ocupados."),
                &format!("At least {used} in use."),
            )
        } else {
            l.t(
                &format!("Tiene unos {used} ocupados."),
                &format!("About {used} in use."),
            )
        });
    }
    let place = if k.outside {
        l.t("Está por fuera", "It is outside")
    } else {
        l.t("Está dentro", "It is inside")
    };
    let speed = if k.fast {
        l.t("es rápido", "it is fast")
    } else {
        l.t("es lento", "it is slow")
    };
    all.push(match (k.outside, k.healthy) {
        // The adapters of outside disks do not say how fast the disk is.
        (true, _) => format!("{place}."),
        (false, _) => l.t(
            &format!("{place} y {speed}."),
            &format!("{place} and {speed}."),
        ),
    });
    all.push(match k.healthy {
        Some(true) => l.t("Dice que está sano.", "It says it is healthy."),
        Some(false) => l.t("Avisa de que falla.", "It warns of failure."),
        None => l.t("No dice si está sano.", "It doesn't say if it is healthy."),
    });
    if let Some(end) = ending(&k.serial) {
        all.push(l.t(
            &format!("Su número acaba en {end}."),
            &format!("Its number ends in {end}."),
        ));
    }
    all.join(" ")
}

/// Why not this one, before being able to go on with it.
fn advice(l: Lang, d: &Judged) -> Page {
    let back = l.t("Elegir otro", "Choose another");
    let (title, why) = match d.cannot {
        Some(Cannot::StickNotFound) => (
            l.t("No sé cuál es mi USB.", "I can't tell which is my stick."),
            l.t(
                "Podría confundirlo con un disco, así que no uso ninguno. Apaga, cambia el USB de agujero y miramos otra vez.",
                "I could take a disk for it, so I use none. Turn off, move the stick to another socket and we look again.",
            ),
        ),
        Some(Cannot::NoSerial) => (
            l.t("Este disco no dice su número.", "This disk doesn't say its number."),
            l.t(
                "Sin él podría confundirlo con otro, y borrar el que no es. Por eso no lo uso.",
                "Without it I could take another one for it, and erase the wrong one. So I don't use it.",
            ),
        ),
        Some(Cannot::SameSerial) => (
            l.t("No sé cuál es cuál.", "I can't tell which is which."),
            l.t(
                "Dos discos me dan **el mismo número**, y podría borrar el que no es. Apaga, desconecta uno y miramos otra vez.",
                "Two disks give me **the same number**, and I could erase the wrong one. Turn off, unplug one and we look again.",
            ),
        ),
        Some(Cannot::Group) => (
            l.t("Este disco trabaja con otros.", "This disk works with others."),
            l.t(
                "Guardan las cosas entre varios. Si borro este, se puede perder **también lo de los otros**. Por eso no lo uso.",
                "They keep things among them. If I erase this one, **what is on the others** can be lost too. So I don't use it.",
            ),
        ),
        Some(Cannot::Unreadable) => (
            l.t("No puedo leer bien este disco.", "I can't read this disk well."),
            l.t(
                "Falla al mirarlo, así que no lo uso. Si tiene algo tuyo, cópialo pronto.",
                "It fails when I look at it, so I don't use it. If it holds something of yours, copy it soon.",
            ),
        ),
        Some(Cannot::Unsuited) => (
            l.t("Este disco no me sirve.", "This disk is no use to me."),
            l.t(
                "Guarda las cosas de una forma con la que no sé arrancar.",
                "It keeps things in a way that I can't start from.",
            ),
        ),
        Some(Cannot::TooSmall) => (
            l.t("Aquí no quepo.", "I don't fit here."),
            l.t("Necesito un disco de 32 GB o más.", "I need a disk of 32 GB or more."),
        ),
        None => match d.against.first() {
            Some(Against::Failing) => (
                l.t("Este disco se va a romper.", "This disk is going to break."),
                format!(
                    "{} {}",
                    holds(l, d),
                    l.t(
                        "Avisa de que falla: no me quedaría en él. Si tiene algo tuyo, cópialo pronto.",
                        "It warns of failure: I wouldn't stay in it. If it holds something of yours, copy it soon.",
                    )
                ),
            ),
            Some(Against::CannotTell) => (
                l.t("No lo puedo saber.", "I cannot tell."),
                l.t(
                    "No sé si guarda algo. Mejor otro, si tienes.",
                    "I can't tell if it holds something. Better another, if you have one.",
                ),
            ),
            Some(Against::Outside) => (
                l.t("Está conectado por fuera.", "It is plugged in from outside."),
                l.t(
                    "No veo nada guardado en él, pero se puede soltar sin querer, y yo dejaría de funcionar. Mejor uno de dentro.",
                    "I see nothing kept in it, but it can come loose, and I would stop working. Better one inside.",
                ),
            ),
            _ => (
                l.t("Aquí hay cosas.", "There are things here."),
                format!(
                    "{} {}",
                    holds(l, d),
                    l.t("Si me quedo aquí, se pierde todo.", "If I stay here, all of it is lost.")
                ),
            ),
        },
    };
    let mut options = vec![back];
    if d.cannot.is_none() {
        options.push(l.t("Quédate aquí igualmente", "Stay here anyway"));
    }
    Page {
        drawing: Drawing::Sinking(size(l, d.disk.size)),
        ..page(
            l,
            title,
            [format!("**{}**", name(l, d)), why, details(l, d)],
            &options,
        )
    }
}

/// R11: the word has to be written whole, and Enter pressed after it.
fn confirm(screen: &mut impl Screen, l: Lang, d: &Judged) -> Result<bool, Gone> {
    let word = l.word();
    let lost = if d.disk.parts.is_empty() {
        l.t(
            "Si hay algo, se perderá para siempre.",
            "If there is something, it will be lost for ever.",
        )
    } else {
        l.t(
            "Lo perderías todo, para siempre.",
            "You would lose it all, for ever.",
        )
    };
    let mut typed = String::new();
    loop {
        let ready = typed == word;
        let key = screen.ask(&Page {
            title: l.t("Este disco se va a borrar.", "This disk will be erased."),
            serious: true,
            words: vec![
                format!("**{}**", name(l, d)),
                format!("{} {lost}", holds(l, d)),
                details(l, d),
                String::new(),
                l.t(
                    "Si te parece bien, escribe **BORRAR** y pulsa Enter.",
                    "If that is all right, write **ERASE** and press Enter.",
                ),
            ],
            write: Some((typed.clone(), word)),
            hint: if ready {
                l.t(
                    "Enter borra este disco. Esc vuelve atrás",
                    "Enter erases this disk. Esc goes back",
                )
            } else {
                l.t("Esc vuelve atrás", "Esc goes back")
            },
            drawing: Drawing::Sinking(size(l, d.disk.size)),
            ..Page::default()
        })?;
        match key {
            Key::Enter if ready => return Ok(true),
            Key::Enter => typed.clear(),
            Key::Esc => return Ok(false),
            Key::Back => {
                typed.pop();
            }
            // One more letter than the word makes it another word.
            Key::Sign(_) if typed.len() >= word.len() => typed.clear(),
            Key::Sign(c) => typed.push(c),
            Key::Other => {}
        }
    }
}

/// As it is sold: `240 GB`, `1 TB`, `1,5 TB`.
fn size(l: Lang, bytes: u64) -> String {
    let gb = (bytes as f64 / 1e9).round();
    if gb < 1.0 {
        l.t("menos de 1 GB", "less than 1 GB")
    } else if gb < 995.0 {
        format!("{gb} GB")
    } else {
        let tb = format!("{} TB", (bytes as f64 / 1e11).round() / 10.0);
        if l == Lang::Es {
            tb.replace('.', ",")
        } else {
            tb
        }
    }
}

/// `Kingston, 240 GB`; without a maker that is known, `Disco de 240 GB`.
fn name(l: Lang, d: &Judged) -> String {
    let size = size(l, d.disk.size);
    match maker(&d.disk.model) {
        Some(m) => format!("{m}, {size}"),
        None => l.t(&format!("Disco de {size}"), &format!("{size} disk")),
    }
}

fn maker(model: &str) -> Option<&'static str> {
    const KNOWN: [(&str, &str); 24] = [
        ("KINGSTON", "Kingston"),
        ("SAMSUNG", "Samsung"),
        ("WDC", "Western Digital"),
        ("WD", "Western Digital"),
        ("WESTERN", "Western Digital"),
        ("SEAGATE", "Seagate"),
        ("TOSHIBA", "Toshiba"),
        ("KIOXIA", "Kioxia"),
        ("CRUCIAL", "Crucial"),
        ("SANDISK", "SanDisk"),
        ("HGST", "HGST"),
        ("HITACHI", "Hitachi"),
        ("INTEL", "Intel"),
        ("MICRON", "Micron"),
        ("HYNIX", "SK Hynix"),
        ("SKHYNIX", "SK Hynix"),
        ("SK HYNIX", "SK Hynix"),
        ("ADATA", "Adata"),
        ("LEXAR", "Lexar"),
        ("PNY", "PNY"),
        ("MAXTOR", "Maxtor"),
        ("FUJITSU", "Fujitsu"),
        ("PATRIOT", "Patriot"),
        ("CORSAIR", "Corsair"),
    ];
    let model = model.to_uppercase();
    if let Some((_, m)) = KNOWN.iter().find(|(k, _)| model.starts_with(k)) {
        return Some(m);
    }
    // Seagate and Crucial write only a code: ST500DM002, CT240BX500SSD1.
    let code = |start: &str| {
        let rest = model.strip_prefix(start);
        rest.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
    };
    if code("ST") {
        Some("Seagate")
    } else if code("CT") {
        Some("Crucial")
    } else {
        None
    }
}

fn ending(serial: &str) -> Option<String> {
    let known: Vec<char> = serial.chars().filter(char::is_ascii_alphanumeric).collect();
    (known.len() >= 4).then(|| known[known.len() - 4..].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::{Computer, Disk, Part, judge};
    use std::collections::VecDeque;

    /// Presses the keys it is given and keeps what was shown. When they end, so does the screen.
    #[derive(Default)]
    struct Hands {
        keys: VecDeque<Key>,
        seen: Vec<Page>,
    }

    impl Hands {
        /// `\n` is Enter, `<` is Esc, `-` erases a letter.
        fn new(keys: &str) -> Self {
            let key = |c| match c {
                '\n' => Key::Enter,
                '<' => Key::Esc,
                '-' => Key::Back,
                c => Key::Sign(c),
            };
            Self {
                keys: keys.chars().map(key).collect(),
                seen: Vec::new(),
            }
        }
    }

    impl Screen for Hands {
        fn rest(&mut self, page: &Page, _: Duration) -> Result<Option<Key>, Gone> {
            self.ask(page).map(Some)
        }
        fn show(&mut self, page: &Page) -> Result<(), Gone> {
            self.seen.push(page.clone());
            Ok(())
        }
        fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
            self.show(page)?;
            self.keys.pop_front().ok_or(Gone)
        }
    }

    struct Still(Seen, bool);

    impl World for Still {
        fn look(&mut self) -> Result<Seen, String> {
            Ok(self.0.clone())
        }
        fn online(&mut self) -> bool {
            self.1
        }
    }

    fn disk(serial: &str) -> Disk {
        Disk {
            model: "KINGSTON SA400S37240G".into(),
            serial: serial.into(),
            size: 240_057_409_536,
            fast: true,
            blank: Blank::Proved,
            seq: 1,
            mark: Some("abc".into()),
            ..Disk::default()
        }
    }

    fn with(serial: &str, kind: Kind) -> Disk {
        Disk {
            blank: Blank::No,
            parts: vec![Part {
                kind,
                size: 100,
                used: Some(120_000_000_000),
                at_least: true,
            }],
            ..disk(serial)
        }
    }

    fn seen(disks: Vec<Disk>) -> Seen {
        let (disks, suggested, tie) = judge(disks, Some("STICK1"));
        Seen {
            computer: Computer {
                memory: 8000,
                sold_as: 8,
                finds_faces: true,
                cable: Cable::Plugged,
                ..Computer::default()
            },
            disks,
            suggested,
            tie,
        }
    }

    /// The serial of the disk that would be erased, and the last page seen.
    fn after(keys: &str, s: Seen) -> (Option<String>, Page) {
        let mut hands = Hands::new(keys);
        let r =
            language(&mut hands, Lang::Es).and_then(|l| ask(&mut hands, &mut Still(s, true), l));
        let last = hands.seen.pop().expect("something was shown");
        (r.ok().map(|(d, _)| d.disk.serial), last)
    }

    #[test]
    fn the_recommended_one_needs_its_button_and_the_word() {
        let s = || seen(vec![with("WIN001", Kind::Windows), disk("BLANK1")]);
        let (chosen, last) = after("\n\n\n", s());
        assert_eq!(chosen, None);
        assert!(
            last.serious && last.words[0] == "**Kingston, 240 GB**",
            "{last:?}"
        );
        assert_eq!(after("\n\n\nBORRAR\n", s()).0.as_deref(), Some("BLANK1"));
        assert_eq!(after("2\n1ERASE\n", s()).0.as_deref(), Some("BLANK1"));
    }

    #[test]
    fn nothing_else_erases() {
        let s = || seen(vec![with("WIN001", Kind::Windows), disk("BLANK1")]);
        for keys in [
            "\n".repeat(500).as_str(),
            "\n\n\nBORRAR",
            "\n\n\nBORRA\n",
            "\n\n\nBORRARR\n",
            "\n\n\nBORAR\n\n\n",
            "\n\n\nERASE\n",
            "\n\n\nBORRAR-\n",
            "\n\n\nBORRAR<\n<",
            "\n\n\nBORR\nAR\n",
        ] {
            assert_eq!(after(keys, s()).0, None, "{keys:?}");
        }
        // Without one to recommend, not even its page is reached with Enter.
        let (chosen, last) = after(&"\n".repeat(500), seen(vec![with("WIN001", Kind::Windows)]));
        assert_eq!((chosen, last.chosen), (None, None));
        assert_eq!(last.title, "Todos los discos tienen cosas.");
    }

    #[test]
    fn one_with_things_says_so_twice() {
        let s = || seen(vec![with("WIN001", Kind::Windows), disk("BLANK1")]);
        let (_, page) = after("\n\n2", s());
        assert!(page.words[1].contains("tu Windows"), "{page:?}");
        assert!(page.words[2].contains("al menos 120 GB"), "{page:?}");
        // Enter goes back to the list, where the recommended one is.
        assert_eq!(
            after("\n\n2\n", s()).1.title,
            "He encontrado un buen sitio."
        );
        let (_, page) = after("\n\n22", s());
        assert!(page.serious && page.words[1].contains("Lo perderías todo"));
        assert_eq!(after("\n\n22BORRAR\n", s()).0.as_deref(), Some("WIN001"));
    }

    #[test]
    fn a_disk_with_odiseus_is_known() {
        let ours = |o| Disk {
            ours: Some(o),
            ..with("OURS01", Kind::Linux)
        };
        let s = || seen(vec![ours(Ours::Whole), disk("BLANK1")]);
        assert_eq!(after("\n\n", s()).1.title, "Aquí ya vivo yo.");
        assert_eq!(after("\n\n\n", s()).1.title, "No he tocado nada.");
        // Enter only goes round.
        assert_eq!(after(&"\n".repeat(500), s()).0, None);
        assert_eq!(after("\n\n2", s()).1.title, "He encontrado un buen sitio.");
        let (_, page) = after("\n\n22", s());
        assert!(page.words[1].contains("ya vivo yo"), "{page:?}");
        let s = seen(vec![with("WIN001", Kind::Windows), ours(Ours::Half)]);
        let list = after("\n\n", s).1;
        assert!(
            list.words[0].contains("En el **2**") && list.chosen.is_none(),
            "{list:?}"
        );
    }

    #[test]
    fn everything_a_disk_has_is_said() {
        let mut d = with("WIN001", Kind::Windows);
        d.parts.push(with("", Kind::Locked).parts.remove(0));
        d.healthy = Some(false);
        let s = seen(vec![d, disk("BLANK1")]);
        for page in [after("\n\n2", s.clone()).1, after("\n\n22", s.clone()).1] {
            let words = page.words.join(" ");
            assert!(
                words.contains("tu Windows") && words.contains("cerrada con clave"),
                "{words}"
            );
            assert!(words.contains("Avisa de que falla"), "{words}");
        }
        let list = after("\n\n", s).1;
        assert!(
            list.words[2].contains("tiene cosas y avisa de que falla"),
            "{list:?}"
        );
    }

    #[test]
    fn what_cannot_be_chosen_never_gets_to_the_word() {
        let group = Disk {
            group: true,
            ..disk("RAID01")
        };
        let small = Disk {
            size: 8_000_000_000,
            ..disk("SMALL1")
        };
        for (disks, title) in [
            (vec![group], "Este disco trabaja con otros."),
            (vec![small], "Aquí no quepo."),
            (
                vec![Disk {
                    mark: None,
                    ..disk("BROKEN")
                }],
                "No puedo leer bien este disco.",
            ),
            (vec![disk("")], "Este disco no dice su número."),
            (vec![disk("SAME01"), disk("SAME01")], "No sé cuál es cuál."),
        ] {
            assert_eq!(after("\n\n1", seen(disks.clone())).1.title, title);
            assert_eq!(after("\n\n12BORRAR\n2BORRAR\n", seen(disks)).0, None);
        }
        let mut s = seen(vec![]);
        (s.disks, s.suggested, s.tie) = judge(vec![disk("BLANK1")], None);
        assert_eq!(after("\n\n1", s).1.title, "No sé cuál es mi USB.");
    }

    #[test]
    fn what_is_missing_stops_it() {
        let blank = || seen(vec![disk("BLANK1")]);
        let mut little = blank();
        little.computer.sold_as = 2;
        assert_eq!(after("\n\n\nBORRAR\n", little).1.title, "Aquí no quepo.");
        for cable in [Cable::Unplugged, Cable::NoCard] {
            let mut s = blank();
            s.computer.cable = cable;
            assert_eq!(after("\n", s.clone()).1.title, "No me llega internet.");
            assert_eq!(after("\n\n\nBORRAR\n", s).0, None);
        }
        let mut hands = Hands::new("\n2\n");
        let l = language(&mut hands, Lang::Es).unwrap();
        let _ = ask(&mut hands, &mut Still(blank(), false), l);
        let titles: Vec<&str> = hands.seen.iter().map(|p| p.title.as_str()).collect();
        let no = "No me llega internet.";
        assert_eq!(titles[2..], [no, "Prueba esto.", no]);
        assert_eq!(after("\n", seen(vec![])).1.title, "No veo ningún disco.");
    }

    #[test]
    fn what_this_computer_can_do() {
        let mut s = seen(vec![disk("BLANK1")]);
        assert_eq!(greeting(Lang::En, &s).title, "I like this computer.");
        s.computer.finds_faces = false;
        assert_eq!(greeting(Lang::Es, &s).title, "Me vale, con un pero.");
        s.computer.sold_as = 4;
        let page = greeting(Lang::Es, &s);
        assert_eq!(
            (page.title.as_str(), page.words.len()),
            ("Aquí quepo, pero justo.", 2)
        );
    }

    #[test]
    fn names_and_sizes() {
        let all = [
            (240_057_409_536, "240 GB"),
            (1_000_204_886_016, "1 TB"),
            (1_500_301_910_016, "1,5 TB"),
        ];
        for (bytes, text) in all {
            assert_eq!(size(Lang::Es, bytes), text);
        }
        assert_eq!(size(Lang::En, 1_500_301_910_016), "1.5 TB");
        assert_eq!(maker("ST500DM002-1BD142"), Some("Seagate"));
        assert_eq!(maker("CT240BX500SSD1"), Some("Crucial"));
        assert_eq!(maker("STORAGE DEVICE"), None);
        assert_eq!(ending("50026B76-82A4F2K").as_deref(), Some("4F2K"));
    }

    /// Every page has to fit: words at the left of the drawing, and all above the last line.
    #[test]
    fn every_page_fits() {
        let failing = Disk {
            healthy: Some(false),
            ..with("FAIL01", Kind::Files)
        };
        let unknown = Disk {
            blank: Blank::CannotTell,
            ..disk("NOISE1")
        };
        let outside = Disk {
            outside: true,
            model: "WD Elements".into(),
            ..disk("USB001")
        };
        let worst = vec![
            with("WIN001", Kind::Windows),
            with("LOCK01", Kind::Locked),
            failing,
            unknown,
        ];
        let mut worst = worst;
        let mixed = [Kind::Windows, Kind::Linux, Kind::Locked, Kind::Files]
            .map(|k| with("MIX001", k).parts.remove(0));
        worst[0].parts = mixed.into();
        worst[0].healthy = Some(false);
        worst[0].ours = Some(Ours::Whole);
        let mut many = worst.clone();
        many.extend([
            outside.clone(),
            disk(""),
            disk("SAME01"),
            disk("SAME01"),
            with("LIN001", Kind::Linux),
        ]);
        let recommended = vec![
            with("WIN001", Kind::Windows),
            outside,
            with("LOCK01", Kind::Locked),
            disk("BLANK1"),
        ];
        for l in [Lang::Es, Lang::En] {
            for disks in [worst.clone(), many.clone(), recommended.clone()] {
                let mut s = seen(disks);
                s.computer.hidden_disks = true;
                let mut hands = Hands::default();
                for n in 1..=s.disks.len() {
                    let n = char::from_digit(n as u32, 10).unwrap();
                    hands.keys = [Key::Sign(n), Key::Sign('2'), Key::Esc, Key::Esc].into();
                    let _ = pick(&mut hands, l, &s);
                }
                s.computer.sold_as = 4;
                s.computer.finds_faces = false;
                hands.seen.push(greeting(l, &s));
                for (sold_as, cable) in [
                    (2, Cable::Plugged),
                    (8, Cable::NoCard),
                    (8, Cable::Unplugged),
                    (8, Cable::Plugged),
                ] {
                    s.disks.clear();
                    (s.computer.sold_as, s.computer.cable) = (sold_as, cable);
                    let (a, b) = problem(l, &s, || true).expect("something is missing");
                    hands.seen.extend([a, b]);
                }
                for p in hands.seen {
                    assert!(p.rows() <= 23, "{} rows: {p:#?}", p.rows());
                    assert!(p.options.iter().all(|o| o.chars().count() < 38), "{p:#?}");
                    assert!(
                        p.title.chars().count() < 40 && p.hint.chars().count() < 74,
                        "{p:#?}"
                    );
                }
            }
        }
    }
}
