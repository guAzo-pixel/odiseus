//! Checks the image and writes it on the stick (P4 to P6). The beginning, without which nothing starts, is written
//! the last: a stick that is not finished, or that has something else, does not start.

use std::io::{self, Read, Seek, SeekFrom};

use sha2::{Digest, Sha256};

/// How much goes each time. It is also the beginning that is written the last, with the table and the first program.
const PIECE: usize = 1 << 20;
const SECTOR: usize = 512;
/// The sector of the image that says the language. `scripts/stick/build.sh` writes it, after the code.
const MARK: &[u8] = b" odiseus-language-sector-9c1f7e52";

/// The image that this version of the program knows.
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    pub size: u64,
    /// In lower case.
    pub sha256: &'a str,
}

#[derive(Debug)]
pub enum Trouble {
    /// It is not the image of this version.
    Other,
    /// This computer does not read what it downloaded.
    Reading(io::Error),
    Stick(io::Error),
    /// The stick does not give back what was written.
    Bad,
    /// `tick` said so.
    Stopped,
}

/// The whole stick. Each piece is of whole sectors, and its memory is aligned.
pub trait Stick {
    fn size(&self) -> u64;
    fn write(&mut self, at: u64, bytes: &[u8]) -> io::Result<()>;
    fn read(&mut self, at: u64, bytes: &mut [u8]) -> io::Result<()>;
    /// Everything is on the stick, and not on the way.
    fn settle(&mut self) -> io::Result<()>;
}

/// Memory where a disk can write without anything in between, that wants it aligned.
struct Piece {
    all: Vec<u8>,
    from: usize,
}

impl Piece {
    const ALIGN: usize = 4096;
    fn new() -> Self {
        let all = vec![0; PIECE + Self::ALIGN];
        let from = all.as_ptr().align_offset(Self::ALIGN);
        Self { all, from }
    }
    fn bytes(&mut self, many: usize) -> &mut [u8] {
        &mut self.all[self.from..self.from + many]
    }
}

fn hex(sum: Sha256) -> String {
    sum.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Each piece of the image: where it starts and how much it has.
fn pieces(size: u64) -> impl Iterator<Item = (u64, usize)> {
    (0..size)
        .step_by(PIECE)
        .map(move |at| (at, (size - at).min(PIECE as u64) as usize))
}

fn percent(done: u64, all: u64) -> u8 {
    (done * 100 / all.max(1)).min(100) as u8
}

fn go_on(yes: bool) -> Result<(), Trouble> {
    if yes { Ok(()) } else { Err(Trouble::Stopped) }
}

/// Reads the whole image and says where its language is. Only then is the stick touched (P4).
pub fn check(
    image: &mut (impl Read + Seek),
    known: Image,
    mut tick: impl FnMut(u8) -> bool,
) -> Result<u64, Trouble> {
    let length = image.seek(SeekFrom::End(0)).map_err(Trouble::Reading)?;
    if length != known.size || length % SECTOR as u64 != 0 || length <= PIECE as u64 {
        return Err(Trouble::Other);
    }
    image.rewind().map_err(Trouble::Reading)?;
    let (mut sum, mut piece, mut found) = (Sha256::new(), Piece::new(), Vec::new());
    for (at, many) in pieces(length) {
        let bytes = piece.bytes(many);
        image.read_exact(bytes).map_err(Trouble::Reading)?;
        sum.update(&*bytes);
        for (i, sector) in bytes.chunks(SECTOR).enumerate() {
            if sector[2..].starts_with(MARK) {
                found.push(at + (i * SECTOR) as u64);
            }
        }
        go_on(tick(percent(at + many as u64, length)))?;
    }
    match found[..] {
        [one] if hex(sum) == known.sha256 && one >= PIECE as u64 => Ok(one),
        _ => Err(Trouble::Other),
    }
}

/// Writes the image that was checked, with its language in `place`, and reads it back.
/// `tick` gets how much is written, and then how much is read, and says if it goes on.
pub fn write(
    image: &mut (impl Read + Seek),
    known: Image,
    (place, code): (u64, [u8; 2]),
    stick: &mut impl Stick,
    mut tick: impl FnMut(u8, u8) -> bool,
) -> Result<(), Trouble> {
    if stick.size() < known.size {
        return Err(Trouble::Stick(io::ErrorKind::StorageFull.into()));
    }
    let mut piece = Piece::new();
    // What the stick had does not start any more, neither from its table nor from the copy that is at the end.
    let blank = piece.bytes(PIECE);
    let end = (stick.size() / SECTOR as u64 * SECTOR as u64) - PIECE as u64;
    for at in [0, end] {
        stick.write(at, blank).map_err(Trouble::Stick)?;
    }

    image.rewind().map_err(Trouble::Reading)?;
    let mut beginning = Piece::new();
    let (mut read, mut written) = (Sha256::new(), Sha256::new());
    for (at, many) in pieces(known.size) {
        let bytes = if at == 0 {
            beginning.bytes(many)
        } else {
            piece.bytes(many)
        };
        image.read_exact(bytes).map_err(Trouble::Reading)?;
        read.update(&*bytes);
        if let Some(i) = place.checked_sub(at).map(|i| i as usize)
            && i + 2 <= many
        {
            bytes[i..i + 2].copy_from_slice(&code);
        }
        if at != 0 {
            written.update(&*bytes);
            stick.write(at, bytes).map_err(Trouble::Stick)?;
        }
        go_on(tick(percent(at + many as u64, known.size), 0))?;
    }
    // Somebody could have changed it after it was checked.
    if hex(read) != known.sha256 {
        return Err(Trouble::Other);
    }
    stick.settle().map_err(Trouble::Stick)?;

    // All the rest is right before it has its beginning.
    let mut back = Sha256::new();
    for (at, many) in pieces(known.size).skip(1) {
        let bytes = piece.bytes(many);
        stick.read(at, bytes).map_err(Trouble::Stick)?;
        back.update(&*bytes);
        go_on(tick(100, percent(at + many as u64, known.size)))?;
    }
    if back.finalize() != written.finalize() {
        return Err(Trouble::Bad);
    }
    let last = begin(stick, beginning.bytes(PIECE), piece.bytes(PIECE));
    if last.is_err() {
        // Nobody should start with it.
        let blank = piece.bytes(PIECE);
        blank.fill(0);
        let _ = stick.write(0, blank).and_then(|()| stick.settle());
    }
    last
}

fn begin(stick: &mut impl Stick, beginning: &[u8], back: &mut [u8]) -> Result<(), Trouble> {
    let mut all = || {
        stick.write(0, beginning)?;
        stick.settle()?;
        stick.read(0, back)
    };
    all().map_err(Trouble::Stick)?;
    if back == beginning {
        Ok(())
    } else {
        Err(Trouble::Bad)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;

    /// A small image with something different in each sector, its language in `place`, and its sum.
    pub fn an_image(place: usize) -> (Vec<u8>, String) {
        let mut all: Vec<u8> = (0..PIECE * 3 + SECTOR * 5)
            .map(|i| (i / SECTOR * 7 + i % 251) as u8)
            .collect();
        all[place..place + 2].copy_from_slice(b"es");
        all[place + 2..place + 2 + MARK.len()].copy_from_slice(MARK);
        let sum = hex(Sha256::new_with_prefix(&all));
        (all, sum)
    }

    #[derive(Default)]
    struct Fake {
        bytes: Vec<u8>,
        order: Vec<u64>,
        /// The write that fails, counting from one.
        fails: usize,
        /// The piece that cannot be read.
        blind: Option<u64>,
        /// It keeps this byte as it was.
        dead: Option<usize>,
    }

    impl Stick for Fake {
        fn size(&self) -> u64 {
            self.bytes.len() as u64
        }
        fn write(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
            assert_eq!((at as usize % SECTOR, bytes.len() % SECTOR), (0, 0));
            assert_eq!(bytes.as_ptr().align_offset(Piece::ALIGN), 0);
            self.order.push(at);
            if self.order.len() == self.fails {
                return Err(io::ErrorKind::Other.into());
            }
            let dead = self.dead.map(|d| (d, self.bytes[d]));
            self.bytes[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
            if let Some((d, was)) = dead {
                self.bytes[d] = was;
            }
            Ok(())
        }
        fn read(&mut self, at: u64, bytes: &mut [u8]) -> io::Result<()> {
            if self.blind == Some(at) {
                return Err(io::ErrorKind::Other.into());
            }
            bytes.copy_from_slice(&self.bytes[at as usize..at as usize + bytes.len()]);
            Ok(())
        }
        fn settle(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    const PLACE: usize = PIECE + SECTOR * 9;

    fn a_stick() -> Fake {
        Fake {
            bytes: vec![0xaa; PIECE * 6],
            ..Fake::default()
        }
    }

    fn it_starts(s: &Fake) -> bool {
        s.bytes[..PIECE].iter().any(|b| *b != 0)
    }

    #[test]
    fn it_writes_the_image_with_its_language_and_the_beginning_the_last() {
        let (all, sum) = an_image(PLACE);
        let known = Image {
            size: all.len() as u64,
            sha256: &sum,
        };
        let mut file = Cursor::new(all.clone());
        let place = check(&mut file, known, |_| true).unwrap();
        assert_eq!(place, PLACE as u64);
        let (mut stick, mut last) = (a_stick(), (0, 0));
        write(&mut file, known, (place, *b"en"), &mut stick, |w, r| {
            last = (w, r);
            true
        })
        .unwrap();
        assert_eq!(last, (100, 100));
        assert_eq!(stick.order.last(), Some(&0));
        let mut wanted = all.clone();
        wanted[PLACE..PLACE + 2].copy_from_slice(b"en");
        assert!(stick.bytes[..all.len()] == wanted[..]);
        // The copy of the old table is gone, and the rest is as it was.
        assert!(stick.bytes[PIECE * 5..].iter().all(|b| *b == 0));
        assert!(stick.bytes[PIECE * 4..PIECE * 5].iter().all(|b| *b == 0xaa));
    }

    #[test]
    fn another_image_is_known_before_touching_the_stick() {
        let (all, sum) = an_image(PLACE);
        let ask = |bytes: Vec<u8>, size: usize, sha256: &str| {
            let size = size as u64;
            check(&mut Cursor::new(bytes), Image { size, sha256 }, |_| true).is_ok()
        };
        assert!(ask(all.clone(), all.len(), &sum));
        assert!(!ask(all[..all.len() - SECTOR].to_vec(), all.len(), &sum));
        assert!(!ask(all.clone(), all.len(), &"0".repeat(64)));
        assert!(!ask(all.clone(), all.len(), ""));
        let mut changed = all.clone();
        changed[PIECE * 2] ^= 1;
        assert!(!ask(changed, all.len(), &sum));
        // Without the sector of the language, or in the beginning, that goes apart.
        let (all, sum) = an_image(SECTOR * 3);
        assert!(!ask(all.clone(), all.len(), &sum));
    }

    #[test]
    fn what_is_not_finished_does_not_start() {
        let (all, sum) = an_image(PLACE);
        let known = Image {
            size: all.len() as u64,
            sha256: &sum,
        };
        let place = (PLACE as u64, *b"es");
        // Changed after it was checked.
        let mut changed = all.clone();
        changed[PIECE * 3] ^= 1;
        let mut stick = a_stick();
        let r = write(
            &mut Cursor::new(changed),
            known,
            place,
            &mut stick,
            |_, _| true,
        );
        assert!(matches!(r, Err(Trouble::Other)) && !it_starts(&stick));
        // It fails at any moment before the end: two blanks, three pieces, and the beginning.
        for fails in 2..=6 {
            let mut stick = Fake { fails, ..a_stick() };
            let r = write(
                &mut Cursor::new(all.clone()),
                known,
                place,
                &mut stick,
                |_, _| true,
            );
            assert!(
                matches!(r, Err(Trouble::Stick(_))) && !it_starts(&stick),
                "{fails}"
            );
        }
        // One that says yes and does not keep it.
        let mut stick = Fake {
            dead: Some(PIECE * 2 + 7),
            ..a_stick()
        };
        let r = write(
            &mut Cursor::new(all.clone()),
            known,
            place,
            &mut stick,
            |_, _| true,
        );
        assert!(matches!(r, Err(Trouble::Bad)) && !it_starts(&stick));
        // The same in its beginning, and one that cannot be read, in the middle or there.
        let odd = [
            Fake {
                dead: Some(7),
                ..a_stick()
            },
            Fake {
                blind: Some(PIECE as u64),
                ..a_stick()
            },
            Fake {
                blind: Some(0),
                ..a_stick()
            },
        ];
        for mut stick in odd {
            stick.bytes[7] = 0;
            let mut file = Cursor::new(all.clone());
            assert!(write(&mut file, known, place, &mut stick, |_, _| true).is_err());
            assert!(!it_starts(&stick));
        }
        // The window is closed while it is written, or read back.
        for stop in [(60, 0), (100, 60)] {
            let mut stick = a_stick();
            let mut file = Cursor::new(all.clone());
            let r = write(&mut file, known, place, &mut stick, |w, r| (w, r) < stop);
            assert!(matches!(r, Err(Trouble::Stopped)) && !it_starts(&stick));
        }
        // One that is too small is not touched.
        let mut stick = Fake {
            bytes: vec![0xaa; PIECE * 3],
            ..Fake::default()
        };
        assert!(write(&mut Cursor::new(all), known, place, &mut stick, |_, _| true).is_err());
        assert!(stick.order.is_empty());
    }
}
