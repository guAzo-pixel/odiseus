//! The pages in a window. When it is closed, everything stops.

use std::time::{Duration, Instant};

use crate::page::{Gone, Key, Page, Screen};
use crate::served::{LOOK, Window};

pub struct Drawn(Window);

impl Drawn {
    /// Without anybody looking yet, and the address of its pages. `first` is what is seen first.
    pub fn listen(first: &Page) -> Result<(Self, String), String> {
        let (mut window, address) = Window::listen()?;
        window.show(first);
        Ok((Self(window), address))
    }

    /// `false` when nobody comes in that time.
    pub fn wait(&mut self, time: Duration) -> bool {
        let start = Instant::now();
        while !self.0.came() {
            if start.elapsed() > time {
                return false;
            }
            std::thread::sleep(LOOK);
        }
        true
    }

    /// Until the window is closed.
    pub fn stay(&mut self) {
        while self.0.is_here() {
            std::thread::sleep(LOOK);
        }
    }
}

impl Screen for Drawn {
    fn speak(&mut self, lang: &'static str) {
        self.0.lang = lang;
    }
    fn show(&mut self, page: &Page) -> Result<(), Gone> {
        if !self.0.is_here() {
            return Err(Gone);
        }
        self.0.show(page);
        Ok(())
    }
    fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
        self.0.ask(page, None).ok().flatten().ok_or(Gone)
    }
    fn rest(&mut self, page: &Page, time: Duration) -> Result<Option<Key>, Gone> {
        self.0
            .ask(page, Some(Instant::now() + time))
            .map_err(|_| Gone)
    }
}
