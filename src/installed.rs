//! The packages of this server, and what they are together (spec: several-packages).

use std::fs;
use std::path::Path;

use crate::package::{self, Package};
use crate::update::{app_version, short_image};

/// A package and its text, which is what is kept.
pub type One = (Package, String);

/// Before there could be several, the only file had this name.
const OLD: &str = "package.toml";
/// The package without apps, that a server with only a name has.
pub const BASE: &str = "base";

fn file(name: &str) -> String {
    format!("{name}.toml")
}

/// The apps that are here, of any package. None in a new server, also when it only has its name.
pub fn apps(dir: &Path) -> Result<Vec<String>, String> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let all = read(dir)?.into_iter().flat_map(|(p, _)| p.services);
    Ok(all.map(|s| s.app).collect())
}

/// The installed packages, in the order of their names. An error if there is none.
pub fn read(dir: &Path) -> Result<Vec<One>, String> {
    let bad = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    let mut found: Vec<One> = Vec::new();
    let mut old = None;
    for entry in fs::read_dir(dir).map_err(bad)? {
        let entry = entry.map_err(bad)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Left by a cut while it was being written; the next time it is saved, it goes.
        if name.starts_with(".tmp") {
            continue;
        }
        if !entry.file_type().map_err(bad)?.is_file() || !name.ends_with(".toml") {
            return Err(format!("{} is not a package", entry.path().display()));
        }
        let text = fs::read_to_string(entry.path()).map_err(bad)?;
        let package = package::check(&text).map_err(|problems| {
            let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
            format!("{}: {}", entry.path().display(), lines.join("; "))
        })?;
        if name == file(&package.name) {
            found.push((package, text));
        } else if name == OLD {
            old = Some((package, text));
        } else {
            return Err(format!(
                "{} is the package `{}`",
                entry.path().display(),
                package.name
            ));
        }
    }
    // A cut may leave both: the new name is written first.
    if let Some(old) = old
        && !found.iter().any(|(p, _)| p.name == old.0.name)
    {
        found.push(old);
    }
    if found.len() > 1 {
        found.retain(|(p, _)| p.name != BASE);
    }
    found.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    match found.is_empty() {
        true => Err(format!("there is no package in {}", dir.display())),
        false => Ok(found),
    }
}

/// All the apps of this server, as if they were one package.
pub fn server(dir: &Path) -> Result<Package, String> {
    read(dir).map(|all| together(&all))
}

/// All of them as one, with the apps that this machine can run. What two of them share is there
/// once.
pub fn together(all: &[One]) -> Package {
    let mut whole = all_of_them(all);
    crate::adapters::trim(&mut whole, crate::preflight::memory());
    whole
}

fn all_of_them(all: &[One]) -> Package {
    let mut all = all.iter().map(|(p, _)| p);
    let mut whole = all.next().expect("at least one package").clone();
    for p in all {
        whole.name = format!("{} and {}", whole.name, p.name);
        for s in &p.services {
            if !whole.services.iter().any(|w| w.app == s.app) {
                whole.services.push(s.clone());
            }
        }
        for f in &p.folders {
            if !whole.folders.iter().any(|w| w.role == f.role) {
                whole.folders.push(f.clone());
            }
        }
        for c in &p.connections {
            if !whole.connections.contains(c) {
                whole.connections.push(c.clone());
            }
        }
    }
    whole
}

/// `new` with the apps it shares on the version they have, where that is newer (R4). An
/// install also keeps them if it is the same one, built again; an update takes it.
pub fn keeping(there: &[One], new: &One, update: bool) -> Result<One, String> {
    let (mut package, mut text) = new.clone();
    for (other, _) in there.iter().filter(|(p, _)| p.name != new.0.name) {
        for o in &other.services {
            let mut services = package.services.iter_mut();
            if let Some(s) =
                services.find(|s| s.name == o.name && s.app == o.app && s.image != o.image)
                && (app_version(&s.image) < app_version(&o.image)
                    || !update && app_version(&s.image) == app_version(&o.image))
            {
                text = with_image(&text, &s.image, &o.image)?;
                s.image.clone_from(&o.image);
            }
        }
    }
    // The text is what is kept, so it must say exactly this.
    if package::check(&text).ok().as_ref() != Some(&package) {
        return Err(format!(
            "the text of `{}` is written in an unexpected way",
            package.name
        ));
    }
    Ok((package, text))
}

/// The packages of the server with `new` among them, instead of the one with its name (R4).
pub fn with(there: &[One], new: &One) -> Result<Vec<One>, String> {
    let mut all: Vec<One> = there
        .iter()
        .filter(|(p, _)| p.name != new.0.name && p.name != BASE)
        .cloned()
        .collect();
    let (package, text) = keeping(&all, new, false)?;
    if package.name == BASE && !all.is_empty() {
        return Ok(all);
    }
    for (other, _) in &all {
        for s in &package.services {
            for o in &other.services {
                if (o.name == s.name) != (o.app == s.app) {
                    return Err(format!(
                        "`{}` has {} as `{}`, and `{}` has {} as `{}`: they cannot be on the same server",
                        other.name, o.app, o.name, package.name, s.app, s.name
                    ));
                }
                if o.name != s.name {
                    if o.web_port.is_some() && o.web_port == s.web_port {
                        return Err(format!(
                            "`{}` of `{}` and `{}` of `{}` want the same port",
                            o.name, other.name, s.name, package.name
                        ));
                    }
                    continue;
                }
                if o.web_port != s.web_port {
                    return Err(format!(
                        "`{}` has another port in `{}` than in `{}`",
                        s.name, other.name, package.name
                    ));
                }
                if o.image != s.image {
                    return Err(format!(
                        "`{}` is in `{}` too, with an older version ({}, and here {}). First: odiseus update all {}",
                        s.name,
                        other.name,
                        short_image(&o.image),
                        short_image(&s.image),
                        other.name
                    ));
                }
            }
        }
        for f in &package.folders {
            let same = other.folders.iter().find(|o| o.role == f.role);
            if let Some(o) = same.filter(|o| o.default != f.default) {
                return Err(format!(
                    "`{}` keeps `{}` in {} and `{}` in {}: they cannot be on the same server",
                    other.name, f.role, o.default, package.name, f.default
                ));
            }
        }
    }
    all.push((package, text));
    all.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    Ok(all)
}

fn with_image(text: &str, from: &str, to: &str) -> Result<String, String> {
    let quoted = |t: &str| format!("\"{t}\"");
    match text.matches(&quoted(from)).count() {
        1 => Ok(text.replacen(&quoted(from), &quoted(to), 1)),
        _ => Err(format!("cannot change {from} in the text of a package")),
    }
}

/// The packages that must change when an app they share gets another image.
pub fn sharing(there: &[One], but: &str, app: &str, image: &str) -> Result<Vec<One>, String> {
    let mut changed = Vec::new();
    for (package, text) in there.iter().filter(|(p, _)| p.name != but) {
        let mut package = package.clone();
        let mut service = package.services.iter_mut();
        if let Some(s) = service.find(|s| s.name == app && s.image != image) {
            let text = with_image(text, &s.image, image)?;
            s.image = image.to_owned();
            changed.push((package, text));
        }
    }
    Ok(changed)
}

/// The package `name`, and all the others as one. Without others, what is left is the server
/// with only its name (spec: remove, R5).
pub fn without(there: Vec<One>, name: &str) -> Result<(Package, Package), String> {
    let (gone, rest): (Vec<_>, Vec<_>) = there.into_iter().partition(|(p, _)| p.name == name);
    let Some((gone, _)) = gone.into_iter().next().filter(|(p, _)| p.name != BASE) else {
        return Err(format!(
            "the package `{name}` is not installed. Installed: {}",
            rest.iter()
                .map(|(p, _)| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    let rest = match rest.is_empty() {
        true => package::check(package::EMPTY).map_err(|_| "the empty package is wrong")?,
        false => together(&rest),
    };
    Ok((gone, rest))
}

/// Keeps one package among the installed ones, instead of the one with its name.
pub fn save(dir: &Path, one: &One) -> Result<(), String> {
    let name = &one.0.name;
    crate::backup::save_package_as(dir, &file(name), &one.1)?;
    // After the new one, so that a cut never leaves the server without it.
    let gone = |path: std::path::PathBuf| match fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    };
    if name != BASE {
        gone(dir.join(file(BASE)))?;
    }
    let old = fs::read_to_string(dir.join(OLD)).ok();
    let old = old.and_then(|t| package::check(&t).ok());
    if name != "package" && old.is_some_and(|p| p.name == *name || p.name == BASE) {
        gone(dir.join(OLD))?;
    }
    Ok(())
}

/// Takes a package out of `dir` and leaves it in the file `to`, in one step.
pub fn take_out(dir: &Path, name: &str, to: &Path) -> Result<(), String> {
    // The file of before too, or it would be this package again.
    let old = fs::read_to_string(dir.join(OLD)).ok();
    let old = old.and_then(|t| package::check(&t).ok());
    let old = old.is_some_and(|p| p.name == name);
    let new = dir.join(file(name));
    let bad = |e: std::io::Error| format!("cannot take `{name}` out of {}: {e}", dir.display());
    if new.exists() {
        if old && new != dir.join(OLD) {
            fs::remove_file(dir.join(OLD)).map_err(bad)?;
        }
        fs::rename(new, to).map_err(bad)
    } else if old {
        fs::rename(dir.join(OLD), to).map_err(bad)
    } else {
        Err(format!("the package `{name}` is not installed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both are tested, so both can be in a package. Multimedia has the new one.
    const OLD_RADARR: &str = "lscr.io/linuxserver/radarr:6.4.4.10685-ls319@sha256:7dfd049e79c00b16fbc29c3f5d96a9e7b9e73a23930b4c5b3c4541d60b366814";

    fn one(text: &str) -> One {
        (package::check(text).unwrap(), text.to_owned())
    }

    fn multimedia() -> One {
        one(package::official("multimedia").unwrap())
    }

    /// Only films, which Multimedia has too.
    fn films(image: &str) -> One {
        one(&format!(
            "[package]\nname = \"films\"\nversion = \"1.0.0\"\ndescription = \"d\"\nmin_odiseus = \"0.1.0\"\n\
             [[folder]]\nrole = \"downloads\"\ndefault = \"torrents\"\n\
             [[folder]]\nrole = \"media.movies\"\ndefault = \"media/movies\"\n\
             [[service]]\nname = \"radarr\"\napp = \"radarr\"\nimage = \"{image}\"\nweb_port = 7878\n"
        ))
    }

    /// Multimedia as it was before its Radarr was updated.
    fn before() -> One {
        let (p, text) = multimedia();
        one(&text.replace(&image_of(&p, "radarr"), OLD_RADARR))
    }

    fn image_of(p: &Package, app: &str) -> String {
        let s = p.services.iter().find(|s| s.name == app).unwrap();
        s.image.clone()
    }

    fn names(all: &[One]) -> Vec<&str> {
        all.iter().map(|(p, _)| p.name.as_str()).collect()
    }

    #[test]
    fn the_file_of_before_is_read_and_becomes_one_of_many() {
        let d = tempfile::tempdir().unwrap();
        assert!(read(d.path()).is_err());
        crate::backup::save_package(d.path(), &multimedia().1).unwrap();
        assert_eq!(names(&read(d.path()).unwrap()), ["multimedia"]);
        save(d.path(), &films(OLD_RADARR)).unwrap();
        assert!(d.path().join(OLD).exists(), "it is still the other package");
        assert_eq!(names(&read(d.path()).unwrap()), ["films", "multimedia"]);
        // A cut between writing the new file and removing the old one.
        fs::write(d.path().join("multimedia.toml"), multimedia().1).unwrap();
        assert_eq!(read(d.path()).unwrap().len(), 2);
        save(d.path(), &multimedia()).unwrap();
        assert!(!d.path().join(OLD).exists());
        assert_eq!(read(d.path()).unwrap().len(), 2);
        assert_eq!(server(d.path()).unwrap().services.len(), 7);
    }

    #[test]
    fn a_package_that_is_taken_out_does_not_come_back() {
        let d = tempfile::tempdir().unwrap();
        let (dir, to) = (d.path().join("package"), d.path().join("out.toml"));
        crate::backup::save_package(&dir, &multimedia().1).unwrap();
        save(&dir, &films(OLD_RADARR)).unwrap();
        fs::write(dir.join("multimedia.toml"), multimedia().1).unwrap();
        take_out(&dir, "multimedia", &to).unwrap();
        assert_eq!(names(&read(&dir).unwrap()), ["films"]);
        assert_eq!(fs::read_to_string(&to).unwrap(), multimedia().1);
        assert!(take_out(&dir, "multimedia", &to).is_err());
        crate::backup::save_package(&dir, &multimedia().1).unwrap();
        take_out(&dir, "multimedia", &to).unwrap();
        assert_eq!(names(&read(&dir).unwrap()), ["films"]);
    }

    #[test]
    fn what_is_not_a_package_is_not_ignored() {
        for (name, text) in [
            ("notes.txt", "x"),
            ("other.toml", &*multimedia().1),
            ("multimedia.toml", "x"),
        ] {
            let d = tempfile::tempdir().unwrap();
            save(d.path(), &films(OLD_RADARR)).unwrap();
            fs::write(d.path().join(name), text).unwrap();
            let said = read(d.path()).unwrap_err();
            assert!(said.contains(name), "{said}");
        }
    }

    #[test]
    fn the_first_package_takes_the_place_of_having_none() {
        let d = tempfile::tempdir().unwrap();
        crate::backup::save_package(d.path(), package::EMPTY).unwrap();
        assert!(server(d.path()).unwrap().services.is_empty());
        let all = with(&read(d.path()).unwrap(), &multimedia()).unwrap();
        assert_eq!(names(&all), ["multimedia"]);
        save(d.path(), &all[0]).unwrap();
        assert_eq!(names(&read(d.path()).unwrap()), ["multimedia"]);
        // And having none never takes the place of a package.
        let all = with(&all, &one(package::EMPTY)).unwrap();
        assert_eq!(names(&all), ["multimedia"]);
    }

    #[test]
    fn a_shared_app_is_there_once() {
        let there = [multimedia()];
        let same = image_of(&there[0].0, "radarr");
        let all = with(&there, &films(&same)).unwrap();
        let whole = together(&all);
        assert_eq!(whole.services.len(), 7);
        assert_eq!(whole.folders.len(), there[0].0.folders.len());
        assert_eq!(whole.connections.len(), there[0].0.connections.len());
        // Again, or instead of itself, it changes nothing.
        assert_eq!(with(&all, &all[0]).unwrap(), all);
    }

    #[test]
    fn a_shared_app_keeps_the_newest_version_and_never_goes_up_by_itself() {
        let there = [multimedia()];
        let now = image_of(&there[0].0, "radarr");
        let all = with(&there, &films(OLD_RADARR)).unwrap();
        assert_eq!(image_of(&all[0].0, "radarr"), now);
        assert!(all[0].1.contains(&now) && !all[0].1.contains(OLD_RADARR));
        let said = with(&[before()], &films(&now)).unwrap_err();
        assert!(said.contains("odiseus update all multimedia"), "{said}");
        // An update is what takes it up.
        let up = keeping(&[films(OLD_RADARR)], &multimedia(), true).unwrap();
        assert_eq!(up, multimedia());
    }

    #[test]
    fn an_update_of_a_shared_app_reaches_the_other_package() {
        let there = [films(OLD_RADARR), before()];
        let new = image_of(&multimedia().0, "radarr");
        let changed = sharing(&there, "multimedia", "radarr", &new).unwrap();
        assert_eq!(changed, [films(&new)]);
        assert!(sharing(&changed, "x", "radarr", &new).unwrap().is_empty());
        let none = sharing(&there, "multimedia", "sonarr", &new).unwrap();
        assert!(none.is_empty());
        // With it, the package that was updated fits again.
        assert_eq!(with(&changed, &multimedia()).unwrap().len(), 2);
    }

    #[test]
    fn removing_the_last_package_leaves_the_server_without_apps() {
        let said = |there: &[One], name| without(there.to_vec(), name).unwrap_err();
        let (_, rest) = without(vec![multimedia()], "multimedia").unwrap();
        assert!(rest.services.is_empty() && rest.folders.is_empty());
        let base = one(package::EMPTY);
        assert!(said(&[base], BASE).contains("not installed"));
        assert!(said(&[multimedia()], "films").contains("not installed. Installed: multimedia"));
        let both = [multimedia(), films(OLD_RADARR)];
        let (gone, rest) = without(both.to_vec(), "films").unwrap();
        assert_eq!((gone, rest), (both[1].0.clone(), both[0].0.clone()));
    }

    #[test]
    fn a_file_left_half_written_is_not_a_package() {
        let d = tempfile::tempdir().unwrap();
        save(d.path(), &multimedia()).unwrap();
        fs::write(d.path().join(".tmpAb1"), "half").unwrap();
        assert_eq!(names(&read(d.path()).unwrap()), ["multimedia"]);
    }

    #[test]
    fn the_same_name_for_another_app_is_refused() {
        let (p, _) = multimedia();
        let text = films(&image_of(&p, "radarr")).1;
        let text = text
            .replace(&image_of(&p, "radarr"), &image_of(&p, "sonarr"))
            .replace("app = \"radarr\"", "app = \"sonarr\"")
            .replace("media.movies", "media.tv")
            .replace("media/movies", "media/tv");
        let said = with(&[multimedia()], &one(&text)).unwrap_err();
        assert!(said.contains("same server"), "{said}");
    }

    #[test]
    fn packages_that_do_not_agree_are_refused() {
        let there = [multimedia()];
        let good = films(&image_of(&there[0].0, "radarr")).1;
        for (from, to, why) in [
            (
                "default = \"torrents\"",
                "default = \"other\"",
                "keeps `downloads`",
            ),
            ("name = \"radarr\"", "name = \"cinema\"", "same server"),
            ("web_port = 7878", "web_port = 7879", "another port"),
        ] {
            assert_eq!(good.matches(from).count(), 1);
            let said = with(&there, &one(&good.replace(from, to))).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }
}
