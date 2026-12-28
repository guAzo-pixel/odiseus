//! From the word that was written to the restart: what is on the screen while it is installed, and what
//! happens when something fails (docs/specs/usb-install.md, R13 to R18).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::computer::{Disk, Judged, Seen};
use crate::install::{self, Download, Trouble};
use crate::letters::{Drawing, Gone, Page, Screen, Thing};
use crate::stick::{self, Lang, choose, page};

type Tick<'a> = &'a mut dyn FnMut(u8);

/// What is done to the computer. The tests have their own. `finish` says whether it will start with the new disk.
pub trait Work {
    fn download(&mut self, tick: Tick) -> Result<PathBuf, Trouble>;
    fn erase(&mut self, image: &Path, tick: Tick) -> Result<(), Trouble>;
    fn finish(&mut self, tick: Tick) -> Result<bool, Trouble>;
    fn online(&mut self) -> bool;
    fn stick_is_in(&mut self) -> bool;
    fn restart(&mut self);
}

pub struct Real {
    chosen: Judged,
    all: Vec<Disk>,
    lang: Lang,
    download: Download,
    /// Where the kernel has it. Asking for it needs no program.
    stick: Option<PathBuf>,
}

impl Real {
    pub fn new(chosen: Judged, seen: &Seen, lang: Lang) -> Self {
        Self {
            chosen,
            all: seen.disks.iter().map(|j| j.disk.clone()).collect(),
            lang,
            download: Download::default(),
            stick: install::where_the_stick_is(),
        }
    }
}

impl Work for Real {
    fn download(&mut self, tick: Tick) -> Result<PathBuf, Trouble> {
        self.download.go(tick)
    }
    fn erase(&mut self, image: &Path, tick: Tick) -> Result<(), Trouble> {
        install::erase(&self.chosen, &self.all, image, tick)
    }
    fn finish(&mut self, tick: Tick) -> Result<bool, Trouble> {
        install::finish(&self.chosen, self.lang.code(), tick).map(|first| {
            install::stay_in_memory();
            first || self.all.len() == 1
        })
    }
    fn online(&mut self) -> bool {
        stick::online()
    }
    fn stick_is_in(&mut self) -> bool {
        self.stick.as_ref().is_some_and(|p| p.exists())
    }
    fn restart(&mut self) {
        install::restart();
    }
}

/// It comes back when there is something to choose again. If all goes well, the computer restarts.
pub fn move_in(screen: &mut impl Screen, l: Lang, work: &mut impl Work) -> Result<(), Gone> {
    let (mut failed, mut most) = (0, 0);
    let image = loop {
        let done = {
            let mut tick = progress(|n| screen.show(&fetching(l, n)), 0, 35);
            tick(most);
            work.download(&mut |n| {
                // As long as it goes on, it can be cut as many times as it wants.
                if n > most {
                    (failed, most) = (0, n);
                }
                tick(n);
            })
        };
        match done {
            Ok(image) => break image,
            Err(Trouble::Cut(why)) if failed < 5 => {
                eprintln!("{why}");
                screen.rest(&cut(l, false), Duration::from_secs(10))?;
                failed += u8::from(work.online());
            }
            Err(Trouble::False) => {
                (failed, most) = (0, 0);
                let words = [
                    l.t(
                        "Lo que he descargado no lleva la firma buena, así que no lo uso.",
                        "What I downloaded does not carry the right signature, so I won't use it.",
                    ),
                    nothing_erased(l),
                ];
                let title = l.t("Esto no es auténtico.", "This is not genuine.");
                let again = [l.t("Descargarlo otra vez", "Download it again")];
                choose(screen, &page(l, title, words, &again))?;
            }
            Err(e) => return untouched(screen, l, &e),
        }
    };
    let done = {
        let mut tick = progress(|n| screen.show(&settling(l, n)), 35, 55);
        tick(0);
        work.erase(&image, &mut tick)
    };
    if !matches!(done, Err(Trouble::Changed | Trouble::Before(_))) {
        stick::ERASED.set(true);
    }
    match done {
        Ok(()) => {}
        Err(e @ (Trouble::Changed | Trouble::Before(_))) => return untouched(screen, l, &e),
        Err(e) => return half(screen, l, &e),
    }
    failed = 0;
    let first = loop {
        let done = {
            let mut tick = progress(|n| screen.show(&settling(l, n)), 55, 100);
            tick(0);
            work.finish(&mut tick)
        };
        match done {
            Ok(first) => break first,
            Err(Trouble::Cut(why)) if failed < 3 => {
                eprintln!("{why}");
                // With internet, it is something else, and trying for ever would not help.
                failed += u8::from(work.online());
                screen.rest(&cut(l, true), Duration::from_secs(10))?;
            }
            Err(e) => return half(screen, l, &e),
        }
    };
    let end = |words: &[String]| Page {
        words: words.to_vec(),
        ..page(
            l,
            l.t("Ya estoy en casa.", "I am home."),
            [],
            &[l.t("Ya lo he sacado", "I have taken it out")],
        )
    };
    let mut words = vec![l.t(
        "Saca el USB. Me reinicio y te espero aquí.",
        "Take the stick out. I will restart and wait for you here.",
    )];
    if !first {
        words.push(l.t(
            "Si al volver sale otro sistema, entra en los ajustes del ordenador (suele ser F2 o Supr) y pon mi disco el primero.",
            "If another system comes up instead, go into the computer's settings (usually F2 or Del) and put my disk the first.",
        ));
    }
    let page = end(&words);
    while choose(screen, &page)?.is_none() {}
    if work.stick_is_in() {
        let still = Page {
            drawing: Drawing::Thing(Thing::Stick),
            ..end(&[l.t(
                "Todavía veo el USB. Sácalo ahora, y pulsa otra vez.",
                "I still see the stick. Take it out now, and press again.",
            )])
        };
        while choose(screen, &still)?.is_none() {}
    }
    work.restart();
    Ok(())
}

/// Shows each number once, between `from` and `to`.
fn progress(mut show: impl FnMut(u8) -> Result<(), Gone>, from: u8, to: u8) -> impl FnMut(u8) {
    let mut last = None;
    move |n| {
        let n = from + (u16::from(n.min(100)) * u16::from(to - from) / 100) as u8;
        // It never goes back.
        if last.is_none_or(|l| n > l) {
            last = Some(n);
            // The work goes on even if nobody can see it.
            let _ = show(n);
        }
    }
}

fn working(l: Lang, title: String, words: Vec<String>, percent: u8) -> Page {
    Page {
        title,
        words,
        percent: Some(percent),
        hint: l.t(
            "No hace falta que toques nada",
            "You don't need to touch anything",
        ),
        drawing: Drawing::Boat(f32::from(percent) / 100.0),
        ..Page::default()
    }
}

fn fetching(l: Lang, n: u8) -> Page {
    let words = vec![
        if stick::ERASED.get() {
            nothing_erased(l)
        } else {
            l.t(
                "**Todavía no he borrado nada.**",
                "**I have erased nothing yet.**",
            )
        },
        l.t("Puedes irte y volver.", "You can leave and come back."),
    ];
    working(
        l,
        l.t("Voy a por mis cosas.", "I am fetching my things."),
        words,
        n,
    )
}

fn settling(l: Lang, n: u8) -> Page {
    let mut words = vec![l.t(
        "**No apagues el ordenador, por favor.**",
        "**Please don't turn the computer off.**",
    )];
    if n > 60 {
        words.push(l.t("Ya queda menos.", "Less to go now."));
    }
    working(l, l.t("Me estoy instalando.", "I am moving in."), words, n)
}

fn nothing_erased(l: Lang) -> String {
    format!("**{}**", stick::nothing_erased(l))
}

fn cut(l: Lang, erased: bool) -> Page {
    let words = [
        if erased {
            l.t(
                "El disco ya está borrado, pero no se ha roto nada.",
                "The disk is already erased, but nothing is broken.",
            )
        } else {
            nothing_erased(l)
        },
        l.t(
            "Cuando vuelva, sigo yo solo desde donde estaba.",
            "When it comes back, I go on by myself from where I was.",
        ),
    ];
    let title = l.t("Se ha cortado internet.", "The internet went away.");
    Page {
        drawing: Drawing::Boat(if erased { 0.55 } else { 0.31 }),
        ..page(l, title, words, &[l.t("Probar ahora", "Try now")])
    }
}

/// Something failed before erasing.
fn untouched(screen: &mut impl Screen, l: Lang, e: &Trouble) -> Result<(), Gone> {
    eprintln!("{e:?}");
    let (title, why) = if *e == Trouble::Changed {
        (
            l.t("Los discos han cambiado.", "The disks have changed."),
            l.t(
                "No están igual que cuando elegiste, así que me paro. Miramos otra vez.",
                "They are not as they were when you chose, so I stop. We look again.",
            ),
        )
    } else {
        (
            l.t("No he podido seguir.", "I could not go on."),
            l.t(
                "Miramos otra vez. Si se repite, apaga el ordenador y vuelve a encenderlo.",
                "We look again. If it happens again, turn the computer off and on.",
            ),
        )
    };
    let again = [l.t("Mirar otra vez", "Look again")];
    choose(screen, &page(l, title, [nothing_erased(l), why], &again)).map(|_| ())
}

fn half(screen: &mut impl Screen, l: Lang, e: &Trouble) -> Result<(), Gone> {
    let why = match e {
        Trouble::Cut(why) | Trouble::Other(why) => why.clone(),
        e => format!("{e:?}"),
    };
    eprintln!("{why}");
    let title = l.t("Me he quedado a medias.", "I was left halfway.");
    let words = [l.t(
        "El disco ya está borrado, pero no se ha roto nada más. Podemos empezar otra vez.",
        "The disk is already erased, but nothing else is broken. We can start again.",
    )];
    let options = [
        l.t("Empezar otra vez", "Start again"),
        l.t("Más datos", "More details"),
    ];
    let ask = Page {
        drawing: Drawing::Boat(0.55),
        ..page(l, title, words, &options)
    };
    let short: String = why.chars().filter(|c| !c.is_control()).take(200).collect();
    let more = page(
        l,
        l.t("Lo que ha pasado.", "What happened."),
        [
            l.t(
                "Si se repite, puede que el disco esté fallando. Esto es lo que ha dicho:",
                "If it happens again, the disk may be failing. This is what it said:",
            ),
            short,
        ],
        &[l.t("Volver", "Back")],
    );
    while choose(screen, &ask)? == Some(1) {
        choose(screen, &more)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::letters::Key;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Hands(Vec<String>);

    impl Screen for Hands {
        fn show(&mut self, page: &Page) -> Result<(), Gone> {
            assert!(page.rows() <= 23, "{page:?}");
            if self.0.last() != Some(&page.title) {
                self.0.push(page.title.clone());
            }
            Ok(())
        }
        fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
            self.show(page)?;
            Ok(Key::Enter)
        }
        fn rest(&mut self, page: &Page, _: Duration) -> Result<Option<Key>, Gone> {
            self.show(page).map(|()| None)
        }
    }

    /// Fails as it is told, and keeps what it was asked to do.
    #[derive(Default)]
    struct Fake {
        download: VecDeque<Trouble>,
        erase: VecDeque<Trouble>,
        finish: VecDeque<Trouble>,
        online: bool,
        done: String,
    }

    impl Fake {
        fn end(&mut self, what: &str, fails: Option<Trouble>, tick: Tick) -> Result<(), Trouble> {
            self.done += what;
            tick(50);
            tick(20);
            fails.map_or(Ok(()), Err)
        }
    }

    impl Work for Fake {
        fn download(&mut self, tick: Tick) -> Result<PathBuf, Trouble> {
            let f = self.download.pop_front();
            self.end("d", f, tick).map(|()| PathBuf::new())
        }
        fn erase(&mut self, _: &Path, tick: Tick) -> Result<(), Trouble> {
            let f = self.erase.pop_front();
            self.end("e", f, tick)
        }
        fn finish(&mut self, tick: Tick) -> Result<bool, Trouble> {
            let f = self.finish.pop_front();
            self.end("f", f, tick).map(|()| false)
        }
        fn online(&mut self) -> bool {
            self.online
        }
        fn stick_is_in(&mut self) -> bool {
            true
        }
        fn restart(&mut self) {
            self.done += "r";
        }
    }

    fn cut() -> Trouble {
        Trouble::Cut("no internet".into())
    }

    fn after(mut fake: Fake) -> (String, Vec<String>) {
        let mut hands = Hands::default();
        move_in(&mut hands, Lang::Es, &mut fake).unwrap();
        (fake.done, hands.0)
    }

    #[test]
    fn it_goes_on_by_itself_when_internet_comes_back() {
        let (done, seen) = after(Fake {
            download: [cut(), Trouble::False, cut()].into(),
            finish: vec![cut(); 9].into(),
            ..Fake::default()
        });
        assert_eq!(done, format!("dddde{}r", "f".repeat(10)));
        assert_eq!(seen[1], "Se ha cortado internet.");
        assert_eq!(seen[3], "Esto no es auténtico.");
        assert_eq!(seen.last().unwrap(), "Ya estoy en casa.");
    }

    #[test]
    fn it_never_says_that_nothing_was_erased_when_it_was() {
        let erase = |e: Trouble| {
            after(Fake {
                erase: vec![e].into(),
                ..Fake::default()
            });
            [
                nothing_erased(Lang::Es),
                fetching(Lang::Es, 0).words[0].clone(),
            ]
        };
        for e in [Trouble::Changed, Trouble::Before("x".into())] {
            assert!(erase(e).iter().all(|t| !t.contains("Esta vez")));
        }
        let said = erase(Trouble::Other("x".into()));
        assert!(said.iter().all(|t| t.contains("Esta vez")), "{said:?}");
    }

    #[test]
    fn it_stops_where_it_should() {
        let with = |download: Vec<Trouble>, erase: Vec<Trouble>, finish: Vec<Trouble>| {
            let (done, seen) = after(Fake {
                download: download.into(),
                erase: erase.into(),
                finish: finish.into(),
                online: true,
                ..Fake::default()
            });
            (done, seen.last().unwrap().clone())
        };
        let other = || vec![Trouble::Other("x\n".into())];
        let is = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            with(other(), vec![], vec![]),
            is("d", "No he podido seguir.")
        );
        assert_eq!(
            with(vec![], vec![Trouble::Changed], vec![]),
            is("de", "Los discos han cambiado.")
        );
        assert_eq!(
            with(vec![], other(), vec![]),
            is("de", "Me he quedado a medias.")
        );
        let before = vec![Trouble::Before("x".into())];
        assert_eq!(
            with(vec![], before, vec![]),
            is("de", "No he podido seguir.")
        );
        // The first one went on a little, so it does not count.
        assert_eq!(
            with(vec![cut(); 9], vec![], vec![]),
            is("dddddd", "No he podido seguir.")
        );
        assert_eq!(
            with(vec![], vec![], other()),
            is("def", "Me he quedado a medias.")
        );
        // With internet, a step that always fails is not tried for ever.
        assert_eq!(
            with(vec![], vec![], vec![cut(); 9]),
            is("deffff", "Me he quedado a medias.")
        );
    }

    #[test]
    fn numbers_never_go_back() {
        let mut seen = Vec::new();
        {
            let mut tick = progress(
                |n| {
                    seen.push(n);
                    Ok(())
                },
                55,
                100,
            );
            for n in [0, 50, 50, 20, 100, 200] {
                tick(n);
            }
        }
        assert_eq!(seen, [55, 77, 100]);
    }
}
