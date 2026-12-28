//! What is a USB stick (P2). Everything that is not sure is left out: an internal disk is never offered.

/// Of one disk, as Windows describes it. Two that are equal are the same stick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// The number Windows gives it now. Another one can have it later.
    pub number: u32,
    pub usb: bool,
    /// What Windows calls removable: the sticks, and not the external hard disks.
    pub removable: bool,
    pub name: String,
    pub serial: String,
    pub size: u64,
    pub sector: u32,
    /// How many times its card has been changed: a reader is the same one with another card.
    pub media: u32,
}

/// Why one is not offered. Only of those by USB is something said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Inside the computer, or it cannot be known.
    NotUsb,
    /// An external hard disk: it usually has somebody's things.
    NotRemovable,
    /// This Windows lives in it.
    Windows,
    Small,
    /// Some external disks say that they are removable.
    Big,
    /// The image has sectors of 512, and would not start from another one.
    Sector,
}

/// No stick needs more, and from here on it is often a disk with somebody's things.
const BIG: u64 = 300_000_000_000;

/// `windows` are the disks where the running Windows is; `None` when that is not known, and then no disk is good.
pub fn is_good(d: &Disk, windows: Option<&[u32]>, image: u64) -> Result<(), No> {
    if !d.usb {
        return Err(No::NotUsb);
    }
    if windows.is_none_or(|w| w.is_empty() || w.contains(&d.number)) {
        return Err(No::Windows);
    }
    if !d.removable {
        return Err(No::NotRemovable);
    }
    if d.sector != 512 {
        return Err(No::Sector);
    }
    if d.size < image {
        return Err(No::Small);
    }
    if d.size > BIG {
        return Err(No::Big);
    }
    Ok(())
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(four.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    let eight = bytes.get(at..at + 8)?;
    Some(u64::from_le_bytes(eight.try_into().ok()?))
}

/// The text that a description points to. Zero is that there is none.
fn text(bytes: &[u8], at: usize) -> String {
    let at = number(bytes, at).unwrap_or(0) as usize;
    let rest = if at == 0 { None } else { bytes.get(at..) };
    let rest = rest.unwrap_or_default().iter().take_while(|b| **b != 0);
    let clean: String = rest
        .map(|b| char::from(*b))
        .map(|c| if c.is_ascii_graphic() { c } else { ' ' })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// From `STORAGE_DEVICE_DESCRIPTOR`, `DISK_GEOMETRY_EX` and the count of changes, as Windows fills them.
pub fn read(n: u32, descriptor: &[u8], geometry: &[u8], media: &[u8]) -> Option<Disk> {
    const USB: u32 = 7;
    let (vendor, product) = (text(descriptor, 12), text(descriptor, 16));
    Some(Disk {
        number: n,
        usb: number(descriptor, 28)? == USB,
        removable: *descriptor.get(10)? != 0,
        name: format!("{vendor} {product}").trim().to_owned(),
        serial: text(descriptor, 24),
        size: long(geometry, 24)?,
        sector: number(geometry, 20)?,
        media: number(media, 0)?,
    })
}

/// From `VOLUME_DISK_EXTENTS`: the disks where a volume is.
pub fn read_extents(bytes: &[u8]) -> Option<Vec<u32>> {
    let many = number(bytes, 0)? as usize;
    (0..many).map(|i| number(bytes, 8 + i * 24)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick() -> Disk {
        Disk {
            number: 2,
            usb: true,
            removable: true,
            name: "Kingston DataTraveler 3.0".into(),
            serial: "E0D55EA573".into(),
            size: 16_000_000_000,
            sector: 512,
            media: 1,
        }
    }

    #[test]
    fn only_a_stick_is_offered() {
        let image = 500_000_000;
        let ask = |d: &Disk| is_good(d, Some(&[0]), image);
        assert_eq!(ask(&stick()), Ok(()));
        let inside = Disk {
            usb: false,
            ..stick()
        };
        assert_eq!(ask(&inside), Err(No::NotUsb));
        let external = Disk {
            removable: false,
            ..stick()
        };
        assert_eq!(ask(&external), Err(No::NotRemovable));
        let small = Disk {
            size: image - 1,
            ..stick()
        };
        assert_eq!(ask(&small), Err(No::Small));
        let big = Disk {
            size: 500_000_000_000,
            ..stick()
        };
        assert_eq!(ask(&big), Err(No::Big));
        let other = Disk {
            sector: 4096,
            ..stick()
        };
        assert_eq!(ask(&other), Err(No::Sector));
    }

    #[test]
    fn not_the_one_of_windows_nor_any_if_that_is_not_known() {
        assert_eq!(is_good(&stick(), Some(&[0, 2]), 1), Err(No::Windows));
        assert_eq!(is_good(&stick(), Some(&[]), 1), Err(No::Windows));
        assert_eq!(is_good(&stick(), None, 1), Err(No::Windows));
    }

    #[test]
    fn it_reads_what_windows_says() {
        let mut d = vec![0u8; 80];
        d[10] = 1;
        d[12..16].copy_from_slice(&40u32.to_le_bytes());
        d[16..20].copy_from_slice(&50u32.to_le_bytes());
        d[28..32].copy_from_slice(&7u32.to_le_bytes());
        d[40..49].copy_from_slice(b"Kingston\0");
        d[50..62].copy_from_slice(b"DT  3.0   \x01\0");
        let one = 1u32.to_le_bytes();
        let mut g = vec![0u8; 40];
        g[20..24].copy_from_slice(&512u32.to_le_bytes());
        g[24..32].copy_from_slice(&16_000_000_000u64.to_le_bytes());
        let seen = read(2, &d, &g, &one).unwrap();
        assert_eq!(
            seen,
            Disk {
                name: "Kingston DT 3.0".into(),
                serial: String::new(),
                ..stick()
            }
        );
        // Cut answers, and texts that point outside.
        assert_eq!(read(2, &d[..20], &g, &one), None);
        assert_eq!(read(2, &d, &g[..28], &one), None);
        assert_eq!(read(2, &d, &g, &[]), None);
        d[12..16].copy_from_slice(&4000u32.to_le_bytes());
        assert_eq!(read(2, &d, &g, &one).unwrap().name, "DT 3.0");

        let mut e = vec![0u8; 56];
        e[0] = 2;
        e[8] = 1;
        e[32] = 3;
        assert_eq!(read_extents(&e), Some(vec![1, 3]));
        assert_eq!(read_extents(&e[..30]), None);
    }
}
