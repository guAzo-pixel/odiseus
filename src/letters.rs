//! Screens in letters, for the stick and for the screen of the server (docs/specs/usb-install.md, R20b).
//!
//! 80 by 25 and 16 colours, the ones a console always has. The design is the accepted sketch: one line of
//! water, words above it, and whatever Odiseus talks about floating on it. `scripts/stick/font.py` makes
//! the font with the signs used here.

use std::io::Write;
use std::os::fd::AsFd;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::{self, OptionalActions, QueueSelector, Termios};
use serde::Serialize;

const WIDE: usize = 80;
const HIGH: usize = 25;
/// Where the water starts when nothing else is said.
pub const WATER: usize = 17;
/// Words end here, because the drawing starts.
const WORDS: usize = 39;

const BLACK: u8 = 0;
const RED: u8 = 4;
const GREY: u8 = 7;
const DIM: u8 = 8;
const LIGHT_RED: u8 = 12;
const YELLOW: u8 = 14;
const WHITE: u8 = 15;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Page {
    pub title: String,
    /// Of something that cannot be undone.
    pub serious: bool,
    /// Each one is wrapped. What is between `**` stands out.
    pub words: Vec<String>,
    pub percent: Option<u8>,
    /// What has been written, and the word that is asked for.
    pub write: Option<(String, &'static str)>,
    /// What is written with the keyboard, and the one that is being written.
    pub fields: Vec<(String, String)>,
    pub field: usize,
    pub options: Vec<String>,
    /// The one Enter takes.
    pub chosen: Option<usize>,
    pub hint: String,
    pub drawing: Drawing,
}

/// What is talked about, when it is not the boat nor a disk. `src/drawn/things.js` has each one by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Thing {
    Computer,
    Memory,
    /// Broken: the internet does not arrive.
    Cable,
    Stick,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Drawing {
    /// How much of the boat is out of the water, from 0 to 1.
    Boat(f32),
    Thing(Thing),
    /// The name of each disk, and whether it stands out from the others.
    Disks(Vec<(String, bool)>),
    /// The one that is going to be erased, sinking.
    Sinking(String),
    /// A QR code: its rows, and `true` where it is dark.
    Code(Vec<Vec<bool>>),
}

impl Default for Drawing {
    fn default() -> Self {
        Self::Boat(1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Enter,
    Esc,
    Back,
    /// Letters come in capitals.
    Sign(char),
    Other,
}

/// The screen went away.
#[derive(Debug, PartialEq, Eq)]
pub struct Gone;

pub trait Screen {
    /// The language of what comes now, for who needs to know it.
    fn speak(&mut self, _lang: &'static str) {}
    fn show(&mut self, page: &Page) -> Result<(), Gone>;
    /// Shows it and waits for a key. The ones pressed before a new page is seen do not count.
    fn ask(&mut self, page: &Page) -> Result<Key, Gone>;
    /// The same, but only for some time.
    fn rest(&mut self, page: &Page, time: Duration) -> Result<Option<Key>, Gone>;
}

type Cell = (char, u8, u8);

struct Sheet {
    cells: Vec<Vec<Cell>>,
    /// Where the 80 by 25 are, in the middle of a bigger screen.
    left: usize,
    top: usize,
}

impl Sheet {
    fn put(&mut self, x: usize, y: usize, cell: Cell) {
        let (x, y) = (x + self.left, y + self.top);
        if let Some(c) = self.cells.get_mut(y).and_then(|r| r.get_mut(x)) {
            *c = cell;
        }
    }

    /// `**` turns the bright white on and off.
    fn write(&mut self, x: usize, y: usize, text: &str, ink: u8, back: u8) {
        let mut at = x;
        for (i, piece) in text.split("**").enumerate() {
            for c in piece.chars() {
                self.put(at, y, (c, if i % 2 == 1 { WHITE } else { ink }, back));
                at += 1;
            }
        }
    }

    /// It goes from side to side and down to the end, also out of the 80 by 25.
    fn water(&mut self) {
        let line = self.top + WATER;
        for (y, row) in self.cells.iter_mut().enumerate().skip(line) {
            for (x, cell) in row.iter_mut().enumerate() {
                let (a, b) = (x as f32, (y - self.top) as f32);
                let w = (a * 0.21 + b * 1.3).sin() + (a * 0.09 - b * 0.8).sin();
                *cell = if y == line {
                    ('▀', if w > 0.3 { WHITE } else { 11 }, BLACK)
                } else {
                    let sign = if w > 0.95 {
                        '■'
                    } else if w > -0.3 {
                        '▪'
                    } else {
                        '·'
                    };
                    let ink = if w > 1.35 {
                        11
                    } else if w > 0.2 {
                        9
                    } else {
                        1
                    };
                    (sign, ink, BLACK)
                };
            }
        }
    }

    fn boat(&mut self, x: usize, out: f32) {
        const INK: [u8; 5] = [GREY, YELLOW, WHITE, 9, LIGHT_RED];
        let first = WATER as i32 - (BOAT.len() as f32 * out).round() as i32;
        for (j, row) in BOAT.iter().enumerate() {
            let y = first + j as i32;
            if !(0..HIGH as i32).contains(&y) {
                continue;
            }
            for (i, c) in row.chars().enumerate() {
                let Some(ink) = c.to_digit(10).map(|n| INK[n as usize]) else {
                    continue;
                };
                for half in 0..2 {
                    let cell = if (y as usize) < WATER {
                        let signs = ['#', '%', '8', '&'];
                        (signs[(i * 3 + j + half) % 4], ink, BLACK)
                    } else {
                        ('▪', if ink > 8 { ink - 8 } else { ink }, BLACK)
                    };
                    self.put(x + i * 2 + half, y as usize, cell);
                }
            }
        }
    }

    /// Two rows in each line, with its white edge, at the right and over the water.
    fn code(&mut self, rows: &[Vec<bool>]) {
        const EDGE: usize = 2;
        let wide = rows.len() + 2 * EDGE;
        let dark = |x: usize, y: usize| {
            let at = |n: usize| n.checked_sub(EDGE);
            let row = at(y).and_then(|y| rows.get(y));
            row.and_then(|r| r.get(at(x)?)).is_some_and(|d| *d)
        };
        let high = wide.div_ceil(2);
        for j in 0..high {
            for i in 0..wide {
                let sign = match (dark(i, j * 2), dark(i, j * 2 + 1)) {
                    (true, true) => ' ',
                    (true, false) => '▄',
                    (false, true) => '▀',
                    (false, false) => '█',
                };
                let (x, y) = (
                    WIDE.saturating_sub(wide + 1),
                    (HIGH - 1).saturating_sub(high),
                );
                self.put(x + i, y + j, (sign, WHITE, BLACK));
            }
        }
    }

    fn disk(&mut self, x: usize, (wide, high): (usize, usize), out: f32, name: &str, bright: bool) {
        let top = WATER - (high as f32 * out).round() as usize;
        for j in 0..high {
            for i in 0..wide {
                let edge = i == 0 || i == wide - 1 || j == 0 || j == high - 1;
                let cell = match (top + j < WATER, edge) {
                    (true, true) => ('#', GREY, BLACK),
                    (true, false) => ('%', 9, BLACK),
                    (false, true) => ('▪', DIM, BLACK),
                    (false, false) => ('▪', 1, BLACK),
                };
                self.put(x + i, top + j, cell);
            }
        }
        let at = (x + wide / 2).saturating_sub(name.chars().count() / 2);
        self.write(at, top - 1, name, if bright { WHITE } else { GREY }, BLACK);
    }
}

const BOAT: [&str; 14] = [
    ".......0........",
    "...111111111....",
    "...222222222....",
    "...222333222....",
    "44.223222322....",
    "4..223232322....",
    "4..223222322..44",
    "4..222333222...4",
    "44.222222222..44",
    ".4.333333333.44.",
    ".44....0....442.",
    ".44444444444422.",
    "..2222222222222.",
    "...1111111111111",
];

/// How wide the words are: a QR code needs more room than a boat.
fn room(page: &Page) -> usize {
    match &page.drawing {
        Drawing::Code(rows) => WIDE.saturating_sub(rows.len() + 4 + 1 + 3 + 1).min(WORDS),
        _ => WORDS,
    }
}

/// Cuts at the spaces. The marks of `**` take no room, and are closed and opened again at each line.
fn wrap(text: &str, wide: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let (mut used, mut bright) = (0, false);
    for word in text.split(' ') {
        let long = word.replace("**", "").chars().count();
        let line = lines.last_mut().expect("there is one");
        if used > 0 && used + 1 + long > wide {
            let next = if bright { "**" } else { "" };
            line.push_str(next);
            lines.push(format!("{next}{word}"));
            used = long;
        } else {
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            line.push_str(word);
            used += long;
        }
        if word.matches("**").count() % 2 == 1 {
            bright = !bright;
        }
    }
    lines
}

impl Page {
    /// The first row that is free under everything it has, to know that it fits.
    #[cfg(test)]
    pub fn rows(&self) -> usize {
        let words: usize = self.words.iter().map(|w| wrap(w, room(self)).len()).sum();
        5 + words
            + 1
            + 2 * self.fields.len()
            + self.options.len().max(usize::from(self.write.is_some()))
    }
}

fn draw(page: &Page, wide: usize, high: usize) -> Sheet {
    let mut s = Sheet {
        cells: vec![vec![(' ', GREY, BLACK); wide]; high],
        left: wide.saturating_sub(WIDE) / 2,
        top: high.saturating_sub(HIGH) / 2,
    };
    s.water();
    match &page.drawing {
        Drawing::Boat(out) => s.boat(44, *out),
        // In letters it is always the boat.
        Drawing::Thing(Thing::Memory | Thing::Cable) => s.boat(44, 0.31),
        Drawing::Thing(_) => s.boat(44, 1.0),
        Drawing::Code(rows) => s.code(rows),
        Drawing::Sinking(name) => s.disk(56, (12, 9), 0.5, name, true),
        Drawing::Disks(all) => {
            let places = [(45, (8, 6)), (55, (10, 7)), (67, (12, 8))];
            for ((name, bright), (x, size)) in all.iter().zip(places) {
                let out = if *bright { 1.0 } else { 0.45 };
                s.disk(x, size, out, name, *bright);
            }
        }
    }
    s.write(3, 1, "ODISEUS", YELLOW, BLACK);
    let ink = if page.serious { LIGHT_RED } else { WHITE };
    s.write(3, 3, &page.title, ink, BLACK);
    let mut y = 5;
    for line in page.words.iter().flat_map(|w| wrap(w, room(page))) {
        s.write(3, y, &line, GREY, BLACK);
        y += 1;
    }
    if let Some(n) = page.percent {
        s.write(3, y + 1, &format!("{n} %"), YELLOW, BLACK);
    }
    if let Some((typed, word)) = &page.write {
        let mut typed = typed.chars();
        for (i, wanted) in word.chars().enumerate() {
            let (sign, ink, back) = match typed.next() {
                Some(c) => (c, WHITE, RED),
                None => (wanted, DIM, BLACK),
            };
            s.write(3 + i * 4, y + 1, &format!(" {sign} "), ink, back);
        }
    }
    for (i, (name, text)) in page.fields.iter().enumerate() {
        s.write(3, y + 1, name, GREY, BLACK);
        let mark = if i == page.field { "_" } else { "" };
        s.write(3, y + 2, &format!("{text}{mark}"), WHITE, BLACK);
        y += 2;
    }
    for (i, option) in page.options.iter().enumerate() {
        let (ink, back) = if page.chosen == Some(i) {
            (BLACK, YELLOW)
        } else {
            (WHITE, BLACK)
        };
        s.write(3, y + 1 + i, &format!(" {}  {option} ", i + 1), ink, back);
    }
    s.write(3, HIGH - 1, &format!(" {} ", page.hint), WHITE, BLACK);
    s
}

/// The signs of a page without its colours: 25 lines of 80, one after another.
pub fn plain(page: &Page) -> String {
    let sheet = draw(page, WIDE, HIGH);
    sheet.cells.iter().flatten().map(|c| c.0).collect()
}

/// The orders for the console.
fn orders(s: &Sheet) -> String {
    // The console counts the colours in another order.
    let ansi = |c: u8| [0, 4, 2, 6, 1, 5, 3, 7][(c & 7) as usize];
    let mut out = String::new();
    for (y, row) in s.cells.iter().enumerate() {
        out += &format!("\x1b[{};1H", y + 1);
        let mut last = None;
        for &(sign, ink, back) in row {
            if last != Some((ink, back)) {
                let first = if ink > 7 { 90 } else { 30 };
                out += &format!("\x1b[0;{};{}m", first + ansi(ink), 40 + ansi(back));
                last = Some((ink, back));
            }
            out.push(sign);
        }
    }
    out
}

/// In the order of the console. The ones of always, but with our yellow.
const PALETTE: [&str; 16] = [
    "000000", "aa0000", "00aa00", "ffd83d", "0000aa", "aa00aa", "00aaaa", "aaaaaa", "555555",
    "ff5555", "55ff55", "ffd83d", "5555ff", "ff55ff", "55ffff", "ffffff",
];

/// The console this program was started in.
pub struct Console {
    before: Termios,
    last: Option<Page>,
}

impl Console {
    pub fn open() -> Result<Self, String> {
        let input = std::io::stdin();
        let before =
            termios::tcgetattr(&input).map_err(|e| format!("this is not a screen: {e}"))?;
        let mut raw = before.clone();
        raw.make_raw();
        termios::tcsetattr(&input, OptionalActions::Flush, &raw).map_err(|e| e.to_string())?;
        // Every colour, because Ubuntu has its own.
        for (n, colour) in PALETTE.iter().enumerate() {
            print!("\x1b]P{n:X}{colour}");
        }
        // UTF-8, no cursor, no jump at the end of a line, and never go dark.
        print!("\x1b%G\x1b[?25l\x1b[?7l\x1b[9;0]\x1b[14;0]\x1b[40m\x1b[2J");
        Ok(Self { before, last: None })
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(std::io::stdin(), OptionalActions::Now, &self.before);
        print!("\x1b[0m\x1b[?25h\x1b[?7h\x1b[2J\x1b[H");
        let _ = std::io::stdout().flush();
    }
}

impl Screen for Console {
    fn show(&mut self, page: &Page) -> Result<(), Gone> {
        let (wide, high) = match termios::tcgetwinsize(std::io::stdout()) {
            Ok(w) if w.ws_col > 0 && w.ws_row > 0 => (w.ws_col.into(), w.ws_row.into()),
            _ => (WIDE, HIGH),
        };
        let mut out = std::io::stdout().lock();
        out.write_all(orders(&draw(page, wide, high)).as_bytes())
            .and_then(|()| out.flush())
            .map_err(|_| Gone)?;
        self.last = Some(page.clone());
        Ok(())
    }

    fn rest(&mut self, page: &Page, time: Duration) -> Result<Option<Key>, Gone> {
        self.new_page(page)?;
        if waiting(&std::io::stdin(), time) {
            return read_key(std::io::stdin()).map(Some);
        }
        Ok(None)
    }

    fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
        self.new_page(page)?;
        read_key(std::io::stdin())
    }
}

impl Console {
    /// What was pressed until now does not count.
    pub fn forget_typed(&self) {
        let _ = termios::tcflush(std::io::stdin(), QueueSelector::IFlush);
    }

    fn new_page(&mut self, page: &Page) -> Result<(), Gone> {
        // Writing a letter changes the page, but it is still the same question.
        let same = self
            .last
            .as_ref()
            .is_some_and(|l| l.title == page.title && l.words == page.words);
        self.show(page)?;
        if !same {
            // Also a key that was pressed twice.
            std::thread::sleep(READ);
            termios::tcflush(std::io::stdin(), QueueSelector::IFlush).map_err(|_| Gone)?;
        }
        Ok(())
    }
}

/// What is pressed before a new question can be read does not answer it.
const READ: Duration = Duration::from_millis(500);
/// The signs of one key come together.
const SOON: Duration = Duration::from_millis(30);

/// One key, and nothing of the next one. Never through `std::io::stdin()`, which keeps for later all that was
/// pressed, where it cannot be dropped.
fn read_key(input: impl AsFd) -> Result<Key, Gone> {
    let byte = || {
        let mut b = [0];
        match rustix::io::read(&input, &mut b) {
            Ok(1) => Ok(b[0]),
            Err(rustix::io::Errno::INTR) => Ok(0),
            _ => Err(Gone),
        }
    };
    let first = byte()?;
    if first != 0x1b || !waiting(&input, SOON) {
        return Ok(key(first));
    }
    // An arrow, `Del` or `F1` are several signs that come at once: `ESC [ A`, `ESC [ 3 ~`, `ESC [ [ A`.
    if matches!(byte()?, b'[' | b'O') {
        let mut start = true;
        while waiting(&input, SOON) {
            let b = byte()?;
            if (0x40..0x7f).contains(&b) && !(start && b == b'[') {
                break;
            }
            start = false;
        }
    }
    Ok(Key::Other)
}

fn waiting(input: &impl AsFd, time: Duration) -> bool {
    let mut fds = [PollFd::new(input, PollFlags::IN)];
    let time = Timespec::try_from(time).ok();
    poll(&mut fds, time.as_ref()).is_ok_and(|n| n > 0)
}

fn key(first: u8) -> Key {
    match first {
        b'\r' | b'\n' => Key::Enter,
        0x1b => Key::Esc,
        0x08 | 0x7f => Key::Back,
        b'!'..=b'~' => Key::Sign(first.to_ascii_uppercase() as char),
        _ => Key::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &Sheet) -> Vec<String> {
        let line = |r: &Vec<Cell>| r.iter().map(|c| c.0).collect::<String>();
        s.cells.iter().map(line).collect()
    }

    #[test]
    fn long_words_go_to_the_next_line_and_keep_what_stands_out() {
        assert_eq!(
            wrap("one **two three** four", 10),
            ["one **two**", "**three** four"].map(String::from).to_vec()
        );
        assert_eq!(wrap("", 9), [""]);
    }

    #[test]
    fn it_draws_in_any_screen() {
        let page = Page {
            title: "Hello".into(),
            words: vec!["Some words".into()],
            options: vec!["Go on".into(), "Go back".into()],
            chosen: Some(0),
            hint: "Press".into(),
            ..Page::default()
        };
        let small = draw(&page, 80, 25);
        assert!(text(&small)[3].starts_with("   Hello "));
        assert!(text(&small)[7].starts_with("    1  Go on "));
        assert_eq!(small.cells[7][4], ('1', BLACK, YELLOW));
        assert_eq!(small.cells[8][4].2, BLACK);
        assert!(text(&small)[WATER].starts_with("▀▀▀"));
        // In a big one it is in the middle, and the water reaches the sides.
        let big = draw(&page, 160, 50);
        assert!(text(&big)[15][40..].starts_with("   Hello "));
        assert_eq!(big.cells[12 + WATER][0].0, '▀');
        assert_ne!(big.cells[49][159].0, ' ');
        // One that is too small does not break it.
        draw(&page, 40, 10);
        for drawing in [
            Drawing::Boat(0.0),
            Drawing::Sinking("240 GB".into()),
            Drawing::Disks(vec![("1 TB".into(), true); 9]),
        ] {
            draw(
                &Page {
                    drawing,
                    ..page.clone()
                },
                80,
                25,
            );
        }
    }

    #[test]
    fn the_drawn_page_knows_the_same_drawings() {
        let page = serde_json::to_value(Page {
            write: Some(("ER".into(), "ERASE")),
            ..Page::default()
        });
        let page = page.unwrap();
        assert_eq!(page["write"], serde_json::json!(["ER", "ERASE"]));
        assert_eq!(page["drawing"], serde_json::json!({ "Boat": 1.0 }));
        let things = include_str!("drawn/things.js");
        for one in [Thing::Computer, Thing::Memory, Thing::Cable, Thing::Stick] {
            let name = serde_json::to_value(one).unwrap();
            assert!(things.contains(&format!("\n  {}: {{", name.as_str().unwrap())));
        }
    }

    #[test]
    fn what_is_written_is_seen_letter_by_letter() {
        let page = Page {
            write: Some(("ER".into(), "ERASE")),
            ..Page::default()
        };
        let s = draw(&page, 80, 25);
        assert_eq!(s.cells[6][4], ('E', WHITE, RED));
        assert_eq!(s.cells[6][12], ('A', DIM, BLACK));
    }

    #[test]
    fn keys() {
        use std::os::unix::net::UnixStream;
        let (mut hands, console) = UnixStream::pair().unwrap();
        let mut press = |signs: &str| {
            hands.write_all(signs.as_bytes()).unwrap();
            let mut keys = Vec::new();
            while waiting(&console, SOON) {
                keys.push(read_key(&console).unwrap());
            }
            keys
        };
        assert_eq!(
            press("e1\r\x7f"),
            [Key::Sign('E'), Key::Sign('1'), Key::Enter, Key::Back]
        );
        assert_eq!(press("\x1b"), [Key::Esc]);
        // `Del`, `Home`, an arrow, `F1`, and `Alt` with a letter are one key each, and none of them is a number.
        for one in ["\x1b[3~", "\x1b[1~", "\x1b[A", "\x1b[[A", "\x1bOP", "\x1b1"] {
            assert_eq!(press(one), [Key::Other], "{one:?}");
            assert_eq!(
                press(&format!("{one}2")),
                [Key::Other, Key::Sign('2')],
                "{one:?}"
            );
        }
        assert_eq!(press("ñ"), [Key::Other, Key::Other]);
        drop(hands);
        assert_eq!(read_key(&console), Err(Gone));
    }
}
