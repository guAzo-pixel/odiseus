//! What a page says and asks, and who shows it (docs/specs/usb-install.md). The stick, the installed server and the
//! program for Windows (`usb/`) have the same pages: this file is compiled in both programs.

use std::time::Duration;

use serde::Serialize;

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
    /// It is asked for, and is not here yet: it stays under the water.
    Awaited(Thing),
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
