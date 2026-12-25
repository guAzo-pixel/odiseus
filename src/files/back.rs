//! Deleting, getting back what was deleted, the trash that empties itself, and the search
//! (spec: docs/specs/files-inside.md, R4, R9 and R10).

use super::*;

/// How many days the trash keeps what is deleted (R9). Then it goes away for ever.
pub const DAYS: u64 = 30;
const DAY: u64 = 24 * 3600;
/// 2020. A server never deleted anything before: its clock was wrong, or the app does not know.
const FIRST_DATE: u64 = 1_577_836_800;
/// How many go away for ever each time that the trash is looked at.
const EACH: usize = 10;
/// How many the app is asked for in a search.
const MOST: usize = 500;

/// Something in the trash.
struct Gone {
    id: String,
    name: String,
    /// The folders above it, from the first one down.
    above: Vec<String>,
    folder: bool,
    size: Option<u64>,
    /// When it was deleted, in seconds. None: the app does not say it.
    at: Option<u64>,
}

/// Something that was found: its id, its name, and what the page is told of it.
type Row = (String, String, Value);

/// What the app says of each thing, one by one.
fn each(said: &str) -> impl Iterator<Item = &str> {
    said.split("<d:response>").skip(1)
}

/// What is written between the two marks of `tag`.
fn of(one: &str, tag: &str) -> Option<String> {
    let (_, rest) = one.split_once(&format!("<{tag}>"))?;
    let (text, _) = rest.split_once(&format!("</{tag}>"))?;
    Some(plain(text))
}

/// Without the way in which XML writes some letters.
fn plain(text: &str) -> String {
    let mut parts = text.split('&');
    let mut all = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let letter = part.split_once(';').and_then(|(code, rest)| {
            let letter = match code {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let n = code.strip_prefix('#')?;
                    let n = match n.strip_prefix(['x', 'X']) {
                        Some(n) => u32::from_str_radix(n, 16),
                        None => n.parse(),
                    };
                    char::from_u32(n.ok()?)?
                }
            };
            Some((letter, rest))
        });
        match letter {
            Some((letter, rest)) => {
                all.push(letter);
                all.push_str(rest);
            }
            None => {
                all.push('&');
                all.push_str(part);
            }
        }
    }
    all
}

/// The other way of `in_address`.
fn from_address(path: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = path.bytes();
    while let Some(b) = rest.next() {
        bytes.push(match b {
            b'%' => {
                let two = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&two).ok()?, 16).ok()?
            }
            b => b,
        });
    }
    String::from_utf8(bytes).ok()
}

fn parts(path: &str) -> Vec<String> {
    let parts = path.split('/').filter(|p| !p.is_empty());
    parts.map(str::to_owned).collect()
}

/// The letter without its accent, for who looks for something in a hurry.
fn bare(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    }
}

fn bared(text: &str) -> String {
    let all = text.to_lowercase();
    // An accent can also be written apart, after its letter.
    let all = all.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    all.map(bare).collect()
}

/// How the app is asked for names with `text`. `*` is anything: also what it would not
/// understand, and with `wide`, any letter that can have an accent. What comes is looked at again.
fn wanted(text: &str, wide: bool) -> String {
    let mut all = String::from("*");
    for c in text.to_lowercase().chars() {
        let any = !(c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_'))
            || wide && matches!(bare(c), 'a' | 'e' | 'i' | 'o' | 'u' | 'n' | 'c');
        match any {
            true if all.ends_with('*') => {}
            true => all.push('*'),
            false => all.push(c),
        }
    }
    if !all.ends_with('*') {
        all.push('*');
    }
    all
}

impl Files {
    /// To the trash. Its id stays the same there.
    pub fn delete(&self, app: &App, id: &str) -> Result<(), Trouble> {
        once_kept(KEEPING, || self.delete_now(app, id))
    }

    fn delete_now(&self, app: &App, id: &str) -> Result<(), Trouble> {
        let _turn = self.my_turn();
        let (item, pass) = self.item(app, id)?;
        // The first folder has none above it, by whatever name it is asked for.
        let above = item["parentReference"]["id"].as_str();
        if pass.whole(id)? == pass.top() || above.and_then(|a| pass.short(a)).is_none() {
            return Err(Trouble::None);
        }
        let gone = self.asked(app, |p| {
            let path = format!("/dav/spaces/{}", p.whole(id)?);
            unless_refused(self.request("DELETE", p, &path).timeout(ALL).call())
        });
        match gone {
            Ok(_) => Ok(()),
            // The answer was lost, but it may be done.
            Err(why @ (Trouble::Away | Trouble::Broken(_))) => match self.item(app, id) {
                Err(Trouble::None) => Ok(()),
                _ => Err(why),
            },
            Err(why) => Err(why),
        }
    }

    /// Each thing of the trash, or nothing for one that is not understood.
    fn in_bin(&self, app: &App) -> Result<Vec<Option<Gone>>, Trouble> {
        let (said, _) = self.asked(app, |p| {
            let path = format!("/dav/spaces/trash-bin/{}", p.space);
            let r = self.request("PROPFIND", p, &path).set("Depth", "1");
            unless_refused(r.timeout(ALL).call())
        })?;
        let mut said = said.into_reader();
        let mut text = String::new();
        said.read_to_string(&mut text).map_err(|_| Trouble::Away)?;
        // The trash itself comes too, with nothing in this.
        let place = |one: &&str| of(one, "oc:trashbin-original-location") != Some(String::new());
        let all = each(&text).filter(place);
        let read = |one: &str| {
            let href = of(one, "d:href")?;
            let id = href.trim_end_matches('/').rsplit('/').next();
            let mut above = parts(&of(one, "oc:trashbin-original-location")?);
            let at = of(one, "oc:trashbin-delete-timestamp").and_then(|n| n.parse().ok());
            Some(Gone {
                id: id.filter(|id| is_id(id))?.to_owned(),
                name: above.pop()?,
                above,
                folder: one.contains("<d:collection"),
                size: of(one, "d:getcontentlength").and_then(|n| n.parse().ok()),
                at: at.filter(|at| *at >= FIRST_DATE),
            })
        };
        Ok(all.map(read).collect())
    }

    /// What was deleted, the last one first: id, name, if it is a folder, bytes, when it was
    /// deleted, and the folder where it was.
    pub fn bin(&self, app: &App) -> Result<Value, Trouble> {
        // One that is not understood is not left out in silence: it would look as if it was lost.
        let all: Option<Vec<_>> = self.in_bin(app)?.into_iter().collect();
        let mut all = all.ok_or_else(odd)?;
        all.retain(|one| !is_part(&one.name));
        all.sort_by_key(|one| std::cmp::Reverse(one.at));
        let all = all.iter().map(|one| {
            let above = one.above.join("/");
            json!([one.id, one.name, one.folder, one.size, one.at, above])
        });
        Ok(json!({ "days": DAYS, "all": all.collect::<Vec<_>>() }))
    }

    /// The folders with these names, one inside another. Those that are not there are made.
    /// Says the id of the last one, and how they are called in the end.
    fn way_to(
        &self,
        app: &App,
        above: &[String],
        turn: &MutexGuard<()>,
    ) -> Result<(String, Vec<String>), Trouble> {
        if above.len() > DEEP || above.iter().any(|n| n == "." || n == "..") {
            return Err(Trouble::None);
        }
        let (mut at, mut way) = (TOP.to_owned(), Vec::new());
        for name in above {
            let (id, called, _) = self.make_in(app, (&at, name), true, turn)?;
            at = id;
            way.push(called);
        }
        Ok((at, way))
    }

    /// Out of the trash, to where it was. If something else has its name now, both are kept. Says
    /// its name and the folder where it is.
    pub fn restore(&self, app: &App, id: &str) -> Result<(String, String), Trouble> {
        let turn = self.my_turn();
        let all = self.in_bin(app)?;
        let one = all
            .iter()
            .flatten()
            .find(|one| one.id == id && !is_part(&one.name));
        let one = one.ok_or(Trouble::None)?;
        let (to, way) = self.way_to(app, &one.above, &turn)?;
        let name = self.place(
            app,
            (id, Some(&way)),
            (&to, &one.name),
            (one.folder, None),
            &turn,
        )?;
        Ok((name, to))
    }

    /// Takes away for ever what was deleted more than `DAYS` days ago, and what was half sent.
    /// Says how many. The clock has to be right.
    pub fn clear(&self, app: &App, now: u64) -> Result<usize, Trouble> {
        let (mut count, mut tried, mut failed) = (0, HashSet::new(), None);
        loop {
            // Looked at again each time, in our turn: one that somebody got back and deleted again
            // has the same id, and thirty days more.
            let turn = self.my_turn();
            let all = self.in_bin(app)?;
            let old = |one: &&Gone| {
                let days = if is_part(&one.name) { 1 } else { DAYS };
                // One that does not say when it was deleted stays.
                one.at.is_some_and(|at| at.saturating_add(days * DAY) < now)
            };
            let old = all.iter().flatten().filter(old);
            let old: Vec<_> = old
                .filter(|one| !tried.contains(&one.id))
                .take(EACH)
                .collect();
            if old.is_empty() {
                break;
            }
            for one in old {
                tried.insert(one.id.clone());
                let gone = self.asked(app, |p| {
                    // Without an id at the end it would be all of the trash. `in_bin` looked at it.
                    assert!(is_id(&one.id));
                    let path = format!("/dav/spaces/trash-bin/{}/{}", p.space, one.id);
                    unless_refused(self.request("DELETE", p, &path).timeout(ALL).call())
                });
                match gone {
                    Ok(_) => count += 1,
                    Err(Trouble::None) => {}
                    // It is off: the others would wait for nothing.
                    Err(why @ (Trouble::Away | Trouble::Key)) => return Err(why),
                    Err(why) => failed = Some(why),
                }
            }
            // The lock promises nothing to who waits: now it is for them.
            drop(turn);
            std::thread::sleep(Duration::from_millis(150));
        }
        failed.map_or(Ok(count), Err)
    }

    /// Those with `text` in their name, in all the folders. As in a folder, and then the folder
    /// where each one is: its id and the way to it. `more` if there are too many to say them all.
    pub fn search(&self, app: &App, text: &str) -> Result<Value, Trouble> {
        let text = text.trim();
        let wide = bared(text);
        if wide.is_empty() || text.len() > LONG {
            return Ok(json!({ "all": [], "more": false }));
        }
        let (mut all, mut more) = (Vec::new(), false);
        let mut known = HashSet::new();
        // First as it was written: with many files, the other way finds too much.
        let ways = [wanted(text, false), wanted(text, true)];
        for (n, way) in ways.iter().enumerate() {
            // Nothing to look for but accents and signs.
            if n == 1 && way == &ways[0] {
                continue;
            }
            let (found, count) = self.found(app, way)?;
            more |= count >= MOST;
            for (id, name, one) in found {
                if bared(&name).contains(&wide) && !is_part(&name) && known.insert(id) {
                    all.push(one);
                }
            }
        }
        Ok(json!({ "all": all, "more": more }))
    }

    fn found(&self, app: &App, way: &str) -> Result<(Vec<Row>, usize), Trouble> {
        // `wanted` left nothing that XML or the app would understand as something else.
        let ask = format!(
            "<?xml version=\"1.0\"?><oc:search-files xmlns:d=\"DAV:\" \
            xmlns:oc=\"http://owncloud.org/ns\"><oc:search><oc:pattern>name:\"{way}\"</oc:pattern>\
            <oc:limit>{MOST}</oc:limit></oc:search></oc:search-files>"
        );
        let (said, pass) = self.asked(app, |p| {
            let r = self.request("REPORT", p, &format!("/dav/spaces/{}", p.space));
            let r = r.set("Content-Type", "application/xml");
            unless_refused(r.timeout(ALL).send_string(&ask))
        })?;
        let mut text = String::new();
        let mut from = said.into_reader();
        from.read_to_string(&mut text).map_err(|_| Trouble::Away)?;
        let count = each(&text).count();
        // One that is of another space, as what somebody shares, has no place here.
        let all = each(&text).filter_map(|one| {
            let id = of(one, "oc:fileid")?;
            let above = of(one, "oc:file-parent")?;
            let (id, above) = (pass.short(&id)?, pass.short(&above)?);
            let href = from_address(&of(one, "d:href")?)?;
            let mut path = parts(href.strip_prefix(&format!("/dav/spaces/{}/", pass.space))?);
            let name = path.pop()?;
            let folder = one.contains("<d:collection");
            let opens = opens(&name).filter(|_| !folder).map(|(how, _)| how);
            let size = of(one, "d:getcontentlength").and_then(|n| n.parse::<u64>().ok());
            let changed = of(one, "d:getlastmodified");
            let row = json!([
                id,
                name,
                folder,
                size,
                changed,
                opens,
                above,
                path.join("/")
            ]);
            Some((id.to_owned(), name, row))
        });
        Ok((all.collect(), count))
    }

    /// Takes a file out of a backup to where it was. `path` is as the backup calls it. Says its
    /// name and the folder where it is.
    pub fn bring(
        &self,
        app: &App,
        path: &str,
        size: u64,
        from: impl Read,
    ) -> Result<(String, String), Trouble> {
        let me = self.with_pass(app, |_| Ok("/graph/v1.0/me".into()), |r| r.timeout(ALL))?;
        let me = json_of(Ok(me.0))?["id"].as_str().map(str::to_owned);
        let me = me.filter(|me| is_id(me)).ok_or_else(odd)?;
        // Only those of whoever manages the server (R16).
        let rest = path.strip_prefix(&format!("files/users/{me}/"));
        let mut above = parts(rest.ok_or(Trouble::Kind)?);
        let name = above.pop().ok_or(Trouble::None)?;
        let folder = self.way_to(app, &above, &self.my_turn())?.0;
        let new = New {
            folder: folder.clone(),
            name,
            size,
            sum: None,
            changed: None,
        };
        Ok((self.add(app, &new, from)?.1, folder))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{HOUSE, LETTER, PAGE, SPACE, app, at, own, pass_on};
    use super::*;
    use crate::photos::tests::{Asked, server};

    const NOW: u64 = 1_800_000_000;
    const BAD: &str = "44444444-fd66-4ecb-8715-93f050151a1c";

    fn gone(id: &str, place: &str, days: u64, folder: bool) -> String {
        let what = if folder { "<d:collection/>" } else { "" };
        let end = if folder { "/" } else { "" };
        format!(
            "<d:response><d:href>/dav/spaces/trash-bin/{SPACE}/{id}{end}</d:href>\
            <oc:trashbin-original-location>{place}</oc:trashbin-original-location>\
            <oc:trashbin-delete-timestamp>{}</oc:trashbin-delete-timestamp>\
            <d:resourcetype>{what}</d:resourcetype>\
            <d:getcontentlength>3</d:getcontentlength></d:response>",
            NOW - days * DAY
        )
    }

    /// The app, with these in the trash. "Casa" is a folder and has a letter.
    fn with(bin: Vec<String>) -> (u16, Asked) {
        let (door, _) = app(|_| true);
        let own_bin = format!("/dav/spaces/trash-bin/{SPACE}");
        server(move |ask, who| {
            let (method, path) = ask.split_once(' ').unwrap();
            let said = |status, body: String| (status, "application/xml", body);
            let first = format!("/graph/v1.0/drives/{SPACE}/items/{SPACE}!{}", own());
            match method {
                // The first folder is there, as in the app, and has none above.
                "GET" if path == first => (
                    200,
                    "application/json",
                    json!({"id": format!("{SPACE}!{}", own()), "name": "Admin", "folder": {},
                        "parentReference": {"id": format!("{SPACE}!{HOUSE}")}})
                    .to_string(),
                ),
                "PROPFIND" if path.ends_with("/Nueva") => said(
                    207,
                    format!("<oc:fileid>{SPACE}!{PAGE}</oc:fileid><d:collection/>"),
                ),
                "MKCOL" if path.ends_with("/Nueva") => said(201, String::new()),
                "DELETE" if path.ends_with(BAD) => said(500, String::new()),
                "PROPFIND" if path == own_bin => said(
                    207,
                    format!(
                        "<d:response><d:href>{own_bin}/</d:href><oc:trashbin-original-location></oc:trashbin-original-location></d:response>{}",
                        bin.concat()
                    ),
                ),
                "PROPFIND" if path.ends_with("/Casa") => said(
                    207,
                    format!("<oc:fileid>{SPACE}!{HOUSE}</oc:fileid><d:collection/>"),
                ),
                "MKCOL" if path.ends_with("/Casa") => said(405, String::new()),
                "MOVE" if path.ends_with("/Carta.pdf F") => said(412, String::new()),
                "MOVE" => said(201, String::new()),
                "DELETE" if path.starts_with("/dav/") => said(204, String::new()),
                _ => pass_on(door, method, path, who),
            }
        })
    }

    fn did(asked: &Asked, what: &str) -> Vec<String> {
        let all = asked.lock().unwrap();
        all.iter()
            .filter(|a| a.starts_with(what))
            .cloned()
            .collect()
    }

    #[test]
    fn deleting_goes_to_the_trash_and_never_takes_the_first_folder() {
        let (port, asked) = with(vec![]);
        let (files, app) = (Files::default(), at(port));
        files.delete(&app, LETTER).unwrap();
        for id in [
            TOP,
            own(),
            "",
            "../x",
            "00000000-0000-4000-8000-000000000000",
        ] {
            assert_eq!(files.delete(&app, id), Err(Trouble::None), "{id}");
        }
        let all = did(&asked, "DELETE /dav/");
        assert_eq!(all.len(), 1, "{all:?}");
        assert!(all[0].starts_with(&format!("DELETE /dav/spaces/{SPACE}!{LETTER} ")));
    }

    #[test]
    fn the_trash_says_what_was_deleted_and_where_it_was() {
        let part = format!("Casa/.odiseus-{}.part", "a".repeat(32));
        let (port, _) = with(vec![
            gone(LETTER, "Casa/A&amp;B &#34;x&#34;.pdf", 5, false),
            gone(PAGE, &part, 1, false),
            gone(HOUSE, "Viejo", 2, true),
        ]);
        let all = Files::default().bin(&at(port)).unwrap();
        assert_eq!(
            all,
            json!({ "days": 30, "all": [
                [HOUSE, "Viejo", true, 3, NOW - 2 * DAY, ""],
                [LETTER, "A&B \"x\".pdf", false, 3, NOW - 5 * DAY, "Casa"],
            ]})
        );
    }

    #[test]
    fn what_comes_back_goes_where_it_was_and_replaces_nothing() {
        let (port, asked) = with(vec![gone(LETTER, "Casa/Carta.pdf", 5, false)]);
        let (files, app) = (Files::default(), at(port));
        let back = files.restore(&app, LETTER).unwrap();
        assert_eq!(back, ("Carta (2).pdf".into(), HOUSE.into()));
        let moves = did(&asked, "MOVE ");
        assert_eq!(moves.len(), 2, "{moves:?}");
        let from = format!("MOVE /dav/spaces/trash-bin/{SPACE}/{LETTER} -> ");
        assert!(moves.iter().all(|m| m.starts_with(&from)), "{moves:?}");
        assert!(moves[1].contains(&format!("{SPACE}/Casa/Carta%20%282%29.pdf F")));
        assert_eq!(files.restore(&app, PAGE), Err(Trouble::None));
    }

    #[test]
    fn what_comes_back_makes_its_folder_again() {
        let (port, asked) = with(vec![gone(LETTER, "Nueva/a.txt", 5, false)]);
        let back = Files::default().restore(&at(port), LETTER).unwrap();
        assert_eq!(back, ("a.txt".into(), PAGE.into()));
        assert_eq!(did(&asked, "MKCOL ").len(), 1);
        assert!(did(&asked, "MOVE ")[0].contains(&format!("{SPACE}/Nueva/a.txt F")));
    }

    #[test]
    fn the_trash_keeps_thirty_days() {
        let id = |n: u32| format!("{n:08}-fd66-4ecb-8715-93f050151a1c");
        let unknown = gone(&id(1), "x", 90, false).replace("delete-timestamp", "other");
        let zero = gone(&id(2), "x", NOW / DAY, false);
        let part = |n: char| format!(".odiseus-{}.part", n.to_string().repeat(32));
        let (port, asked) = with(vec![
            gone(BAD, "z", 40, false),
            gone(LETTER, "a", 31, false),
            gone(PAGE, "b", 29, false),
            gone(&id(3), &part('a'), 2, false),
            gone(&id(4), &part('b'), 0, false),
            unknown,
            zero,
            "<d:response>what is this</d:response>".into(),
        ]);
        let files = Files::default();
        // One that does not go away does not stop the others.
        assert!(matches!(
            files.clear(&at(port), NOW),
            Err(Trouble::Broken(_))
        ));
        let all = did(&asked, "DELETE /dav/");
        let ids: Vec<_> = all
            .iter()
            .filter_map(|a| a.split(' ').nth(1)?.rsplit('/').next())
            .collect();
        assert_eq!(ids, [BAD, LETTER, &id(3)]);
        // A clock that went back deletes nothing.
        assert_eq!(files.clear(&at(port), 1000), Ok(0));
        assert_eq!(did(&asked, "DELETE /dav/").len(), 3);
        // The page says that it does not understand one.
        assert!(files.bin(&at(port)).is_err());
    }

    #[test]
    fn what_was_deleted_again_has_thirty_days_more() {
        let id = |n: usize| format!("{n:08}-fd66-4ecb-8715-93f050151a1c");
        let (door, _) = app(|_| true);
        let mut looks = 0;
        let (port, asked) = server(move |ask, who| {
            let (method, path) = ask.split_once(' ').unwrap();
            match method {
                "PROPFIND" => {
                    looks += 1;
                    let days = |n| if looks > 1 && n == EACH { 0 } else { 31 };
                    let first = if looks > 1 { EACH } else { 0 };
                    let all = (first..=EACH).map(|n| gone(&id(n), "a", days(n), false));
                    (207, "application/xml", all.collect())
                }
                "DELETE" if path.starts_with("/dav/") => (204, "text/plain", String::new()),
                _ => pass_on(door, method, path, who),
            }
        });
        assert_eq!(Files::default().clear(&at(port), NOW), Ok(EACH));
        let all = did(&asked, "DELETE /dav/");
        assert!(!all.iter().any(|a| a.contains(&id(EACH))), "{all:?}");
    }

    #[test]
    fn a_name_is_found_with_and_without_its_accents() {
        assert_eq!(wanted("Año \"x\" 1", false), "*año *x* 1*");
        assert_eq!(wanted("musica", true), "*m*s*");
        assert_eq!(wanted("<b>&", false), "*b*");
        assert_eq!(bared("MÚSICA n\u{303}"), "musica n");
        assert_eq!(plain("a &amp; b &#x41;&#34; & c"), "a & b A\" & c");
        assert_eq!(from_address("a%20%C3%B1").as_deref(), Some("a ñ"));

        let (door, _) = app(|_| true);
        let (port, asked) = server(move |ask, who| {
            let (method, path) = ask.split_once(' ').unwrap();
            let one = |id: &str, name: &str, space: &str| {
                format!(
                    "<d:response><d:href>/dav/spaces/{space}/Casa/{}</d:href>\
                    <oc:fileid>{space}!{id}</oc:fileid>\
                    <oc:file-parent>{space}!{HOUSE}</oc:file-parent>\
                    <d:getcontentlength>2</d:getcontentlength></d:response>",
                    in_address(name)
                )
            };
            match method {
                "REPORT" => {
                    let all = [
                        one(LETTER, "Música.pdf", SPACE),
                        one(PAGE, "mesas.pdf", SPACE),
                        one(PAGE, "musica.pdf", &SPACE.replace('0', "1")),
                    ];
                    (207, "application/xml", all.concat())
                }
                _ => pass_on(door, method, path, who),
            }
        });
        let files = Files::default();
        let found = files.search(&at(port), "musica").unwrap();
        let one = json!([LETTER, "Música.pdf", false, 2, null, "pdf", HOUSE, "Casa"]);
        assert_eq!(found, json!({ "all": [one], "more": false }));
        assert_eq!(did(&asked, "REPORT ").len(), 2);
        assert_eq!(files.search(&at(port), "  ").unwrap()["all"], json!([]));
    }

    #[test]
    fn a_backup_gives_back_only_the_files_of_this_space() {
        let (port, _) = with(vec![]);
        let files = Files::default();
        let bring = |path: &str| files.bring(&at(port), path, 1, &b"x"[..]);
        for bad in ["files/users/other/a.txt", "photos/library/x/a.jpg"] {
            assert_eq!(bring(bad), Err(Trouble::Kind), "{bad}");
        }
        let up = format!("files/users/{PAGE}/../a.txt");
        assert_eq!(bring(&up), Err(Trouble::None));
    }
}
