//! Verify Odiseus releases before the panel offers or installs them.

use std::fmt;
use std::io::{self, Read};

use flate2::bufread::GzDecoder;
use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const FILE_LIMIT: usize = 64 * 1024;
const ARCHIVE_LIMIT: u64 = 200 * 1024 * 1024;
const TAR_LIMIT: u64 = 512 * 1024 * 1024;
const BLOCK: usize = 512;

#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub from: Version,
    pub news: News,
    size: u64,
    sha256: [u8; 32],
}

impl Release {
    /// Compressed size for bounding the download before verification.
    pub fn size(&self) -> u64 {
        self.size
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct News {
    pub es: Vec<String>,
    pub en: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    FileTooLarge,
    Signature,
    Json,
    Product,
    Version,
    Prerelease,
    NotNewer,
    FromVersion,
    InstalledTooOld,
    DigestField,
    SizeField,
    News,
    ArchiveSize,
    ArchiveDigest,
    Gzip,
    TarTooLarge,
    Truncated,
    TarHeader,
    TarChecksum,
    EntryType,
    EntryPath,
    DuplicateProgram,
    MissingProgram,
    TarEnd,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FileTooLarge => "The release file is larger than 64 KiB.",
            Self::Signature => "The release signature did not verify with a trusted key.",
            Self::Json => "The release file is not a valid JSON object.",
            Self::Product => "The release is not for Odiseus.",
            Self::Version => "The release version is invalid.",
            Self::Prerelease => "The release is a prerelease.",
            Self::NotNewer => "The release is not newer than the installed version.",
            Self::FromVersion => "The minimum installed version is invalid.",
            Self::InstalledTooOld => "The installed version is too old for this update.",
            Self::DigestField => "The release SHA-256 digest is invalid.",
            Self::SizeField => "The release archive size is invalid.",
            Self::News => "The release must have valid news in Spanish and English.",
            Self::ArchiveSize => "The archive size does not match the release.",
            Self::ArchiveDigest => "The archive SHA-256 digest does not match the release.",
            Self::Gzip => "The archive is not a valid single-member gzip file.",
            Self::TarTooLarge => "The decompressed archive is too large.",
            Self::Truncated => "The archive is truncated.",
            Self::TarHeader => "The archive has an invalid tar header.",
            Self::TarChecksum => "A tar header checksum is invalid.",
            Self::EntryType => "The archive contains an entry that is not a regular file.",
            Self::EntryPath => "The archive contains an unsafe path.",
            Self::DuplicateProgram => "The archive contains more than one Odiseus program.",
            Self::MissingProgram => "The archive does not contain the Odiseus program.",
            Self::TarEnd => "The tar archive has an invalid end marker or padding.",
        })
    }
}

impl std::error::Error for Refused {}

// Keep fields untyped here so a later field cannot mask an earlier refusal.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Manifest {
    product: Value,
    version: Value,
    from: Value,
    sha256: Value,
    size: Value,
    news: Value,
}

/// Check the exact signed bytes before trusting any release metadata.
pub fn read(
    file: &[u8],
    signature: &[u8],
    keys: &[[u8; 32]],
    installed: &Version,
) -> Result<Release, Refused> {
    match read_offer(file, signature, keys, installed)? {
        Offer::Newer(release) => Ok(release),
        Offer::NotNewer(_) => Err(Refused::NotNewer),
    }
}

pub(crate) enum Offer {
    Newer(Release),
    NotNewer(Version),
}

pub(crate) fn read_offer(
    file: &[u8],
    signature: &[u8],
    keys: &[[u8; 32]],
    installed: &Version,
) -> Result<Offer, Refused> {
    if file.len() > FILE_LIMIT {
        return Err(Refused::FileTooLarge);
    }
    if signature.len() != 64
        || !keys.iter().any(|key| {
            UnparsedPublicKey::new(&ED25519, key)
                .verify(file, signature)
                .is_ok()
        })
    {
        return Err(Refused::Signature);
    }
    if file
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        != Some(b'{')
    {
        return Err(Refused::Json);
    }
    let manifest: Manifest = serde_json::from_slice(file).map_err(|_| Refused::Json)?;
    if manifest.product.as_str() != Some("odiseus") {
        return Err(Refused::Product);
    }
    let version = parse_version(&manifest.version).ok_or(Refused::Version)?;
    if !version.pre.is_empty() {
        return Err(Refused::Prerelease);
    }
    if !version.cmp_precedence(installed).is_gt() {
        return Ok(Offer::NotNewer(version));
    }
    let from = parse_version(&manifest.from).ok_or(Refused::FromVersion)?;
    if installed.cmp_precedence(&from).is_lt() {
        return Err(Refused::InstalledTooOld);
    }
    let sha256 = manifest
        .sha256
        .as_str()
        .and_then(hex_32)
        .ok_or(Refused::DigestField)?;
    let size = manifest
        .size
        .as_u64()
        .filter(|size| (1..=ARCHIVE_LIMIT).contains(size))
        .ok_or(Refused::SizeField)?;
    if !manifest.news.is_object() {
        return Err(Refused::News);
    }
    let news: News = serde_json::from_value(manifest.news).map_err(|_| Refused::News)?;
    if [&news.es, &news.en].into_iter().any(|sentences| {
        !(1..=5).contains(&sentences.len())
            || sentences.iter().any(|sentence| {
                sentence.trim().is_empty()
                    || sentence.chars().count() > 140
                    || sentence.chars().any(char::is_control)
            })
    }) {
        return Err(Refused::News);
    }
    Ok(Offer::Newer(Release {
        version,
        from,
        news,
        size,
        sha256,
    }))
}

fn parse_version(value: &Value) -> Option<Version> {
    Version::parse(value.as_str()?).ok()
}

pub(crate) fn hex_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(2 * index..2 * index + 2)?, 16).ok()?;
    }
    Some(digest)
}

/// Authenticate the compressed archive before reading any tar data.
pub fn program(archive: &[u8], release: &Release) -> Result<Vec<u8>, Refused> {
    if u64::try_from(archive.len()).ok() != Some(release.size) {
        return Err(Refused::ArchiveSize);
    }
    if Sha256::digest(archive)[..] != release.sha256 {
        return Err(Refused::ArchiveDigest);
    }

    // Keep only the program in memory and read one extra byte to detect the limit.
    let mut tar = GzDecoder::new(archive).take(TAR_LIMIT + 1);
    let result = unpack(&mut tar);
    if tar.limit() == 0 {
        return Err(Refused::TarTooLarge);
    }
    let program = result?;
    if !tar.into_inner().into_inner().is_empty() {
        return Err(Refused::Gzip);
    }
    program.ok_or(Refused::MissingProgram)
}

fn unpack(tar: &mut io::Take<GzDecoder<&[u8]>>) -> Result<Option<Vec<u8>>, Refused> {
    let mut program = None;
    let mut header = [0; BLOCK];
    loop {
        tar.read_exact(&mut header).map_err(archive_error)?;
        if header == [0; BLOCK] {
            break;
        }
        let (is_program, size) = entry(&header)?;
        let padded = size
            .checked_next_multiple_of(BLOCK as u64)
            .filter(|&padded| padded < tar.limit())
            .ok_or(Refused::TarTooLarge)?;
        let mut body = tar.by_ref().take(size);
        if is_program {
            if program.is_some() {
                return Err(Refused::DuplicateProgram);
            }
            let mut bytes = Vec::new();
            body.read_to_end(&mut bytes).map_err(archive_error)?;
            program = Some(bytes);
        } else {
            io::copy(&mut body, &mut io::sink()).map_err(archive_error)?;
        }
        if body.limit() != 0 {
            return Err(Refused::Truncated);
        }
        let mut padding = tar.by_ref().take(padded - size);
        io::copy(&mut padding, &mut io::sink()).map_err(archive_error)?;
        if padding.limit() != 0 {
            return Err(Refused::Truncated);
        }
    }

    // GNU tar writes a second zero block and can pad the rest of its record.
    tar.read_exact(&mut header).map_err(archive_error)?;
    if header != [0; BLOCK] {
        return Err(Refused::TarEnd);
    }
    let before = tar.limit();
    loop {
        let count = tar.read(&mut header).map_err(archive_error)?;
        if count == 0 {
            break;
        }
        let bytes = header.get(..count).ok_or(Refused::TarEnd)?;
        if bytes.iter().any(|&byte| byte != 0) {
            return Err(Refused::TarEnd);
        }
    }
    if !(before - tar.limit()).is_multiple_of(BLOCK as u64) {
        return Err(Refused::Truncated);
    }
    Ok(program)
}

fn archive_error(error: io::Error) -> Refused {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        Refused::Truncated
    } else {
        Refused::Gzip
    }
}

fn entry(header: &[u8; BLOCK]) -> Result<(bool, u64), Refused> {
    let checksum = octal(header.get(148..156)).ok_or(Refused::TarChecksum)?;
    let sum: u64 = header
        .iter()
        .enumerate()
        .map(|(index, &byte)| {
            u64::from(if (148..156).contains(&index) {
                b' '
            } else {
                byte
            })
        })
        .sum();
    if checksum != sum {
        return Err(Refused::TarChecksum);
    }
    if !matches!(header.get(156), Some(b'0' | 0)) {
        return Err(Refused::EntryType);
    }
    let name = tar_string(header.get(..100).ok_or(Refused::TarHeader)?);
    let prefix = match header.get(257..263) {
        Some(b"ustar\0") => tar_string(header.get(345..500).ok_or(Refused::TarHeader)?),
        Some(b"ustar " | b"\0\0\0\0\0\0") => b"",
        _ => return Err(Refused::TarHeader),
    };
    if name.is_empty() || unsafe_path(name) || unsafe_path(prefix) {
        return Err(Refused::EntryPath);
    }
    let size = octal(header.get(124..136)).ok_or(Refused::TarHeader)?;
    Ok((prefix.is_empty() && name == b"odiseus", size))
}

fn tar_string(field: &[u8]) -> &[u8] {
    field.split(|&byte| byte == 0).next().unwrap_or_default()
}

fn unsafe_path(path: &[u8]) -> bool {
    path.starts_with(b"/")
        || path.contains(&b'\\')
        || path.get(1) == Some(&b':')
        || path.split(|&byte| byte == b'/').any(|part| part == b"..")
}

fn octal(field: Option<&[u8]>) -> Option<u64> {
    let digits = std::str::from_utf8(field?).ok()?;
    let digits = digits.trim_end_matches([' ', '\0']).trim_start_matches(' ');
    if digits.starts_with('+') {
        return None;
    }
    u64::from_str_radix(digits, 8).ok()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::GzEncoder};
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;

    use super::*;

    const INSTALLED: Version = Version::new(0, 8, 0);

    fn key() -> Ed25519KeyPair {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap()
    }

    fn public(key: &Ed25519KeyPair) -> [u8; 32] {
        key.public_key().as_ref().try_into().unwrap()
    }

    fn manifest(archive: &[u8]) -> Value {
        let digest: String = Sha256::digest(archive)
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        json!({
            "product": "odiseus",
            "version": "0.9.0",
            "from": "0.8.0",
            "sha256": digest,
            "size": archive.len(),
            "news": {"es": ["Ya está disponible."], "en": ["Now available."]},
            "future": {"extra": true}
        })
    }

    fn signed(file: &Value, key: &Ed25519KeyPair) -> Result<Release, Refused> {
        let bytes = serde_json::to_vec(file).unwrap();
        let signature = key.sign(&bytes);
        read(&bytes, signature.as_ref(), &[public(key)], &INSTALLED)
    }

    #[test]
    fn either_trusted_key_can_sign_the_exact_bytes() {
        let first = key();
        let spare = key();
        let keys = [public(&first), public(&spare)];
        let mut file = serde_json::to_vec(&manifest(b"archive")).unwrap();
        for signer in [&first, &spare] {
            let sig = signer.sign(&file);
            let release = read(&file, sig.as_ref(), &keys, &INSTALLED).unwrap();
            assert_eq!(release.version, Version::new(0, 9, 0));
            assert_eq!(release.from, INSTALLED);
            assert_eq!(release.size(), 7);
        }

        let check = |file: &[u8], sig: &[u8], reason| {
            assert_eq!(read(file, sig, &keys, &INSTALLED), Err(reason));
        };
        let sig = first.sign(&file);
        let mut changed_sig = sig.as_ref().to_vec();
        changed_sig[0] ^= 1;
        check(&file, &changed_sig, Refused::Signature);
        check(&file, &changed_sig[..63], Refused::Signature);
        let untrusted = key().sign(&file);
        check(&file, untrusted.as_ref(), Refused::Signature);
        file[0] ^= 1;
        check(&file, sig.as_ref(), Refused::Signature);
        let sig = first.sign(&file);
        check(&file, sig.as_ref(), Refused::Json);
    }

    #[test]
    fn rejects_metadata_in_order() {
        let key = key();
        let oversized = read(&[0; FILE_LIMIT + 1], &[], &[], &INSTALLED);
        assert_eq!(oversized, Err(Refused::FileTooLarge));
        let mut file = manifest(b"archive");
        file["product"] = json!("another product");
        file["version"] = json!(null);
        file["from"] = json!([]);
        assert_eq!(signed(&file, &key), Err(Refused::Product));
        file["product"] = json!("odiseus");
        assert_eq!(signed(&file, &key), Err(Refused::Version));
        for version in ["0.8.0", "0.7.9", "0.8.0+build"] {
            file["version"] = json!(version);
            assert_eq!(signed(&file, &key), Err(Refused::NotNewer));
        }
        file["version"] = json!("1.0.0-rc.1");
        assert_eq!(signed(&file, &key), Err(Refused::Prerelease));
        file["version"] = json!("1.0.0");
        assert_eq!(signed(&file, &key), Err(Refused::FromVersion));
        file["from"] = json!("0.8.1");
        file["size"] = json!(0);
        assert_eq!(signed(&file, &key), Err(Refused::InstalledTooOld));
        file["from"] = json!("0.8.0+build");
        assert_eq!(signed(&file, &key), Err(Refused::SizeField));
        file["size"] = json!(ARCHIVE_LIMIT + 1);
        assert_eq!(signed(&file, &key), Err(Refused::SizeField));
        file["size"] = json!(1);
        file["sha256"] = json!("z".repeat(64));
        assert_eq!(signed(&file, &key), Err(Refused::DigestField));
    }

    #[test]
    fn news_needs_both_languages_and_short_printable_sentences() {
        let key = key();
        let mut file = manifest(b"archive");
        for news in [
            json!({"es": ["Hola."]}),
            json!({"es": [], "en": ["Hello."]}),
            json!({"es": ["Hola."], "en": vec!["Hello."; 6]}),
            json!({"es": ["á".repeat(141)], "en": ["Hello."]}),
            json!({"es": ["Hola."], "en": ["Hello.\n"]}),
        ] {
            file["news"] = news;
            assert_eq!(signed(&file, &key), Err(Refused::News));
        }
        file["news"] = json!({"es": ["á".repeat(140)], "en": ["Hello."]});
        assert!(signed(&file, &key).is_ok());
    }

    fn checksum(header: &mut [u8]) {
        header[148..156].fill(b' ');
        let sum: u32 = header.iter().copied().map(u32::from).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    }

    fn tar(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for &(name, kind, body) in entries {
            let mut header = [0; BLOCK];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[100..108].copy_from_slice(b"0000755\0");
            header[108..116].copy_from_slice(b"0000000\0");
            header[116..124].copy_from_slice(b"0000000\0");
            header[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
            header[136..148].copy_from_slice(b"00000000000\0");
            header[156] = kind;
            header[257..265].copy_from_slice(b"ustar  \0");
            checksum(&mut header);
            tar.extend(header);
            tar.extend_from_slice(body);
            tar.resize(tar.len().next_multiple_of(BLOCK), 0);
        }
        // The release script uses GNU tar's default 20-block records.
        tar.resize((tar.len() + 2 * BLOCK).next_multiple_of(20 * BLOCK), 0);
        tar
    }

    fn gzip(tar: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(tar).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn verifies_the_archive_before_unpacking_the_program() {
        let key = key();
        let tar = tar(&[("odiseus", b'0', b"binary"), ("LICENSE", 0, b"license")]);
        let archive = gzip(&tar);
        let release = signed(&manifest(&archive), &key).unwrap();
        assert_eq!(program(&archive, &release).unwrap().as_slice(), b"binary");
        assert_eq!(program(b"", &release), Err(Refused::ArchiveSize));
        let invalid_gzip = vec![0; archive.len()];
        let wrong_digest = program(&invalid_gzip, &release);
        assert_eq!(wrong_digest, Err(Refused::ArchiveDigest));
        let release = signed(&manifest(&invalid_gzip), &key).unwrap();
        assert_eq!(program(&invalid_gzip, &release), Err(Refused::Gzip));
    }

    #[test]
    fn refuses_unsafe_or_incomplete_tars() {
        let key = key();
        let check = |tar: &[u8], reason| {
            let archive = gzip(tar);
            let release = signed(&manifest(&archive), &key).unwrap();
            assert_eq!(program(&archive, &release), Err(reason));
        };
        let executable = ("odiseus", b'0', b"binary".as_slice());
        for kind in *b"125x" {
            check(
                &tar(&[executable, ("extra", kind, b"")]),
                Refused::EntryType,
            );
        }
        for path in ["../odiseus", "sub/../odiseus", "/odiseus"] {
            check(&tar(&[executable, (path, b'0', b"")]), Refused::EntryPath);
        }
        check(&tar(&[executable, executable]), Refused::DuplicateProgram);
        let license_only = tar(&[("LICENSE", b'0', b"license")]);
        check(&license_only, Refused::MissingProgram);

        let mut archive = tar(&[executable]);
        check(&archive[..BLOCK + 2], Refused::Truncated);
        check(&archive[..3 * BLOCK], Refused::Truncated);
        archive[0] ^= 1;
        check(&archive, Refused::TarChecksum);
        archive[124..136].copy_from_slice(format!("{:011o}\0", TAR_LIMIT + 1).as_bytes());
        checksum(&mut archive[..BLOCK]);
        check(&archive, Refused::TarTooLarge);
    }
}
