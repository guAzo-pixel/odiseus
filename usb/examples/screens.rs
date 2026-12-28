//! The pages of the program without touching any disk, to look at them from any computer:
//! `cargo run -p odiseus-usb --example screens`, and open the address it says.

use std::time::Duration;

use odiseus_usb::disks::{Disk, No};
use odiseus_usb::drawn::Drawn;
use odiseus_usb::talk::{self, Lang, Stage, Trouble, Work};

#[derive(Default)]
struct Pretend {
    looks: usize,
    tries: usize,
}

impl Work for Pretend {
    fn look(&mut self) -> Vec<(Disk, Result<(), No>)> {
        self.looks += 1;
        let stick = Disk {
            number: 2,
            usb: true,
            removable: true,
            name: "Kingston DataTraveler 3.0".into(),
            serial: "1".into(),
            size: 15_500_000_000,
            sector: 512,
            media: 0,
        };
        let external = Disk {
            number: 3,
            name: "WD My Passport".into(),
            ..stick.clone()
        };
        match self.looks {
            0..=5 => vec![],
            6..=10 => vec![(external, Err(No::NotRemovable))],
            _ => vec![(stick, Ok(()))],
        }
    }
    fn files(&mut self, _: &Disk) -> Option<(u64, bool)> {
        std::thread::sleep(Duration::from_secs(1));
        Some((24, true))
    }
    fn prepare(
        &mut self,
        _: &Disk,
        _: Lang,
        tick: &mut dyn FnMut(Stage, u8) -> bool,
    ) -> Result<(), Trouble> {
        self.tries += 1;
        for stage in [Stage::Fetch, Stage::Check, Stage::Write, Stage::Read] {
            for n in (0..=100).step_by(5) {
                if !tick(stage, n) {
                    return Err(Trouble::Stopped);
                }
                std::thread::sleep(Duration::from_millis(150));
                if self.tries == 1 && n == 50 {
                    return Err(Trouble::Cut);
                }
            }
        }
        Ok(())
    }
    fn has_menu(&mut self) -> bool {
        true
    }
    fn is_encrypted(&mut self) -> Option<bool> {
        None
    }
    fn restart(&mut self) -> Result<(), String> {
        Err("it is only pretending".into())
    }
}

fn main() -> Result<(), String> {
    let (mut drawn, address) = Drawn::listen(&talk::hello())?;
    println!("{address}");
    if drawn.wait(Duration::from_secs(120)) {
        let _ = talk::talk(&mut drawn, &mut Pretend::default());
        drawn.stay();
    }
    Ok(())
}
