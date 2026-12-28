//! Downloads the image (P4). What comes is not trusted: `record::check` says whether it is the one.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::time::Duration;

#[derive(Debug)]
pub enum Trouble {
    /// Trying again goes on from where it was.
    Cut(String),
    /// It does not fit in this computer.
    Full,
    /// It is not there, or it is not what was expected.
    Gone(String),
    /// `tick` said so.
    Stopped,
}

/// Fills `file` up to `size`, from what it already has.
pub fn fetch(
    from: &str,
    file: &mut File,
    size: u64,
    mut tick: impl FnMut(u8) -> bool,
) -> Result<(), Trouble> {
    let mut has = file.seek(SeekFrom::End(0)).map_err(saving)?;
    if has > size {
        file.set_len(0).map_err(saving)?;
        has = file.seek(SeekFrom::Start(0)).map_err(saving)?;
    }
    if has == size {
        return Ok(());
    }
    let agent = ureq::AgentBuilder::new()
        .https_only(from.starts_with("https:"))
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(30))
        .user_agent("odiseus-usb")
        .build();
    let answer = agent
        .get(from)
        .set("Range", &format!("bytes={has}-"))
        .call();
    let answer = match answer {
        Ok(a) => a,
        Err(ureq::Error::Status(code @ 400..=499, _)) if code != 408 && code != 429 => {
            return Err(Trouble::Gone(format!("HTTP {code}")));
        }
        Err(ureq::Error::Status(code, _)) => return Err(Trouble::Cut(format!("HTTP {code}"))),
        Err(ureq::Error::Transport(t)) => return Err(Trouble::Cut(t.kind().to_string())),
    };
    // One that does not know how to go on sends it all.
    if answer.status() != 206 && has > 0 {
        file.set_len(0).map_err(saving)?;
        has = file.seek(SeekFrom::Start(0)).map_err(saving)?;
    }
    // One byte more than expected is enough to know that it is another thing.
    let mut body = answer.into_reader().take(size - has + 1);
    let mut piece = vec![0; 1 << 16];
    loop {
        let many = match body.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => return Err(Trouble::Cut(e.kind().to_string())),
        };
        file.write_all(&piece[..many]).map_err(saving)?;
        has += many as u64;
        if !tick((has * 100 / size.max(1)).min(100) as u8) {
            return Err(Trouble::Stopped);
        }
    }
    match has {
        h if h == size => Ok(()),
        h if h < size => Err(Trouble::Cut("it ended before its time".into())),
        _ => Err(Trouble::Gone("it is too big".into())),
    }
}

fn saving(e: io::Error) -> Trouble {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Trouble::Full,
        _ => Trouble::Gone(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Answers each request with the next of these, and gives back what was asked.
    fn server(answers: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let from = format!("http://{}/image", tcp.local_addr().unwrap());
        let run = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut one, _) = tcp.accept().unwrap();
                let lines = BufReader::new(one.try_clone().unwrap()).lines();
                let lines = lines.map(Result::unwrap).take_while(|l| !l.is_empty());
                let range = lines.filter(|l| l.to_lowercase().starts_with("range"));
                asked.extend(range.collect::<Vec<_>>());
                one.write_all(&answer).unwrap();
            }
            asked
        });
        (from, run)
    }

    fn all(file: &mut File) -> Vec<u8> {
        let mut bytes = Vec::new();
        file.rewind().unwrap();
        file.read_to_end(&mut bytes).unwrap();
        bytes
    }

    fn a_file(name: &str) -> File {
        let path = std::env::temp_dir().join(format!("odiseus-usb-{}-{name}", std::process::id()));
        let mut how = File::options();
        let file = how.read(true).write(true).create(true).truncate(true);
        file.open(path).unwrap()
    }

    #[test]
    fn it_goes_on_from_where_it_was_cut() {
        let cut = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n01234".to_vec();
        let rest = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\n\r\n56789".to_vec();
        let (from, run) = server(vec![cut, rest]);
        let mut file = a_file("cut");
        let r = fetch(&from, &mut file, 10, |_| true);
        assert!(matches!(r, Err(Trouble::Cut(_))), "{r:?}");
        let mut last = 0;
        fetch(&from, &mut file, 10, |n| {
            last = n;
            true
        })
        .unwrap();
        assert_eq!((all(&mut file), last), (b"0123456789".to_vec(), 100));
        assert_eq!(run.join().unwrap()[1].to_lowercase(), "range: bytes=5-");
        // It is all there: it asks nothing.
        fetch(&from, &mut file, 10, |_| true).unwrap();
    }

    #[test]
    fn it_starts_again_when_the_other_side_cannot_go_on() {
        let whole = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n0123456789".to_vec();
        let (from, _run) = server(vec![whole]);
        let mut file = a_file("whole");
        file.write_all(b"xyz").unwrap();
        fetch(&from, &mut file, 10, |_| true).unwrap();
        assert_eq!(all(&mut file), b"0123456789");
    }

    #[test]
    fn what_is_not_there_is_not_tried_for_ever() {
        let no = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec();
        let big = b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n0123456789ab".to_vec();
        let (from, _run) = server(vec![no, big]);
        for name in ["no", "big"] {
            let r = fetch(&from, &mut a_file(name), 10, |_| true);
            assert!(matches!(r, Err(Trouble::Gone(_))), "{name} {r:?}");
        }
    }
}
