//! Writes the settings of a lab server whose downloads are behind a VPN of our own (see
//! scripts/lab/leaks.sh). Only files are written, in the folder that is given.

use std::path::PathBuf;

use odiseus::compose::{self, Layout};
use odiseus::protection::{self, Choice, Company, Vpn};
use odiseus::{package, qbit};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

/// `ODISEUS_LAB_MODE` is `open`, `held` or `vpn`, the last one with the file of the lab's VPN in
/// `ODISEUS_LAB_WG`.
#[test]
#[ignore = "needs the lab"]
fn write_the_settings_of_a_lab() {
    let root = PathBuf::from(env("ODISEUS_LAB_ROOT"));
    let mut layout = Layout::standard(1000, 1000, "UTC");
    layout.root = root.clone();
    layout.data_root = root.join("data");
    let package = package::read("multimedia").expect("official package").0;
    let choice = match env("ODISEUS_LAB_MODE").as_str() {
        "open" => Choice::Open,
        "held" => Choice::Held,
        _ => {
            let text = std::fs::read_to_string(env("ODISEUS_LAB_WG")).unwrap();
            let w = protection::read(&text).unwrap_or_else(|e| panic!("{e}"));
            let vpn = Vpn {
                company: Company::Other,
                public_key: w.public_key,
                addresses: w.addresses,
                ip: protection::address_of(&w.host, w.port).unwrap(),
                host: w.host,
                port: w.port,
                open_port: None,
                stamp: 0,
            };
            std::fs::create_dir_all(layout.secrets()).unwrap();
            let conf = protection::conf(&vpn, &w.private_key, w.shared_key.as_deref());
            let vpn = Vpn {
                stamp: protection::stamp(&conf),
                ..vpn
            };
            std::fs::write(protection::conf_path(&layout.secrets()), conf).unwrap();
            // Without them, to see that looking would catch what they stop.
            let rules = match std::env::var_os("ODISEUS_LAB_NO_RULES") {
                Some(_) => String::new(),
                None => protection::rules(&vpn),
            };
            std::fs::write(layout.secrets().join(protection::RULES), rules).unwrap();
            Choice::Vpn(vpn)
        }
    };
    layout.downloads = choice.gate();
    let write = |path: PathBuf, text: String| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(layout.compose_file(), compose::generate(&package, &layout));
    write(
        layout.caddy_config(),
        compose::caddy_config(&package, None, false),
    );
    let settings = layout.app_config("qbittorrent").join("qBittorrent");
    if !settings.join("qBittorrent.conf").exists() {
        let hash = qbit::hash_password("lab-password", &[7; 16]);
        write(
            settings.join("qBittorrent.conf"),
            qbit::initial_config(&hash),
        );
    }
}
