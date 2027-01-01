//! The address that somebody pastes. It is data, never an order (spec: video-download, R13).
//!
//! What keeps the home out of reach is the firewall of the container (see `isolate`). This
//! only says it before, with words.

use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};

use url::{Host, Url};

use super::Why;

/// Networks that are never the internet: of the home, of the server or of nobody.
pub const NOT_INTERNET: [(Ipv4Addr, u8); 15] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
    (Ipv4Addr::new(192, 88, 99, 0), 24),
];

fn internet(ip: IpAddr) -> bool {
    let v4 = match ip {
        IpAddr::V4(v4) => v4,
        // The container has no IPv6, so only an IPv4 written as IPv6 says something.
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4,
            // Global unicast is 2000::/3.
            None => return v6.segments()[0] & 0xe000 == 0x2000,
        },
    };
    !NOT_INTERNET.iter().any(|(net, bits)| {
        let mask = u32::MAX << (32 - bits);
        u32::from(v4) & mask == u32::from(*net) & mask
    })
}

/// The address, if it is one of a page of the internet. `find` says where a name leads.
pub fn check_with(
    text: &str,
    find: impl FnOnce(&str) -> std::io::Result<Vec<IpAddr>>,
) -> Result<String, Why> {
    let text = text.trim();
    if text.len() > 2000 || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(Why::Address);
    }
    let url = Url::parse(text).map_err(|_| Why::Address)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Why::Address);
    }
    // A password in the address is an account of another site (R9).
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Why::Account);
    }
    match url.host() {
        None => return Err(Why::Address),
        Some(Host::Ipv4(ip)) if !internet(ip.into()) => return Err(Why::Home),
        Some(Host::Ipv6(ip)) if !internet(ip.into()) => return Err(Why::Home),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            let local = [".local", ".lan", ".home", ".internal", ".arpa", "localhost"];
            if !name.contains('.') || local.iter().any(|end| name.ends_with(end)) {
                return Err(Why::Home);
            }
            let found = find(name).map_err(|_| Why::Unreachable)?;
            if found.is_empty() {
                return Err(Why::Unreachable);
            }
            if found.into_iter().any(|ip| !internet(ip)) {
                return Err(Why::Home);
            }
        }
        Some(_) => {}
    }
    Ok(url.into())
}

pub fn check(text: &str) -> Result<String, Why> {
    check_with(text, |name| {
        Ok((name, 443).to_socket_addrs()?.map(|a| a.ip()).collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(ip: &'static str) -> impl FnOnce(&str) -> std::io::Result<Vec<IpAddr>> {
        move |_| Ok(vec![ip.parse().unwrap()])
    }

    #[test]
    fn a_page_of_the_internet_is_taken_as_it_is() {
        let got = check_with(" https://example.org/watch?v=a&t=2 ", to("93.184.216.34"));
        assert_eq!(got.unwrap(), "https://example.org/watch?v=a&t=2");
    }

    #[test]
    fn what_is_not_a_page_of_the_internet_is_refused() {
        for text in [
            "--exec=id",
            "-h",
            "file:///etc/passwd",
            "ftp://example.org/a",
            "ytsearch:something",
            "https://example.org/a b",
            "https://example.org/a\n--exec",
            "",
        ] {
            assert_eq!(
                check_with(text, to("93.184.216.34")),
                Err(Why::Address),
                "{text:?}"
            );
        }
        assert_eq!(
            check_with("https://me:secret@example.org/", to("93.184.216.34")),
            Err(Why::Account)
        );
    }

    #[test]
    fn an_address_of_the_home_is_refused_also_behind_a_name() {
        for text in [
            "http://192.168.1.1/",
            "http://127.0.0.1:2019/config",
            "http://10.0.0.5/",
            "http://172.20.0.2/",
            "http://100.101.102.103/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://[::ffff:192.168.1.1]/",
            // The same address, written another way.
            "http://2130706433/",
            "http://0x7f.1/",
            "http://router/",
            "http://films.home/",
            "http://localhost./",
        ] {
            assert_eq!(
                check_with(text, to("93.184.216.34")),
                Err(Why::Home),
                "{text}"
            );
        }
        for ip in ["192.168.1.254", "127.0.0.1", "fe80::1"] {
            assert_eq!(
                check_with("https://example.org/", to(ip)),
                Err(Why::Home),
                "{ip}"
            );
        }
    }
}
