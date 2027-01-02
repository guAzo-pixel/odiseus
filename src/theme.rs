//! The theme of the player, built here from a closed list of choices (spec: player-look, R13).
//!
//! It is the design Marcos approved, moved from the script of its page to the server. The big
//! template in `look/theme.css.tpl` is the CSS of that design with its `${...}` holes, and this
//! fills them. The names of the drawings and of the CSS variables are the ones of the design.

use base64::Engine;
use serde::{Deserialize, Serialize};

const TEMPLATE: &str = include_str!("look/theme.css.tpl");
const BUTTONS: &str = include_str!("look/buttons.json");

macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $design:literal),+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name { #[default] $($variant),+ }
        impl $name {
            /// How the design calls it.
            fn design(self) -> &'static str {
                match self { $(Self::$variant => $design),+ }
            }
        }
    };
}

choice!(Ground { Black = "negro", Blue = "azul", Wine = "vino", Paper = "papel" });
choice!(Sea { Odyssey = "odisea", Olympus = "olimpo", Cyclops = "ciclope", Ithaca = "itaca" });
choice!(Hull { Red = "red", Blue = "blue", Olive = "olive", Gold = "gold" });
choice!(Sail { Eye = "eye", Sun = "sun", Waves = "waves", Stripes = "stripes", Letter = "letter", Plain = "plain" });
choice!(Drawings { Yes = "si", No = "no" });
choice!(Corners { Soft = "suaves", Round = "redondas", Square = "rectas" });
choice!(Letters { Normal = "normal", Large = "grande" });
choice!(Contrast { Normal = "normal", High = "alto" });
choice!(Motion { Device = "aparato", Calm = "tranquilo", Still = "quieto", Lively = "vivo" });
/// The language of the few words the theme writes in the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    En,
    Es,
}

/// The longest name for the home cinema.
pub const NAME_LENGTH: usize = 24;

/// Everything that can be chosen. Nothing else reaches the player.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choices {
    pub ground: Ground,
    pub sea: Sea,
    pub hull: Hull,
    pub sail: Sail,
    pub drawings: Drawings,
    pub corners: Corners,
    pub letters: Letters,
    pub contrast: Contrast,
    pub motion: Motion,
    /// The words on top of the start page. Only the characters of `name_allowed`.
    pub name: String,
}

/// Letters, numbers, spaces and a little punctuation: nothing that can end a CSS string.
fn name_allowed(c: char) -> bool {
    c.is_alphanumeric() || " .,:;!?¡¿'’-&+·()".contains(c)
}

impl Choices {
    pub fn check(&self) -> Result<(), String> {
        match self.name.chars().count() <= NAME_LENGTH && self.name.chars().all(name_allowed) {
            true => Ok(()),
            false => Err(format!(
                "the name can have {NAME_LENGTH} letters, numbers, spaces and simple punctuation"
            )),
        }
    }

    fn options(&self) -> [(&'static str, &'static str); 9] {
        [
            ("suelo", self.ground.design()),
            ("mar", self.sea.design()),
            ("casco", self.hull.design()),
            ("vela", self.sail.design()),
            ("esquinas", self.corners.design()),
            ("letra", self.letters.design()),
            ("contraste", self.contrast.design()),
            ("movimiento", self.motion.design()),
            ("dibujos", self.drawings.design()),
        ]
    }
}

struct Ground_ {
    f: &'static str,
    c: &'static str,
    o: &'static str,
    l: &'static str,
    t: &'static str,
    s: &'static str,
    b: &'static str,
}

fn ground(g: Ground) -> Ground_ {
    let [f, c, o, l, t, s, b] = match g {
        Ground::Black => [
            "#07080c", "#11131b", "#1c2030", "#2a3042", "#f4f4ee", "#aeb6ca", "#5a6480",
        ],
        Ground::Blue => [
            "#0a1238", "#131d4c", "#1b2a63", "#2c3a78", "#f4f4ee", "#b4bddb", "#6f80bd",
        ],
        Ground::Wine => [
            "#210a1b", "#321329", "#451a3a", "#56304b", "#f4f4ee", "#c9b6c3", "#97808f",
        ],
        Ground::Paper => [
            "#f1efe6", "#fbfaf4", "#dcdfe8", "#c4c4bd", "#12162a", "#4b5268", "#737a8f",
        ],
    };
    Ground_ {
        f,
        c,
        o,
        l,
        t,
        s,
        b,
    }
}

fn seas(s: Sea) -> [&'static str; 5] {
    match s {
        Sea::Odyssey => ["#0e1b52", "#1a3bc4", "#2f63ff", "#7db8ff", "#ffffff"],
        Sea::Olympus => ["#241052", "#4c22a6", "#7f45f0", "#c4a2ff", "#ffffff"],
        Sea::Cyclops => ["#06332a", "#0b6a50", "#14a877", "#8cf0c2", "#ffffff"],
        Sea::Ithaca => ["#3a1a08", "#8a3d10", "#e0701e", "#ffbe73", "#ffffff"],
    }
}

fn ink(s: Sea) -> &'static str {
    match s {
        Sea::Odyssey => "#1f45e0",
        Sea::Olympus => "#5a2bc9",
        Sea::Cyclops => "#0b6a50",
        Sea::Ithaca => "#8a3d10",
    }
}

/// The kinds of library of Jellyfin, and the island of each.
const LIBRARIES: [(&str, &str); 10] = [
    ("movies", "movies"),
    ("tvshows", "tvshows"),
    ("music", "music"),
    ("musicvideos", "music"),
    ("books", "books"),
    ("homevideos", "photos2"),
    ("photos", "photos2"),
    ("boxsets", "boxsets"),
    ("playlists", "playlists"),
    ("livetv", "tvshows"),
];

fn islands() -> Vec<&'static str> {
    let mut all = Vec::new();
    for (_, island) in LIBRARIES {
        if !all.contains(&island) {
            all.push(island);
        }
    }
    all.push("other");
    all
}

/// The drawings these choices need: what the template calls each one, and its file.
fn pieces(c: &Choices) -> Vec<(String, String)> {
    let paper = c.ground == Ground::Paper;
    let q = if paper { "p" } else { "n" };
    let sea = c.sea.design();
    let m = format!("{q}-{sea}");
    let still = c.motion == Motion::Still;
    let drawn = c.drawings == Drawings::Yes;
    let furrow = if still || !drawn { "png" } else { "webp" };
    let mut p: Vec<(String, String)> = [
        ("logo", format!("nombre-{q}.svg")),
        ("barquito", format!("barquito-{q}.svg")),
        ("mini", format!("mini-{q}.svg")),
        ("iconos", "iconos.woff2".into()),
        ("surcoq", format!("surco-{sea}.png")),
        ("surco", format!("surco-{sea}.{furrow}")),
        ("marq", format!("mar-{m}.png")),
    ]
    .map(|(k, f)| (k.to_owned(), f))
    .into();
    if !drawn {
        return p;
    }
    let (hull, sail) = (c.hull.design(), c.sail.design());
    let f = if still { "png" } else { "webp" };
    for (k, file) in [
        ("letras", format!("letras-{}.png", c.ground.design())),
        ("estrellas", format!("estrellas-{q}.png")),
        ("espumaq", format!("espuma-{m}.png")),
        ("cascoq", format!("casco-{q}-{hull}-{sail}.png")),
        ("puerta", format!("puerta-{q}.png")),
        ("rio", format!("rio-{m}.webp")),
    ] {
        p.push((k.to_owned(), file));
    }
    for k in islands() {
        for z in ["isla", "islaluz", "filo"] {
            p.push((format!("{z}-{k}"), format!("{z}-{m}-{k}.png")));
        }
        for z in ["signo", "signoluz"] {
            p.push((format!("{z}-{k}"), format!("{z}-{q}-{k}.png")));
        }
    }
    for (k, file) in [
        ("mar", format!("mar-{m}.{f}")),
        ("espuma", format!("espuma-{m}.{f}")),
        ("casco", format!("casco-{q}-{hull}-{sail}.{f}")),
    ] {
        p.push((k.to_owned(), file));
    }
    p
}

/// JavaScript's `Math.round`.
fn round(n: f64) -> i64 {
    (n + 0.5).floor() as i64
}

/// JavaScript's `+n.toFixed(3)`.
fn fixed(n: f64) -> String {
    let text = format!("{n:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn rgb(hex: &str) -> [u8; 3] {
    [1, 3, 5].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("written above"))
}

struct Theme<'a> {
    c: &'a Choices,
    words: Language,
    s: Ground_,
    m: [&'static str; 5],
    paper: bool,
    drawn: bool,
    lively: bool,
    used: Vec<String>,
}

impl<'a> Theme<'a> {
    fn new(c: &'a Choices, words: Language) -> Self {
        let mut s = ground(c.ground);
        let paper = c.ground == Ground::Paper;
        if c.contrast == Contrast::High {
            s.s = s.t;
            let line = if paper { "#12162a" } else { "#d5d8e2" };
            (s.l, s.b) = (line, line);
        }
        let drawn = c.drawings == Drawings::Yes;
        Theme {
            c,
            words,
            s,
            m: seas(c.sea),
            paper,
            drawn,
            lively: drawn && c.motion != Motion::Still,
            used: Vec::new(),
        }
    }

    /// The main colour, and what is written on it.
    fn main(&self) -> &'static str {
        if self.paper {
            ink(self.c.sea)
        } else {
            "#ffd83d"
        }
    }

    fn on_main(&self) -> &'static str {
        if self.paper { "#ffffff" } else { "#14120a" }
    }

    fn radius(&self, n: f64) -> String {
        let r = match self.c.corners {
            Corners::Soft => 12.0,
            Corners::Round => 22.0,
            Corners::Square => 0.0,
        };
        format!("{}px", round(r * n))
    }

    fn size(&self, n: f64, unit: &str) -> String {
        let g = match self.c.letters {
            Letters::Large => 1.18,
            Letters::Normal => 1.0,
        };
        format!("{}{unit}", fixed(n * g))
    }

    fn name(&self) -> String {
        let typed = self.c.name.trim();
        let usual = match self.words {
            Language::Es => "Cine en casa.",
            Language::En => "Home cinema.",
        };
        let name = if typed.is_empty() { usual } else { typed };
        // Already checked: nothing in it needs escaping, and this is what would do it.
        serde_json::Value::from(name)
            .to_string()
            .replace('<', "\u{e000}")
    }

    fn drawing(&mut self, k: &str) -> String {
        if !self.used.iter().any(|u| u == k) {
            self.used.push(k.to_owned());
        }
        format!("var(--o-{k})")
    }

    /// The bar of the player: the sea, and the wave with the ship.
    fn furrow(&mut self, k: f64) -> String {
        let surco = self.drawing("surco");
        format!(
            "height:{}px!important;background:{surco} right 0/{}px {}px repeat-x!important;{SHARP}",
            44.0 * k,
            768.0 * k,
            116.0 * k
        )
    }

    fn wave(&mut self, k: f64) -> String {
        let surco = self.drawing("surco");
        format!(
            "content:\"\";position:absolute;right:{}px;top:{}px;width:{}px;height:{}px;background:{surco} 0 {}px/{}px {}px no-repeat;pointer-events:none;{SHARP}",
            -112.0 * k,
            -28.0 * k,
            132.0 * k,
            72.0 * k,
            -44.0 * k,
            768.0 * k,
            116.0 * k
        )
    }

    fn arrives(&self, name: &str) -> String {
        match self.lively {
            true => format!(
                "-webkit-animation:{name} 1.32s cubic-bezier(.65,0,.35,1) both;animation:{name} 1.32s cubic-bezier(.65,0,.35,1) both"
            ),
            false => String::new(),
        }
    }

    fn from(&self, name: &str, position: &str) -> String {
        match self.lively {
            true => format!(
                "@-webkit-keyframes {name}{{from{{background-position:{position}}}}}@keyframes {name}{{from{{background-position:{position}}}}}"
            ),
            false => String::new(),
        }
    }

    /// The start page, for each kind of device: scale, distance to the right and height of
    /// the horizon.
    fn start(&self, n: &str, q: &str, k: f64, d: f64, y: f64, island: f64) -> String {
        let ship = format!(
            "background-repeat:repeat,no-repeat,repeat-x;background-size:{}px {}px,{}px {}px,{}px {}px;background-position:0 0,right {d}px top {}px,left top",
            128.0 * k,
            128.0 * k,
            640.0 * k,
            416.0 * k,
            1536.0 * k,
            400.0 * k,
            y - 344.0 * k
        );
        let water = format!(
            "background-repeat:no-repeat,repeat-x;background-size:{}px {}px,{}px {}px;background-position:right {d}px top,right {}px top",
            640.0 * k,
            232.0 * k,
            1536.0 * k,
            232.0 * k,
            d - 440.0 * k
        );
        let (boat, sea) = (format!("odiseus-b{n}"), format!("odiseus-e{n}"));
        let section = format!("{q}.homeSectionsContainer");
        let card = format!("{section} .card[data-type=CollectionFolder]");
        let tall = round(256.0 * island);
        let (a, b, c) = (128.0 * island, 320.0 * island, 256.0 * island);
        [
            format!("{section}{{{ship}}}"),
            format!("{section}::after{{top:{}px;height:{}px;{water}}}", y - 32.0 * k, 232.0 * k),
            format!("{section}{{{}}}", self.arrives(&boat)),
            format!("{section}::after{{{}}}", self.arrives(&sea)),
            format!(
                "{}{}",
                self.from(&boat, &format!("0 0,right 100vw top {}px,left top", y - 344.0 * k)),
                self.from(&sea, &format!("right 100vw top,right {}px top", d - 440.0 * k))
            ),
            format!("{section}::before{{height:{}px}}", y - tall as f64 + round(42.0 * island) as f64),
            format!("{card} .cardScalable{{height:{tall}px!important}}"),
            format!("{card} .cardImageContainer{{background-size:{a}px {a}px,{b}px {c}px!important;background-position:0 0,center bottom!important;-webkit-mask-size:{b}px {c}px;mask-size:{b}px {c}px}}"),
            format!("{card} .cardScalable::before{{background-size:{b}px {c}px,{a}px {a}px,{b}px {c}px;-webkit-mask-size:{b}px {c}px;mask-size:{b}px {c}px}}"),
            format!("{card} .cardScalable::after{{background-size:{b}px {c}px}}"),
            format!("{card} .cardBox::after{{top:{}px;height:{}px;background-size:{b}px {c}px}}", round(228.0 * island + 34.0 * k), round(110.0 * island)),
            format!("{card} .cardText{{margin-top:{}px!important}}", round(82.0 * island + 34.0 * k - 8.0)),
            format!("{section}>.section0{{margin-bottom:{}px!important}}", round(34.0 * k)),
        ]
        .join("\n")
    }

    fn buttons(&self) -> String {
        let all: Vec<(Vec<String>, String)> =
            serde_json::from_str(BUTTONS).expect("written by the design");
        let rules = all.iter().map(|(names, path)| {
            let mask = format!("url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cpath d='{path}'/%3E%3C/svg%3E\") center/contain no-repeat");
            let q: Vec<String> = names.iter().map(|k| format!("svg[data-testid={k}Icon]")).collect();
            let inside: Vec<String> = q.iter().map(|k| format!("{k}>*")).collect();
            format!(
                "{}{{background:currentColor;-webkit-mask:{mask};mask:{mask}}}{}{{opacity:0}}",
                q.join(","),
                inside.join(",")
            )
        });
        rules.collect::<Vec<_>>().join("\n")
    }

    fn island(z: &str, s: &str) -> String {
        format!(".homeSectionsContainer .card[data-type=CollectionFolder]{s} .cardScalable{z}")
    }

    fn reflection(s: &str) -> String {
        format!(".homeSectionsContainer .card[data-type=CollectionFolder]{s} .cardBox::after")
    }

    fn library_islands(&mut self) -> String {
        let rules: Vec<String> = LIBRARIES
            .iter()
            .map(|(kind, island)| {
                let d = self.drawing(&format!("isla-{island}"));
                let letters = self.drawing("letras");
                let at = Self::island(" .cardImageContainer", &format!("[data-collectiontype={kind}]"));
                format!("{at}{{background-image:{letters},{d}!important;-webkit-mask-image:{d};mask-image:{d}}}")
            })
            .collect();
        rules.join("\n")
    }

    fn lit_islands(&mut self) -> String {
        let mut all = vec![("other".to_owned(), String::new())];
        all.extend(
            LIBRARIES.map(|(kind, v)| (v.to_owned(), format!("[data-collectiontype={kind}]"))),
        );
        let rules: Vec<String> = all
            .iter()
            .map(|(v, s)| {
                let edge = self.drawing(&format!("filo-{v}"));
                let letters = self.drawing("letras");
                let light = self.drawing(&format!("islaluz-{v}"));
                let sign = self.drawing(&format!("signo-{v}"));
                let signlit = self.drawing(&format!("signoluz-{v}"));
                let before = Self::island("::before", s);
                let after = Self::island("::after", s);
                let hover = Self::island("::after", &format!("{s}:hover"));
                let focus = Self::island("::after", &format!("{s}:focus"));
                format!("{before}{{background-image:{edge},{letters},{light};-webkit-mask-image:{edge},{light};mask-image:{edge},{light}}}\n{after}{{background-image:{sign}}}\n{hover},{focus}{{background-image:{signlit}}}")
            })
            .collect();
        rules.join("\n")
    }

    fn library_reflections(&mut self) -> String {
        let rules: Vec<String> = LIBRARIES
            .iter()
            .map(|(kind, island)| {
                let d = self.drawing(&format!("isla-{island}"));
                let at = Self::reflection(&format!("[data-collectiontype={kind}]"));
                format!("{at}{{background-image:{d}}}")
            })
            .collect();
        rules.join("\n")
    }

    /// The value of one `${...}` of the template.
    fn value(&mut self, expr: &str, font: &str, icons: &str) -> String {
        let s = &self.s;
        let drawn = self.drawn;
        let paper = self.paper;
        let pick = |a: &str, b: &str| if paper { a } else { b }.to_owned();
        let [r, g, b] = rgb(s.f);
        let shade = |a: &str| format!("rgba({r},{g},{b},{a})");
        let comma = |hex: &str| {
            let [r, g, b] = rgb(hex);
            format!("{r} {g} {b}")
        };
        // `u('name')` uses a drawing.
        if let Some(k) = expr.strip_prefix("u('").and_then(|e| e.strip_suffix("')")) {
            return self.drawing(k);
        }
        match expr {
            "INICIO" => match self.words {
                Language::Es => "Inicio",
                Language::En => "Home",
            }
            .into(),
            "LETRA" => font.into(),
            "a.iconos.replace('data:image/','data:font/')" => icons.into(),
            "S.f" => s.f.into(),
            "S.c" => s.c.into(),
            "S.o" => s.o.into(),
            "S.l" => s.l.into(),
            "S.t" => s.t.into(),
            "S.s" => s.s.into(),
            "S.b" => s.b.into(),
            "canal(S.c).join(' ')" => comma(s.c),
            "canal(P).join(' ')" => comma(self.main()),
            "P" => self.main().into(),
            "PT" => self.on_main().into(),
            "W" => self.m[if paper { 1 } else { 2 }].into(),
            "M[3]" => self.m[3].into(),
            "rgba(S.f,.72)" => shade("0.72"),
            "rgba(S.f,papel?.9:.82)" => shade(&pick("0.9", "0.82")),
            "rgba(S.f,0)" => shade("0"),
            "rgba(S.f,dib?.75:1)" => shade(if drawn { "0.75" } else { "1" }),
            "rgba(S.f,.94)" => shade("0.94"),
            "rgba(S.f,.55)" => shade("0.55"),
            "rgba(S.f,.6)" => shade("0.6"),
            "r(1)" => self.radius(1.0),
            "r(.8)" => self.radius(0.8),
            "r(.6)" => self.radius(0.6),
            "r(.4)" => self.radius(0.4),
            "r(1.2)" => self.radius(1.2),
            "e(5.4)" => self.size(5.4, "rem"),
            "e(3.5)" => self.size(3.5, "rem"),
            "e(4.6)" => self.size(4.6, "rem"),
            "e(2.9)" => self.size(2.9, "rem"),
            "e(1.5)" => self.size(1.5, "rem"),
            "e(1.9)" => self.size(1.9, "rem"),
            "ej(1.75)" => self.size(1.75, "em"),
            "ej(1.3)" => self.size(1.3, "em"),
            "ej(1.25)" => self.size(1.25, "em"),
            "surco(1)" => self.furrow(1.0),
            "surco(2)" => self.furrow(2.0),
            "ola(1)" => self.wave(1.0),
            "ola(2)" => self.wave(2.0),
            "olas(1,0)" => waves(1.0),
            "olas(1.25,0)" => waves(1.25),
            "olas(.5,0)" => waves(0.5),
            "nombre" => self.name(),
            "casa" => "body:has(#indexPage:not(.hide))".into(),
            "nitido" => SHARP.into(),
            "franjas" => STRIPES.into(),
            "G!==1?'.layout-desktop body,.layout-mobile body,.layout-tv body{font-size:112%}':''" => {
                match self.c.letters {
                    Letters::Large => {
                        ".layout-desktop body,.layout-mobile body,.layout-tv body{font-size:112%}"
                    }
                    Letters::Normal => "",
                }
                .into()
            }
            "papel?S.b:S.f==='#07080c'?'#33406f':S.b" => match !paper && s.f == "#07080c" {
                true => "#33406f".into(),
                false => s.b.into(),
            },
            "vivo||!dib&&o.movimiento!=='quieto'?'transition:left .95s cubic-bezier(.6,0,.2,1)':''" => {
                match self.lively || (!drawn && self.c.motion != Motion::Still) {
                    true => "transition:left .95s cubic-bezier(.6,0,.2,1)",
                    false => "",
                }
                .into()
            }
            "o.movimiento==='tranquilo'?12:4.83" => match self.c.motion {
                Motion::Calm => "12",
                _ => "4.83",
            }
            .into(),
            "dib?0:28" => if drawn { "0" } else { "28" }.into(),
            "dib?'152px':'40px'" => if drawn { "152px" } else { "40px" }.into(),
            "dib?'724px':'620px'" => if drawn { "724px" } else { "620px" }.into(),
            "dib?'84px':'20px'" => if drawn { "84px" } else { "20px" }.into(),
            "papel?'#b0301c':'#ff8a75'" => pick("#b0301c", "#ff8a75"),
            "papel?'#dcd3f3':'#4d2a8c'" => pick("#dcd3f3", "#4d2a8c"),
            "papel?'#f5d0c4':'#8f2a18'" => pick("#f5d0c4", "#8f2a18"),
            "papel?'#c9e6de':'#0d5a50'" => pick("#c9e6de", "#0d5a50"),
            "papel?'#c9e2ee':'#155a78'" => pick("#c9e2ee", "#155a78"),
            "papel?'#f0dfbd':'#80500f'" => pick("#f0dfbd", "#80500f"),
            "papel?'#b06a00':'#ffc94a'" => pick("#b06a00", "#ffc94a"),
            "papel?P:M[3]" => pick(self.main(), self.m[3]),
            "papel?P:S.t" => pick(self.main(), s.t),
            "papel?S.t:'#f4f4ee'" => pick(s.t, "#f4f4ee"),
            "isla(' .cardImageContainer')" => Self::island(" .cardImageContainer", ""),
            "isla('::before')" => Self::island("::before", ""),
            "isla('::after')" => Self::island("::after", ""),
            "isla('::before',':hover')" => Self::island("::before", ":hover"),
            "isla('::before',':focus')" => Self::island("::before", ":focus"),
            "reflejo('other','')" => Self::reflection(""),
            "inicio('pc','.layout-desktop ',1,70,376,.875)" => {
                self.start("pc", ".layout-desktop ", 1.0, 70.0, 376.0, 0.875)
            }
            "inicio('tele','.layout-tv ',1.5,110,470,1.125)" => {
                self.start("tele", ".layout-tv ", 1.5, 110.0, 470.0, 1.125)
            }
            "inicio('movil','.layout-mobile ',.4,-46,290,.4375)" => {
                self.start("movil", ".layout-mobile ", 0.4, -46.0, 290.0, 0.4375)
            }
            "llega('odiseus-llega')" => self.arrives("odiseus-llega"),
            "llega('odiseus-llega-m')" => self.arrives("odiseus-llega-m"),
            "clave('odiseus-llega','right 100vw top 146px,right -180px top 146px,0 0,right 100vw top -10px')" => {
                self.from(
                    "odiseus-llega",
                    "right 100vw top 146px,right -180px top 146px,0 0,right 100vw top -10px",
                )
            }
            "clave('odiseus-llega-m','right 100vw top 112px,right -176px top 112px,0 0,right 100vw top -13px')" => {
                self.from(
                    "odiseus-llega-m",
                    "right 100vw top 112px,right -176px top 112px,0 0,right 100vw top -13px",
                )
            }
            other if other.starts_with("Object.keys(BIBLIOTECAS)") && other.contains("reflejo") => {
                self.library_reflections()
            }
            other if other.starts_with("Object.keys(BIBLIOTECAS)") => self.library_islands(),
            other if other.starts_with("[['other','']") => self.lit_islands(),
            other if other.starts_with("BOTONES.map") => self.buttons(),
            other => panic!("the template asks for something unknown: {other}"),
        }
    }

    /// A condition of the template, for the ones written as `x?this:that`.
    fn condition(&self, name: &str) -> Option<bool> {
        match name {
            "dib" => Some(self.drawn),
            "papel" => Some(self.paper),
            "vivo" => Some(self.lively),
            _ => None,
        }
    }

    fn fill(&mut self, template: &str, font: &str, icons: &str, out: &mut String) {
        let mut rest = template;
        while let Some(at) = rest.find("${") {
            out.push_str(&rest[..at]);
            let code = &rest[at + 2..];
            let end = closing(code);
            let expr = &code[..end];
            match self.ternary(expr) {
                Some(chosen) => self.fill(chosen, font, icons, out),
                None => out.push_str(&self.value(expr, font, icons)),
            }
            rest = &code[end + 1..];
        }
        out.push_str(rest);
    }

    /// `dib?`…`:''` and the like: the branch that is taken, to be filled in turn.
    fn ternary<'t>(&self, expr: &'t str) -> Option<&'t str> {
        let (name, branches) = expr.split_once('?')?;
        let yes = self.condition(name)?;
        let (first, rest) = quoted(branches)?;
        let (second, after) = quoted(rest.strip_prefix(':')?)?;
        after.is_empty().then_some(if yes { first } else { second })
    }
}

const SHARP: &str = "image-rendering:-webkit-optimize-contrast;image-rendering:crisp-edges;image-rendering:pixelated";
const STRIPES: &str = "linear-gradient(90deg,transparent 6%,#000 26%,#000 74%,transparent 94%),linear-gradient(transparent 5%,#000 60%),repeating-linear-gradient(#000 0 16%,transparent 16% 24%)";

fn waves(k: f64) -> String {
    format!(
        "background-repeat:repeat-x;background-size:{}px {}px;background-position:0px 0",
        1536.0 * k,
        232.0 * k
    )
}

/// A string literal at the start of `code`, in `'` or backticks, and what follows it.
fn quoted(code: &str) -> Option<(&str, &str)> {
    let q = code.chars().next().filter(|c| matches!(c, '\'' | '`'))?;
    let body = &code[1..];
    let end = match q {
        '`' => template_end(body),
        _ => body.find('\'')?,
    };
    Some((&body[..end], &body[end + 1..]))
}

/// Where the `}` that closes a `${` is, in the code after it.
fn closing(code: &str) -> usize {
    let mut depth = 0usize;
    let mut chars = code.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return i,
            '}' => depth -= 1,
            '\'' | '"' => {
                for (_, d) in chars.by_ref() {
                    if d == c {
                        break;
                    }
                }
            }
            '`' => {
                let skip = i + 1 + template_end(&code[i + 1..]);
                for (j, _) in chars.by_ref() {
                    if j >= skip {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    panic!("a hole of the template is not closed")
}

/// Where the backtick that ends a template literal is.
fn template_end(body: &str) -> usize {
    let mut i = 0;
    loop {
        let rest = &body[i..];
        let tick = rest
            .find('`')
            .expect("a literal of the template is not closed");
        match rest.find("${").filter(|h| *h < tick) {
            Some(hole) => i += hole + 2 + closing(&rest[hole + 2..]) + 1,
            None => return i + tick,
        }
    }
}

/// The theme with the drawings `load` gives for each file, as they go after `base64,`.
fn build(c: &Choices, words: Language, load: &dyn Fn(&str) -> String) -> Result<String, String> {
    c.check()?;
    let pieces = pieces(c);
    let kind = |file: &str| match file.rsplit_once('.') {
        Some((_, "svg")) => "svg+xml",
        Some((_, "webp")) => "webp",
        Some((_, "woff2")) => "woff2",
        _ => "png",
    };
    let uri = |k: &str| {
        let file = &pieces.iter().find(|(n, _)| n == k).expect("a drawing").1;
        format!("data:image/{};base64,{}", kind(file), load(file))
    };
    let font = load("letra.woff2");
    let icons = uri("iconos").replace("data:image/", "data:font/");
    let mut theme = Theme::new(c, words);
    let mut body = String::new();
    theme.fill(TEMPLATE, &font, &icons, &mut body);
    let mut css = String::new();
    for line in body.split('\n').filter(|l| !l.is_empty()) {
        css.push_str(line);
        css.push('\n');
    }
    if c.motion == Motion::Device && theme.drawn {
        for k in ["marq", "espumaq", "cascoq", "surcoq"] {
            theme.drawing(k);
        }
    }
    let vars: Vec<String> = theme
        .used
        .iter()
        .map(|k| format!("--o-{k}:url({})", uri(k)))
        .collect();
    let options: Vec<String> = c
        .options()
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let still = match c.motion == Motion::Device && theme.drawn {
        true => {
            "@media (prefers-reduced-motion:reduce){*,::before,::after{-webkit-animation:none!important;animation:none!important;transition:none!important}:root{--o-mar:var(--o-marq);--o-espuma:var(--o-espumaq);--o-casco:var(--o-cascoq);--o-surco:var(--o-surcoq)}}\n"
        }
        false => "",
    };
    Ok(format!(
        "/* {MARK}. {} */\n{css}:root{{{}}}\n{still}",
        options.join(", "),
        vars.join(";\n")
    ))
}

/// Every theme of Odiseus starts with it.
pub const MARK: &str = "Odiseus theme for Jellyfin";

/// The CSS for Jellyfin's "Custom CSS code".
pub fn css(c: &Choices, words: Language) -> Result<String, String> {
    build(c, words, &|file| {
        let all = drawings::get(file).unwrap_or_else(|| panic!("no drawing {file}"));
        base64::engine::general_purpose::STANDARD.encode(all)
    })
}

/// One drawing of the theme, for the page that shows it.
pub fn drawing(file: &str) -> Option<&'static [u8]> {
    drawings::get(file)
}

mod drawings {
    include!(concat!(env!("OUT_DIR"), "/drawings.rs"));
}

#[cfg(test)]
mod tests;
