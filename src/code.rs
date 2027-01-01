//! The code of 20 signs that gives a new server its name from a computer (spec: docs/specs/start-on-a-computer.md,
//! R3 and R4). It is 100 bits: 26 say the address of the server at home, and 74 are random. The page of the project
//! reads it (`pages/name/code.js`) and both make the same key from the random ones.

use std::net::Ipv4Addr;
use std::num::NonZeroU32;

use ring::pbkdf2;

/// Crockford's base 32: no `I`, `L`, `O` or `U`.
const SIGNS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const LONG: usize = 20;
const RANDOM_BITS: u32 = 74;
const ROUNDS: u32 = 600_000;
/// So that a key or a text made for something else is never taken for this.
pub const FOR: &[u8] = b"odiseus-code-1";

/// The 26 bits of an address of a home: which of the three kinds, and where in it.
fn place(address: Ipv4Addr) -> Option<u32> {
    let [a, b, c, d] = address.octets();
    let (kind, rest) = match (a, b) {
        (192, 168) => (0, u32::from_be_bytes([0, 0, c, d])),
        (172, 16..32) => (1, u32::from_be_bytes([0, b - 16, c, d])),
        (10, _) => (2, u32::from_be_bytes([0, b, c, d])),
        _ => return None,
    };
    Some(kind << 24 | rest)
}

/// The signs, as they are shown: in groups of four.
pub fn write(address: Ipv4Addr, random: u128) -> Option<String> {
    let all = u128::from(place(address)?) << RANDOM_BITS | random & ((1 << RANDOM_BITS) - 1);
    let mut text = String::new();
    for i in 0..LONG {
        if i > 0 && i % 4 == 0 {
            text.push(' ');
        }
        let five = (all >> (5 * (LONG - 1 - i))) & 31;
        text.push(SIGNS[five as usize] as char);
    }
    Some(text)
}

/// The key that encrypts, from the random bits. It takes a moment on purpose.
pub fn key(address: Ipv4Addr, random: u128) -> [u8; 32] {
    let random = (random & ((1 << RANDOM_BITS) - 1)).to_be_bytes();
    let salt = [FOR, &address.octets()].concat();
    let mut key = [0; 32];
    let rounds = NonZeroU32::new(ROUNDS).expect("it is not zero");
    // The last 10 bytes are the ones that have the 74 bits.
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        &salt,
        &random[6..],
        &mut key,
    );
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANDOM: u128 = 0x123_4567_89ab_cdef_0123;

    /// The same ones as `pages/name/code.test.js`.
    #[test]
    fn every_kind_of_address_at_home() {
        for (address, code) in [
            ("192.168.1.50", "0004 S4HM ASW9 NF6Y Y093"),
            ("172.31.255.1", "8FZW 0MHM ASW9 NF6Y Y093"),
            ("10.20.30.40", "GM3R M4HM ASW9 NF6Y Y093"),
        ] {
            let got = write(address.parse().unwrap(), RANDOM).unwrap();
            assert_eq!(got, code, "{address}");
        }
        for away in ["8.8.8.8", "172.32.0.1", "192.169.0.1", "127.0.0.1"] {
            assert_eq!(write(away.parse().unwrap(), RANDOM), None, "{away}");
        }
    }

    #[test]
    fn only_74_bits_are_random() {
        let home = Ipv4Addr::new(192, 168, 1, 50);
        assert_eq!(write(home, RANDOM), write(home, RANDOM | 1 << 74));
        assert_eq!(key(home, RANDOM), key(home, RANDOM | 1 << 100));
        assert_ne!(key(home, RANDOM), key(home, RANDOM + 1));
    }
}
