//! What it says and asks, from the language to the end (docs/specs/usb-install.md, P1 to P7). It touches nothing by
//! itself: that is in `Work`.

use std::time::Duration;

use crate::disks::{Disk, No};
use crate::page::{Drawing, Gone, Key, Page, Screen, Thing};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    fn t(self, es: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Es => es,
            Self::En => en,
        }
    }
    pub fn code(self) -> &'static str {
        self.t("es", "en")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Fetch,
    Check,
    Write,
    Read,
}

/// Why the stick is not ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    Cut,
    /// The image does not fit in this computer.
    Full,
    /// What came is not the image of this version, or it is not there.
    Other,
    /// The stick is another one, or it is not there.
    Another,
    Used,
    /// Windows does not let it have the stick, and trying again would not help.
    Shut,
    /// The stick fails, or does not keep what is written.
    Bad,
    /// It was told to stop: the window is closed.
    Stopped,
}

pub trait Work {
    /// The disks by USB that there are now, and why the others are not good.
    fn look(&mut self) -> Vec<(Disk, Result<(), No>)>;
    /// `false` when it has more.
    fn files(&mut self, disk: &Disk) -> Option<(u64, bool)>;
    /// `tick` says if it has to go on.
    fn prepare(
        &mut self,
        disk: &Disk,
        lang: Lang,
        tick: &mut dyn FnMut(Stage, u8) -> bool,
    ) -> Result<(), Trouble>;
    /// Whether this computer can start again with Windows's menu to choose the stick.
    fn has_menu(&mut self) -> bool;
    /// Whether the disk of this Windows is encrypted; `None` when it is not known.
    fn is_encrypted(&mut self) -> Option<bool>;
    fn restart(&mut self) -> Result<(), String>;
}

fn page(l: Lang, title: &str, words: &[&str], options: &[&str]) -> Page {
    Page {
        title: title.into(),
        words: words.iter().map(|w| (*w).to_owned()).collect(),
        options: options.iter().map(|o| (*o).to_owned()).collect(),
        chosen: (!options.is_empty()).then_some(0),
        hint: match options.len() {
            0 => "",
            1 => l.t("Pulsa el botón, o Enter", "Press the button, or Enter"),
            _ => l.t(
                "Pulsa un botón, o su número",
                "Press a button, or its number",
            ),
        }
        .into(),
        ..Page::default()
    }
}

fn stick(p: Page) -> Page {
    Page {
        drawing: Drawing::Thing(Thing::Stick),
        ..p
    }
}

/// Which of its options a key takes.
fn option(p: &Page, key: Key) -> Option<usize> {
    match key {
        Key::Enter => p.chosen,
        Key::Sign(c) => {
            let n = c.to_digit(10)? as usize;
            (1..=p.options.len()).contains(&n).then(|| n - 1)
        }
        _ => None,
    }
}

fn choose(screen: &mut impl Screen, p: &Page) -> Result<usize, Gone> {
    loop {
        if let Some(i) = option(p, screen.ask(p)?) {
            return Ok(i);
        }
    }
}

/// `16 GB`, as the box of the stick says it.
fn size(l: Lang, bytes: u64) -> String {
    let (n, unit) = if bytes >= 995_000_000_000 {
        (bytes as f64 / 1e12, "TB")
    } else if bytes >= 995_000_000 {
        (bytes as f64 / 1e9, "GB")
    } else {
        (bytes as f64 / 1e6, "MB")
    };
    // A stick of 16 GB has a little less, and is still one of 16.
    let near = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
    let n = near
        .into_iter()
        .find(|w| unit == "GB" && n <= *w && n > w * 0.9)
        .unwrap_or(n);
    let text = if n < 10.0 && n.fract() > 0.05 {
        format!("{n:.1}")
    } else {
        format!("{n:.0}")
    };
    let text = if l == Lang::Es {
        text.replace('.', ",")
    } else {
        text
    };
    format!("{text} {unit}")
}

/// Its name as Windows knows it, that is the one its menu shows.
fn name(l: Lang, d: &Disk) -> String {
    let big = size(l, d.size);
    match (l, d.name.replace("**", "")) {
        (Lang::Es, n) if n.is_empty() => format!("**Un USB de {big}**"),
        (Lang::En, n) if n.is_empty() => format!("**A stick of {big}**"),
        (Lang::Es, n) => format!("**{n}**, de {big}"),
        (Lang::En, n) => format!("**{n}**, {big}"),
    }
}

/// From the beginning to the end. The error is that the window is not there any more.
pub fn talk(screen: &mut impl Screen, work: &mut impl Work) -> Result<(), Gone> {
    let l = language(screen)?;
    let disk = loop {
        let disk = plug(screen, l, work)?;
        if confirm(screen, l, work, &disk)? && prepare(screen, l, work, &disk)? {
            break disk;
        }
    };
    where_to(screen, l, work, &disk)
}

/// The first page. It is there before anybody looks.
pub fn hello() -> Page {
    page(
        Lang::Es,
        "Hola. Soy Odiseus.",
        &[
            "Vamos a preparar un USB. ¿En qué idioma hablamos?",
            "Let's prepare a USB stick. Which language shall we speak?",
        ],
        &["Español", "English"],
    )
}

fn language(screen: &mut impl Screen) -> Result<Lang, Gone> {
    let l = if choose(screen, &hello())? == 0 {
        Lang::Es
    } else {
        Lang::En
    };
    screen.speak(l.code());
    Ok(l)
}

/// Why a disk that somebody plugged in is not offered.
fn why_not(l: Lang, no: No) -> &'static str {
    match no {
        No::NotRemovable => l.t(
            "Eso es un disco de fuera, y ahí suele haber cosas guardadas. No lo toco. Necesito un USB de los pequeños.",
            "That is an external disk, and there are usually things in it. I do not touch it. I need one of the small sticks.",
        ),
        No::Big => l.t(
            "Ese es muy grande para ser un USB, y puede ser un disco con cosas guardadas. No lo toco. Con uno de 8 GB me sobra.",
            "That one is very big for a stick, and it could be a disk with things in it. I do not touch it. One of 8 GB is plenty.",
        ),
        No::Small => l.t(
            "Ese USB se me queda pequeño. Necesito uno de 2 GB o más.",
            "That stick is too small for me. I need one of 2 GB or more.",
        ),
        No::Windows => l.t(
            "No sé si tu Windows está en ese disco, así que no lo toco. Prueba con otro.",
            "I do not know if your Windows is on that disk, so I do not touch it. Try another one.",
        ),
        No::NotUsb | No::Sector => l.t(
            "Con ese USB no puedo arrancar un ordenador. Prueba con otro.",
            "I cannot start a computer with that stick. Try another one.",
        ),
    }
}

/// Waits for one that was not there. The ones that already were are offered only if asked for.
fn plug(screen: &mut impl Screen, l: Lang, work: &mut impl Work) -> Result<Disk, Gone> {
    let mut before: Vec<Disk> = work.look().into_iter().map(|(d, _)| d).collect();
    let mut told = None;
    loop {
        let now = work.look();
        let mut new = now.iter().filter(|(d, _)| !before.contains(d));
        match new.next() {
            Some((d, Ok(()))) => return Ok(d.clone()),
            Some((d, Err(no))) => {
                told = Some(*no);
                before.push(d.clone());
            }
            None => {}
        }
        // One that is taken out and put in again is new.
        before.retain(|b| now.iter().any(|(d, _)| d == b));
        let good: Vec<&Disk> = now
            .iter()
            .filter(|(_, g)| g.is_ok())
            .map(|(d, _)| d)
            .collect();
        let mut words = vec![l.t(
            "Hazlo ahora. Así sé cuál es, sin confundirlo con otro.",
            "Do it now. That way I know which one it is.",
        )];
        words.extend(told.map(|no| why_not(l, no)));
        let already = [l.t("Ya está enchufado", "It is already in")];
        let p = Page {
            drawing: Drawing::Awaited(Thing::Stick),
            ..page(
                l,
                l.t("Enchufa el USB.", "Plug in the stick."),
                &words,
                if good.is_empty() { &[] } else { &already },
            )
        };
        let key = screen.rest(&p, Duration::from_secs(1))?;
        if key.and_then(|k| option(&p, k)).is_none() {
            continue;
        }
        if let [one] = good[..] {
            return Ok(one.clone());
        }
        let some = &good[..good.len().min(8)];
        let names: Vec<String> = some.iter().map(|d| name(l, d).replace("**", "")).collect();
        let mut options: Vec<&str> = names.iter().map(String::as_str).collect();
        options.push(l.t("Ninguno de estos", "None of these"));
        let p = Page {
            chosen: None,
            ..stick(page(
                l,
                l.t("¿Cuál es?", "Which one is it?"),
                &[l.t(
                    "Veo varios. Si no lo tienes claro, saca los demás.",
                    "I see several. If you are not sure, take the others out.",
                )],
                &options,
            ))
        };
        if let Some(d) = some.get(choose(screen, &p)?) {
            return Ok((*d).clone());
        }
    }
}

fn confirm(
    screen: &mut impl Screen,
    l: Lang,
    work: &mut impl Work,
    disk: &Disk,
) -> Result<bool, Gone> {
    let looking = l.t("Miro lo que tiene.", "I am looking at what it has.");
    screen.show(&stick(page(l, looking, &[], &[])))?;
    let has = match (l, work.files(disk)) {
        (Lang::Es, Some((0, true))) => {
            "No veo ningún archivo en él. Si hay algo, se borrará.".into()
        }
        (Lang::En, Some((0, true))) => {
            "I see no files in it. If there is something, it will be erased.".into()
        }
        (Lang::Es, Some((1, true))) => "Tiene **1 archivo**. Se borrará.".into(),
        (Lang::En, Some((1, true))) => "It has **1 file**. It will be erased.".into(),
        (Lang::Es, Some((n, true))) => format!("Tiene **{n} archivos**. Se borrarán."),
        (Lang::En, Some((n, true))) => format!("It has **{n} files**. They will be erased."),
        (Lang::Es, Some((n, false))) if n > 0 => {
            format!("Tiene **más de {n} archivos**. Se borrarán.")
        }
        (Lang::En, Some((n, false))) if n > 0 => {
            format!("It has **more than {n} files**. They will be erased.")
        }
        (Lang::Es, _) => "**No puedo ver lo que tiene.** Si hay algo, se borrará.".into(),
        (Lang::En, _) => {
            "**I cannot see what it has.** If there is something, it will be erased.".into()
        }
    };
    let p = Page {
        serious: true,
        chosen: None,
        ..stick(page(
            l,
            l.t("¿Es este?", "Is it this one?"),
            &[&name(l, disk), &has],
            &[
                l.t("Sí, bórralo y úsalo", "Yes, erase it and use it"),
                l.t("No, es otro", "No, another one"),
            ],
        ))
    };
    Ok(choose(screen, &p)? == 0)
}

fn working(l: Lang, stage: Stage, percent: u8) -> Page {
    let (title, words, from, to) = match stage {
        Stage::Fetch => (
            l.t("Descargando.", "Downloading."),
            l.t(
                "Tarda según tu internet. Puedes seguir con lo tuyo, sin cerrar esta ventana.",
                "It depends on your internet. You can go on with your things, without closing this window.",
            ),
            0,
            50,
        ),
        Stage::Check => (
            l.t("Comprobando.", "Checking."),
            l.t(
                "Miro que lo descargado sea el auténtico.",
                "I am making sure that what came is the real one.",
            ),
            50,
            55,
        ),
        Stage::Write => (
            l.t("Grabando el USB.", "Writing the stick."),
            l.t(
                "**No lo quites, por favor.**",
                "**Please do not take it out.**",
            ),
            55,
            85,
        ),
        Stage::Read => (
            l.t("Repasando.", "Going over it."),
            l.t(
                "Lo leo otra vez, para que no falle luego.",
                "I read it again, so that it does not fail later.",
            ),
            85,
            100,
        ),
    };
    Page {
        percent: Some(from + (u16::from(percent.min(100)) * (to - from) as u16 / 100) as u8),
        drawing: if matches!(stage, Stage::Fetch | Stage::Check) {
            Drawing::Boat(0.4)
        } else {
            Drawing::Thing(Thing::Stick)
        },
        ..page(l, title, &[words], &[])
    }
}

/// `false` when another stick is needed.
fn prepare(
    screen: &mut impl Screen,
    l: Lang,
    work: &mut impl Work,
    disk: &Disk,
) -> Result<bool, Gone> {
    loop {
        let done = {
            let mut last = None;
            work.prepare(disk, l, &mut |stage, percent| {
                let p = working(l, stage, percent);
                let new = Some((stage, p.percent));
                if new == last {
                    return true;
                }
                last = new;
                screen.show(&p).is_ok()
            })
        };
        let again = l.t("Probar otra vez", "Try again");
        let (title, words, option) = match done {
            Ok(()) => return Ok(true),
            Err(Trouble::Stopped) => return Err(Gone),
            Err(Trouble::Cut) => {
                let p = Page {
                    drawing: Drawing::Thing(Thing::Cable),
                    ..page(
                        l,
                        l.t("Se ha cortado internet.", "The internet was cut."),
                        &[l.t(
                            "Sigo yo solo en cuanto vuelva, por donde iba.",
                            "I will go on by myself as soon as it is back, from where I was.",
                        )],
                        &[l.t("Probar ahora", "Try now")],
                    )
                };
                screen.rest(&p, Duration::from_secs(10))?;
                continue;
            }
            Err(Trouble::Full) => (
                l.t("No me queda sitio.", "I have no room."),
                l.t(
                    "Necesito 1 GB libre en este ordenador, solo mientras preparo el USB. El USB está como estaba.",
                    "I need 1 GB free on this computer, only while I prepare the stick. The stick is as it was.",
                ),
                again,
            ),
            Err(Trouble::Other) => (
                l.t("Algo no cuadra.", "Something is not right."),
                l.t(
                    "Lo que me ha llegado no es lo que esperaba, así que no lo uso. Prueba otra vez y, si sigue igual, descárgame de nuevo desde mi página.",
                    "What came is not what I expected, so I do not use it. Try again and, if it is the same, download me again from my page.",
                ),
                again,
            ),
            Err(Trouble::Used) => (
                l.t("El USB está ocupado.", "The stick is busy."),
                l.t(
                    "Otro programa lo está usando. Cierra las ventanas que tengan algo suyo abierto. No he escrito nada.",
                    "Another program is using it. Close the windows that have something of it open. I have written nothing.",
                ),
                again,
            ),
            Err(e @ (Trouble::Another | Trouble::Bad | Trouble::Shut)) => {
                let (title, words) = if e == Trouble::Shut {
                    (
                        l.t("No puedo usar este USB.", "I cannot use this stick."),
                        l.t(
                            "Windows no me deja tenerlo para mí solo, así que no he escrito nada. Prueba con otro, o reinicia este ordenador y ábreme otra vez.",
                            "Windows does not let me have it for myself, so I have written nothing. Try another one, or restart this computer and open me again.",
                        ),
                    )
                } else if e == Trouble::Another {
                    (
                        l.t("Ese USB ya no está.", "That stick is not there."),
                        l.t(
                            "Ha cambiado desde que te pregunté, así que no he escrito nada. Empezamos otra vez.",
                            "It has changed since I asked you, so I have written nothing. Let's start again.",
                        ),
                    )
                } else {
                    (
                        l.t("Este USB no va bien.", "This stick does not work well."),
                        l.t(
                            "No ha guardado lo que le he dado, o se ha soltado. Prueba con otro. A veces basta con cambiarlo de agujero.",
                            "It has not kept what I gave it, or it came loose. Try another one. Sometimes another socket is enough.",
                        ),
                    )
                };
                let p = stick(page(l, title, &[words], &[l.t("Seguir", "Go on")]));
                choose(screen, &p)?;
                return Ok(false);
            }
        };
        choose(screen, &page(l, title, &[words], &[option]))?;
    }
}

fn where_to(
    screen: &mut impl Screen,
    l: Lang,
    work: &mut impl Work,
    disk: &Disk,
) -> Result<(), Gone> {
    let p = Page {
        chosen: None,
        ..page(
            l,
            l.t(
                "El USB está listo. ¿Dónde voy a vivir?",
                "The stick is ready. Where will I live?",
            ),
            &[l.t(
                "Lo mejor es un ordenador solo para mí.",
                "The best is a computer just for me.",
            )],
            &[
                l.t("En otro ordenador", "On another computer"),
                l.t("En este mismo", "On this one"),
            ],
        )
    };
    loop {
        if choose(screen, &p)? == 0 {
            return start_by_key(screen, l, false);
        }
        if this_one(screen, l, work, disk)? {
            return Ok(());
        }
    }
}

const MAKERS: [(&str, &str, &str); 7] = [
    ("HP", "**Esc** y luego **F9**", "**Esc** and then **F9**"),
    ("Dell", "**F12**", "**F12**"),
    ("Lenovo", "**F12**", "**F12**"),
    ("Acer", "**F12**", "**F12**"),
    (
        "Asus",
        "**F8**, o **Esc** si es un portátil",
        "**F8**, or **Esc** if it is a laptop",
    ),
    ("MSI", "**F11**", "**F11**"),
    ("Toshiba", "**F12**", "**F12**"),
];

/// Nothing more to do. It stays until the window is closed.
fn bye(screen: &mut impl Screen, l: Lang) -> Result<(), Gone> {
    screen.show(&page(
        l,
        l.t("Nos vemos allí.", "See you there."),
        &[l.t(
            "Yo ya he terminado aquí. Puedes cerrar esta ventana.",
            "I have finished here. You can close this window.",
        )],
        &[],
    ))
}

/// `here` is this same computer, that will be off when the key has to be pressed.
fn start_by_key(screen: &mut impl Screen, l: Lang, here: bool) -> Result<(), Gone> {
    let computer = |p: Page| Page {
        drawing: Drawing::Thing(Thing::Computer),
        ..p
    };
    let mut names: Vec<&str> = MAKERS.iter().map(|m| m.0).collect();
    names.push(l.t("No lo sé", "I don't know"));
    let ask = Page {
        chosen: None,
        ..computer(page(
            l,
            if here {
                l.t(
                    "¿De qué marca es este ordenador?",
                    "What make is this computer?",
                )
            } else {
                l.t(
                    "¿De qué marca es ese ordenador?",
                    "What make is that computer?",
                )
            },
            &[l.t(
                "Cada marca se enciende con una tecla distinta. Te digo la suya.",
                "Each make starts with a different key. I will tell you yours.",
            )],
            &names,
        ))
    };
    loop {
        let maker = MAKERS.get(choose(screen, &ask)?);
        let key = maker.map_or(
            l.t(
                "**F12**. Si no va, prueba F11, F9, F8 y Esc",
                "**F12**. If it does not work, try F11, F9, F8 and Esc",
            ),
            |m| l.t(m.1, m.2),
        );
        let press = match l {
            Lang::Es => format!("Enciéndelo y pulsa enseguida, muchas veces, {key}."),
            Lang::En => format!("Turn it on and press at once, many times, {key}."),
        };
        let (title, first) = if here {
            (
                l.t("Haz una foto a esto.", "Take a photo of this."),
                l.t(
                    "Apaga este ordenador, con el USB y el cable de internet puestos.",
                    "Turn this computer off, with the stick and the internet cable in it.",
                ),
            )
        } else {
            (
                l.t("Llévale el USB.", "Take the stick to it."),
                l.t(
                    "Con el ordenador apagado, ponle el USB y el cable de internet.",
                    "With the computer off, put in the stick and the internet cable.",
                ),
            )
        };
        let p = computer(page(
            l,
            title,
            &[
                first,
                &press,
                l.t(
                    "Saldrá una lista. Elige la línea que diga USB. Allí sigo yo.",
                    "A list will come up. Choose the line that says USB. I go on from there.",
                ),
            ],
            &[
                l.t("Hecho", "Done"),
                l.t("Es de otra marca", "It is of another make"),
            ],
        ));
        if choose(screen, &p)? == 0 {
            return bye(screen, l);
        }
    }
}

/// `false` to choose the place again.
fn this_one(
    screen: &mut impl Screen,
    l: Lang,
    work: &mut impl Work,
    disk: &Disk,
) -> Result<bool, Gone> {
    let p = Page {
        serious: true,
        chosen: None,
        ..page(
            l,
            l.t("Se borrará este Windows.", "This Windows will be erased."),
            &[
                l.t(
                    "**Con tus programas, tus fotos y tus documentos, para siempre.**",
                    "**With your programs, your photos and your documents, for ever.**",
                ),
                l.t(
                    "Copia antes en otro sitio lo que quieras guardar.",
                    "First, copy somewhere else whatever you want to keep.",
                ),
            ],
            &[
                l.t("Primero hago la copia", "I will make the copy first"),
                l.t("Ya tengo copia", "I have a copy"),
            ],
        )
    };
    if choose(screen, &p)? == 0 {
        let p = page(
            l,
            l.t("Sin prisa.", "No hurry."),
            &[l.t(
                "Haz la copia en un disco de fuera, no en el USB que acabo de preparar. Cuando la tengas, sigue por aquí. Si cierras esta ventana, el USB te sigue sirviendo.",
                "Make the copy on an external disk, not on the stick I have just prepared. When you have it, go on here. If you close this window, the stick is still good.",
            )],
            &[l.t("Volver", "Go back")],
        );
        choose(screen, &p)?;
        return Ok(false);
    }
    let mut words = vec![l.t(
        "**Desenchufa el disco donde tengas la copia.** Así nadie lo confunde.",
        "**Unplug the disk where you have the copy.** That way nobody mistakes it.",
    )];
    if work.is_encrypted() != Some(false) {
        words.push(l.t(
            "Este Windows puede estar cerrado con una clave de recuperación. Guárdala antes: está en tu cuenta de Microsoft, en aka.ms/myrecoverykey. Si te arrepientes, Windows podría pedírtela.",
            "This Windows may be locked with a recovery key. Save it first: it is in your Microsoft account, at aka.ms/myrecoverykey. If you change your mind, Windows could ask you for it.",
        ));
    }
    let ready = page(
        l,
        l.t("Antes de reiniciar.", "Before restarting."),
        &words,
        &[l.t("Hecho", "Done"), l.t("Todavía no", "Not yet")],
    );
    if choose(screen, &ready)? != 0 {
        return Ok(false);
    }
    if !work.has_menu() {
        // An old computer has no such menu in Windows.
        start_by_key(screen, l, true)?;
        return Ok(true);
    }
    let line = match l {
        Lang::Es => format!(
            "**2.** La línea que diga **USB** o el nombre del tuyo: {}.",
            name(l, disk)
        ),
        Lang::En => format!(
            "**2.** The line that says **USB** or the name of yours: {}.",
            name(l, disk)
        ),
    };
    let p = page(
        l,
        l.t("Ahora reinicio.", "Now I restart."),
        &[
            l.t(
                "Guarda lo que tengas abierto. Saldrá un menú azul de Windows. Elige estas dos cosas, en este orden:",
                "Save what you have open. A blue Windows menu will come up. Choose these two things, in this order:",
            ),
            l.t("**1. Usar un dispositivo.**", "**1. Use a device.**"),
            &line,
        ],
        &[l.t("Reiniciar", "Restart"), l.t("Todavía no", "Not yet")],
    );
    if choose(screen, &p)? != 0 {
        return Ok(false);
    }
    let Err(why) = work.restart() else {
        let p = page(l, l.t("Hasta ahora.", "See you soon."), &[], &[]);
        screen.show(&p)?;
        return Ok(true);
    };
    eprintln!("{why}");
    let p = page(
        l,
        l.t("No he podido reiniciar.", "I could not restart."),
        &[l.t(
            "Hazlo tú: en el menú de inicio, mantén pulsada la tecla Mayúsculas mientras eliges Reiniciar. Sale el mismo menú azul.",
            "Do it yourself: in the start menu, hold the Shift key while you choose Restart. The same blue menu comes up.",
        )],
        &[l.t("Hecho", "Done")],
    );
    choose(screen, &p)?;
    bye(screen, l)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Presses these, and keeps what it saw. When there are no more, the window is closed.
    #[derive(Default)]
    struct Hands {
        press: VecDeque<char>,
        saw: Vec<Page>,
        lang: &'static str,
    }

    impl Screen for Hands {
        fn speak(&mut self, lang: &'static str) {
            self.lang = lang;
        }
        fn show(&mut self, page: &Page) -> Result<(), Gone> {
            self.saw.push(page.clone());
            Ok(())
        }
        fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
            self.show(page)?;
            match self.press.pop_front() {
                Some('\n') => Ok(Key::Enter),
                Some(c) => Ok(Key::Sign(c)),
                None => Err(Gone),
            }
        }
        /// A dot lets the time go by.
        fn rest(&mut self, page: &Page, _: Duration) -> Result<Option<Key>, Gone> {
            if self.press.front() == Some(&'.') {
                self.press.pop_front();
                self.show(page)?;
                return Ok(None);
            }
            self.ask(page).map(Some)
        }
    }

    impl Hands {
        fn new(press: &str) -> Self {
            Self {
                press: press.chars().collect(),
                ..Self::default()
            }
        }
        fn titles(&self) -> Vec<&str> {
            let mut all: Vec<&str> = self.saw.iter().map(|p| p.title.as_str()).collect();
            all.dedup();
            all
        }
        fn said(&self, text: &str) -> bool {
            self.saw
                .iter()
                .any(|p| p.title.contains(text) || p.words.iter().any(|w| w.contains(text)))
        }
    }

    type Seen = Vec<(Disk, Result<(), No>)>;

    #[derive(Default)]
    struct Fake {
        /// What it sees each time; the last one stays.
        looks: VecDeque<Seen>,
        fails: VecDeque<Trouble>,
        erased: Vec<(String, Lang)>,
        no_menu: bool,
        encrypted: Option<bool>,
        restarts: usize,
        cannot: bool,
    }

    impl Work for Fake {
        fn look(&mut self) -> Seen {
            if self.looks.len() > 1 {
                return self.looks.pop_front().unwrap();
            }
            self.looks.front().cloned().unwrap_or_default()
        }
        fn files(&mut self, _: &Disk) -> Option<(u64, bool)> {
            Some((24, true))
        }
        fn prepare(
            &mut self,
            disk: &Disk,
            lang: Lang,
            tick: &mut dyn FnMut(Stage, u8) -> bool,
        ) -> Result<(), Trouble> {
            assert!(tick(Stage::Fetch, 10));
            if let Some(f) = self.fails.pop_front() {
                return Err(f);
            }
            for s in [Stage::Fetch, Stage::Check, Stage::Write, Stage::Read] {
                assert!(tick(s, 0) && tick(s, 100));
            }
            self.erased.push((disk.name.clone(), lang));
            Ok(())
        }
        fn has_menu(&mut self) -> bool {
            !self.no_menu
        }
        fn is_encrypted(&mut self) -> Option<bool> {
            self.encrypted
        }
        fn restart(&mut self) -> Result<(), String> {
            self.restarts += 1;
            if self.cannot {
                Err("no".into())
            } else {
                Ok(())
            }
        }
    }

    fn a(name: &str) -> (Disk, Result<(), No>) {
        let disk = Disk {
            number: 3,
            usb: true,
            removable: true,
            name: name.into(),
            serial: name.into(),
            size: 15_500_000_000,
            sector: 512,
            media: 0,
        };
        (disk, Ok(()))
    }

    fn with(looks: Vec<Seen>) -> Fake {
        Fake {
            looks: looks.into(),
            ..Fake::default()
        }
    }

    #[test]
    fn from_plugging_it_in_to_the_other_computer() {
        let mut work = with(vec![vec![], vec![], vec![a("Kingston")]]);
        let mut hands = Hands::new("1.1121");
        // Lenovo is 3; here Dell, and done.
        assert_eq!(talk(&mut hands, &mut work), Ok(()));
        assert_eq!(work.erased, [("Kingston".to_owned(), Lang::Es)]);
        assert_eq!(
            hands.titles(),
            [
                "Hola. Soy Odiseus.",
                "Enchufa el USB.",
                "Miro lo que tiene.",
                "¿Es este?",
                "Descargando.",
                "Comprobando.",
                "Grabando el USB.",
                "Repasando.",
                "El USB está listo. ¿Dónde voy a vivir?",
                "¿De qué marca es ese ordenador?",
                "Llévale el USB.",
                "Nos vemos allí.",
            ]
        );
        assert!(hands.said("**Kingston**, de 16 GB") && hands.said("**24 archivos**"));
        assert!(hands.said("**F12**"));
        assert_eq!(hands.lang, "es");
    }

    #[test]
    fn enter_never_erases_and_nothing_is_chosen_by_it_when_it_matters() {
        let mut work = with(vec![vec![], vec![a("Kingston")]]);
        assert_eq!(talk(&mut Hands::new("1\n\n\n\n"), &mut work), Err(Gone));
        assert!(work.erased.is_empty());
        // Another one: it asks again, and does not offer by itself the one that was refused.
        let mut hands = Hands::new("12..");
        assert_eq!(talk(&mut hands, &mut work), Err(Gone));
        assert!(work.erased.is_empty());
        assert_eq!(hands.titles().last(), Some(&"Enchufa el USB."));
    }

    #[test]
    fn one_that_was_already_there_is_offered_only_if_asked() {
        let both = vec![a("Photos"), a("Kingston")];
        let mut work = with(vec![both]);
        let mut hands = Hands::new("2...");
        assert_eq!(talk(&mut hands, &mut work), Err(Gone));
        assert!(!hands.said("Is it this one?"));
        // It is already in, the second, yes.
        let mut hands = Hands::new("21\n21");
        assert_eq!(talk(&mut hands, &mut work), Err(Gone));
        assert_eq!(work.erased, [("Kingston".to_owned(), Lang::En)]);
        // Enter takes none of several.
        assert!(
            hands
                .saw
                .iter()
                .any(|p| p.title == "Which one is it?" && p.chosen.is_none())
        );
    }

    #[test]
    fn it_says_why_another_disk_is_not_good() {
        let mut external = a("My Passport");
        external.1 = Err(No::NotRemovable);
        let mut work = with(vec![
            vec![],
            vec![external.clone()],
            vec![external, a("Kingston")],
        ]);
        let mut hands = Hands::new("1.1");
        assert_eq!(talk(&mut hands, &mut work), Err(Gone));
        assert!(hands.said("Eso es un disco de fuera"));
        assert_eq!(work.erased.len(), 1);
        assert_eq!(work.erased[0].0, "Kingston");
    }

    #[test]
    fn what_fails_is_said_and_can_go_on() {
        let one = || with(vec![vec![], vec![a("Kingston")]]);
        let mut work = one();
        work.fails = [Trouble::Cut, Trouble::Full, Trouble::Other, Trouble::Used].into();
        let mut hands = Hands::new("11.\n\n\n");
        assert_eq!(talk(&mut hands, &mut work), Err(Gone));
        for text in [
            "Se ha cortado internet.",
            "No me queda sitio.",
            "Algo no cuadra.",
            "El USB está ocupado.",
            "El USB está listo.",
        ] {
            assert!(hands.said(text), "{text}");
        }
        for (trouble, text) in [
            (Trouble::Another, "Ese USB ya no está."),
            (Trouble::Bad, "Este USB no va bien."),
        ] {
            let mut work = one();
            work.fails = [trouble].into();
            let mut hands = Hands::new("11\n.");
            assert_eq!(talk(&mut hands, &mut work), Err(Gone));
            // It asks for a stick again, and erases none by itself.
            assert!(hands.said(text) && work.erased.is_empty());
            assert_eq!(hands.titles().last(), Some(&"Enchufa el USB."));
        }
        let mut work = one();
        work.fails = [Trouble::Stopped].into();
        assert_eq!(talk(&mut Hands::new("11"), &mut work), Err(Gone));
    }

    #[test]
    fn in_this_same_computer_it_insists_and_restarts_only_at_the_end() {
        let one = || with(vec![vec![], vec![a("Kingston")]]);
        // The copy first: it does not go on.
        let mut work = one();
        assert_eq!(talk(&mut Hands::new("1121\n"), &mut work), Err(Gone));
        assert_eq!(work.restarts, 0);
        // Not yet, and then yes.
        let mut work = one();
        let mut hands = Hands::new("1122122222211");
        assert_eq!(talk(&mut hands, &mut work), Ok(()));
        assert_eq!(work.restarts, 1);
        assert!(hands.said("Desenchufa el disco") && hands.said("aka.ms/myrecoverykey"));
        assert!(hands.said("Usar un dispositivo") && hands.said("**Kingston**"));
        // Not encrypted, and Windows does not want to.
        let mut work = Fake {
            encrypted: Some(false),
            cannot: true,
            ..one()
        };
        let mut hands = Hands::new("112211\n");
        assert_eq!(talk(&mut hands, &mut work), Ok(()));
        assert!(!hands.said("aka.ms") && hands.said("Mayúsculas"));
        // An old one has no menu: the key of its make.
        let mut work = Fake {
            no_menu: true,
            ..one()
        };
        let mut hands = Hands::new("1122111");
        assert_eq!(talk(&mut hands, &mut work), Ok(()));
        assert!(work.restarts == 0 && hands.said("**F9**"));
    }

    #[test]
    fn sizes_are_the_ones_of_the_box() {
        for (bytes, text) in [
            (15_500_000_000, "16 GB"),
            (31_000_000_000, "32 GB"),
            (62_100_000_000, "64 GB"),
            (3_300_000_000, "3,3 GB"),
            (500_000_000, "500 MB"),
            (1_000_000_000_000, "1 TB"),
        ] {
            assert_eq!(size(Lang::Es, bytes), text);
        }
        assert_eq!(size(Lang::En, 3_300_000_000), "3.3 GB");
    }
}
