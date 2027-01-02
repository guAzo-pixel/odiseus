//! Lists the drawings of the theme of the player, so that each file goes inside the program.

use std::{env, fs, path::PathBuf};

fn main() {
    let folder = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/look/drawings");
    println!("cargo:rerun-if-changed=src/look/drawings");
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut code =
        String::from("pub fn get(name: &str) -> Option<&'static [u8]> {\n    Some(match name {\n");
    for name in names {
        let path = folder.join(&name);
        code += &format!("        {name:?} => include_bytes!({path:?}),\n");
    }
    code += "        _ => return None,\n    })\n}\n";
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("drawings.rs"),
        code,
    )
    .unwrap();
}
