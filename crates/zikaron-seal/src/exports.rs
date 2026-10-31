//! The plain exports this machine wrote, and clearing them: one judgement for the desktop's "clear plain exports"
//! and the command line's `clean`.
//!
//! Plain record packages are listed in the kits index (the machine directory's `kits/index.json`, read by the
//! family's other apps as record packages); every other plain export the desktop writes, a grant package not sealed
//! to its grantee and a ledger mirror, is listed in its own sealed list (`kits/exports.json`, `Doc::Exports`), one
//! row each with the digest of what was written. A clean-up ([`plan`], [`remove`]) removes exactly what the two lists
//! name and is still as it was written: a record package whose manifest is still the one exported and whose bytes
//! still pass the law it names, any other export whose bytes (a folder's every file) digest as they did. What
//! changed or is not where it was written stays, each named with why. Nothing outside the two lists is looked at; a
//! package sealed to one key is not among them; a package's copy at a publish address is not touched, only this
//! machine's. Exports written before the list began are not in it and stay.

use std::path::Path;
use zikaron::json::Value;

/// The machine directory's kits room, where the list and the kits index lie.
pub const DIR: &str = "kits";
/// The list's file, in the kits room.
pub const FILE: &str = "exports.json";
/// The kits index's file, in the kits room (its shape is the desktop's `kitsindex`).
pub const INDEX: &str = "index.json";

/// What an export is. Closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A plain record package (listed in the kits index).
    Kit,
    /// A grant package not sealed to its grantee.
    GrantPackage,
    /// A ledger mirror.
    Mirror,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Kit, Kind::GrantPackage, Kind::Mirror];

    /// The kind's word, as the list and the command line's answer spell it.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Kit => "kit",
            Kind::GrantPackage => "grant",
            Kind::Mirror => "mirror",
        }
    }

    pub fn of(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word() == word)
    }
}

/// One row of the list: what, where, the digest of what was written, when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub path: String,
    pub digest: String,
    pub at: u64,
}

/// The list's plain bytes read; anything but its shape is refused (words), never read as empty.
pub fn parse(plain: &[u8]) -> Result<Vec<Row>, String> {
    let v = zikaron::json::parse(plain).map_err(|t| format!("{t:?}"))?;
    let Some(Value::Arr(rows)) = v.member("exports") else { return Err("exports".to_string()) };
    rows.iter()
        .map(|r| {
            let text = |k: &str| r.member(k).and_then(Value::as_str).map(str::to_string).ok_or_else(|| k.to_string());
            let kind = Kind::of(&text("kind")?).ok_or_else(|| "kind".to_string())?;
            let at = match r.member("at") {
                Some(Value::Int(n)) => *n,
                _ => return Err("at".to_string()),
            };
            Ok(Row { kind, path: text("path")?, digest: text("digest")?, at })
        })
        .collect()
}

/// The list's plain bytes (canonical JSON).
pub fn render(rows: &[Row]) -> Vec<u8> {
    let arr = rows
        .iter()
        .map(|r| {
            Value::Obj(vec![
                ("at".to_string(), Value::Int(r.at)),
                ("digest".to_string(), Value::Str(r.digest.clone())),
                ("kind".to_string(), Value::Str(r.kind.word().to_string())),
                ("path".to_string(), Value::Str(r.path.clone())),
            ])
        })
        .collect();
    zikaron::json::canon_bytes(&Value::Obj(vec![("exports".to_string(), Value::Arr(arr))]))
}

/// The digest of what is at `path`: a file's sha256; a folder's, the sha256 of its listing (each regular file's path
/// in it and its sha256, in path order, `zikaron_glue::recording::dir_content`). A link or anything that is neither
/// file nor folder anywhere in it gives none: it is not what was written.
pub fn digest_of(path: &Path) -> Option<String> {
    let md = std::fs::symlink_metadata(path).ok()?;
    if md.is_file() {
        return std::fs::read(path).ok().map(|b| zikaron::hexfmt::encode(&zikaron::cryptox::sha256(&b)));
    }
    if !md.is_dir() {
        return None;
    }
    let (rows, skipped) = zikaron_glue::recording::dir_rows(path).ok()?;
    if skipped > 0 {
        return None;
    }
    Some(zikaron::hexfmt::encode(&zikaron_glue::recording::dir_content(&rows).0))
}

/// The list with a plain export just written at `path` (its place as stored) added, its digest read off what lies
/// there now ([`digest_of`]) and the row at the same place replaced: the one rule both ends list by. `None` when
/// nothing digestible lies there (it is not what was written).
pub fn listed(rows: &[Row], kind: Kind, path: &Path, at: u64) -> Option<Vec<Row>> {
    let digest = digest_of(path)?;
    let place = path.display().to_string();
    let mut out: Vec<Row> = rows.iter().filter(|r| r.path != place).cloned().collect();
    out.push(Row { kind, path: place, digest, at });
    Some(out)
}

/// The kits index's bytes as they stand in the kits room of `machine` (none written: `None`). One there that does not
/// read (no permission, a placeholder of a synced folder) is refused by name, never read as no index: a clean-up over
/// it would plan nothing and answer that all is clear.
pub fn index_at(machine: &Path) -> Result<Option<Vec<u8>>, crate::Trouble> {
    let p = machine.join(DIR).join(INDEX);
    match std::fs::read(&p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(crate::Trouble::io(&e, &p.display().to_string())),
    }
}

/// What a clean-up reads of one kits-index row: the package's id, where it was written, the address it was given to
/// publish at, and whether it is sealed to one key (its one-time key cell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub path: String,
    pub link: Option<String>,
    pub sealed: bool,
}

/// The kits index's rows as a clean-up reads them (the index's own shape is the desktop's `kitsindex`). An index that
/// is not JSON, or holds no `kits` list, is refused by name as the list of plain exports is (its place and what did
/// not read), never read as one listing nothing: a clean-up over it would leave its packages unnamed and answer that
/// all is clear.
pub fn index_rows(index: &[u8]) -> Result<Vec<Listed>, crate::Trouble> {
    let shape = |what: &str| crate::Trouble::new(crate::trouble::Code::SettingsShape, format!("{DIR}/{INDEX}: {what}"));
    let v = zikaron::json::parse(index).map_err(|t| shape(&format!("{t:?}")))?;
    let Some(Value::Arr(rows)) = v.member("kits") else { return Err(shape("kits")) };
    Ok(rows
        .iter()
        .filter_map(|r| {
            let text = |k: &str| r.member(k).and_then(Value::as_str).map(str::to_string);
            Some(Listed { id: text("id")?, path: text("path")?, link: text("link"), sealed: r.member("oneTimeKey").is_some() })
        })
        .collect())
}

/// The kits index's bytes without the rows at `removed` (every other row and member as it was; canonical JSON).
pub fn index_without(index: &[u8], removed: &[String]) -> Option<Vec<u8>> {
    let Value::Obj(mut members) = zikaron::json::parse(index).ok()? else { return None };
    for (k, v) in members.iter_mut() {
        if k == "kits" {
            if let Value::Arr(rows) = v {
                rows.retain(|r| !r.member("path").and_then(Value::as_str).is_some_and(|p| removed.iter().any(|x| x == p)));
            }
        }
    }
    Some(zikaron::json::canon_bytes(&Value::Obj(members)))
}

/// One export a clean-up names: what, where, and the address a record package was given to publish at (its copy
/// there is never touched).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub path: String,
    pub link: Option<String>,
}

/// Why an export stays. Closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its bytes are not the ones written (or it is no longer a package that passes).
    Changed,
    /// Nothing is at the place it was written (moved, or removed by hand).
    Missing,
    /// Removing it failed: the system's words.
    Unremoved(String),
}

impl Why {
    /// The reason's word, as the command line's answer spells it.
    pub fn word(&self) -> &'static str {
        match self {
            Why::Changed => "changed",
            Why::Missing => "missing",
            Why::Unremoved(_) => "unremoved",
        }
    }
}

/// What a clean-up removes (or would) and keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub remove: Vec<Item>,
    pub keep: Vec<(Item, Why)>,
}

/// The id of the record package at `path` as its manifest names it, when its bytes pass the law it names (a folder,
/// or one file read out first); `None` otherwise.
fn kit_id_at(path: &Path) -> Option<String> {
    if zikaron_glue::container::is_container_at(path) {
        let out = zikaron_glue::read::unpack(path).ok()?;
        return zikaron_glue::book::kit_verdict(&out.dir).ok();
    }
    if path.is_dir() {
        return zikaron_glue::book::kit_verdict(path).ok();
    }
    None
}

/// What a clean-up would do now: every plain record package the kits index lists (`index`) and every export the
/// list names (`list`), each judged as it stands on disk.
pub fn plan(index: &[Listed], list: &[Row]) -> Plan {
    let mut p = Plan::default();
    for r in index.iter().filter(|r| !r.sealed) {
        let item = Item { kind: Kind::Kit, path: r.path.clone(), link: r.link.clone() };
        let at = Path::new(&r.path);
        if std::fs::symlink_metadata(at).is_err() {
            p.keep.push((item, Why::Missing));
        } else if kit_id_at(at).is_some_and(|id| id.eq_ignore_ascii_case(&r.id)) {
            p.remove.push(item);
        } else {
            p.keep.push((item, Why::Changed));
        }
    }
    for r in list {
        let item = Item { kind: r.kind, path: r.path.clone(), link: None };
        let at = Path::new(&r.path);
        if std::fs::symlink_metadata(at).is_err() {
            p.keep.push((item, Why::Missing));
        } else if digest_of(at).is_some_and(|d| d.eq_ignore_ascii_case(&r.digest)) {
            p.remove.push(item);
        } else {
            p.keep.push((item, Why::Changed));
        }
    }
    p
}

/// Carry a plan out: each export it would remove removed (a file, or a folder whole); one that fails to go is kept,
/// with the system's words. The two lists are the caller's to rewrite without what went ([`Plan::removed_paths`]).
pub fn remove(p: Plan) -> Plan {
    let mut done = Plan { remove: Vec::new(), keep: p.keep };
    for item in p.remove {
        let at = Path::new(&item.path);
        let gone = if at.is_dir() { std::fs::remove_dir_all(at) } else { std::fs::remove_file(at) };
        match gone {
            Ok(()) => done.remove.push(item),
            Err(e) => done.keep.push((item, Why::Unremoved(e.to_string()))),
        }
    }
    done
}

impl Plan {
    /// The places removed.
    pub fn removed_paths(&self) -> Vec<String> {
        self.remove.iter().map(|i| i.path.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kits index read for a clean-up: rows as listed; one that is not JSON, or holds no `kits` list, refused by
    /// name with its place. Guards: whoever trusts a clean-up to name every plain package (#152).
    #[test]
    fn an_index_that_does_not_read_is_refused_by_name() {
        let good = br#"{"kits":[{"id":"0x01","path":"/p/a.zkit"},{"id":"0x02","path":"/p/b.zkit","link":"https://x/b","oneTimeKey":"k"}]}"#;
        let rows = index_rows(good).expect("reads");
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[1].path.as_str(), rows[1].link.as_deref(), rows[1].sealed), ("/p/b.zkit", Some("https://x/b"), true));
        for (bad, what) in [(&b"not a list"[..], "not JSON"), (&br#"{"exports":[]}"#[..], "no kits list")] {
            let t = index_rows(bad).err().unwrap_or_else(|| panic!("{what}: read as rows"));
            assert_eq!(t.code, crate::trouble::Code::SettingsShape, "{what}");
            assert!(t.tail.starts_with(&format!("{DIR}/{INDEX}: ")), "{what}: {}", t.tail);
        }
    }
}
