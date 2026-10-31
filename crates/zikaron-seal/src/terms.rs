//! A grant's issuance record and its terms document, kept in a home's kits room (sealed as `Doc::TermsRecord`,
//! `Doc::TermsDoc`): the record's form and where both lie are named here, so the desktop that writes them and
//! the command line that reads them from a home (a record package exported with the credential carries the
//! terms of its grants, as the desktop's does) read them alike.

use crate::envelope::KITS_DIR;
use crate::names::{Logical, NameKey};
use zikaron::json::Value;

/// A terms record's file name is `<prefix><keyed name><suffix>`.
pub const RECORD_PREFIX: &str = "grant-";
pub const RECORD_SUFFIX: &str = ".json";

/// A grant's issuance record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub grant: String,
    pub terms: String,
    pub exclusive: bool,
    /// The document's relative path in `kits` (also its path under a record bundle's `files/`); `None` when
    /// no document was given.
    pub doc: Option<String>,
    /// The document's file name as the person picked it (before transliteration). `None` when no document
    /// was given, and for records written by older versions without this field.
    pub name: Option<String>,
}

impl Record {
    /// The name inside the kit (the last path segment of `doc`, transliterated).
    pub fn doc_name(&self) -> Option<&str> {
        self.doc.as_deref().and_then(|d| d.rsplit('/').next())
    }

    /// The name shown for the attached document: the original file name when recorded, otherwise the name
    /// inside the kit (older records without the original name). Decided only here.
    pub fn shown_name(&self) -> Option<&str> {
        self.doc.as_ref()?;
        self.name.as_deref().or_else(|| self.doc_name())
    }
}

/// Where a grant's issuance record lies under its home, its name keyed by the names key.
pub fn record_rel(nk: &NameKey, grant: &str) -> String {
    format!("{KITS_DIR}/{}/{RECORD_PREFIX}{}{RECORD_SUFFIX}", zikaron_glue::grantfile::TERMS_ROOM, nk.name(Logical::TermsRecord(grant)))
}

/// Where a terms document lies under its home: one file per digest, both names keyed by the names key.
pub fn doc_rel_on_disk(nk: &NameKey, terms: &str) -> String {
    format!("{KITS_DIR}/{}/{}/{}", zikaron_glue::grantfile::TERMS_ROOM, nk.name(Logical::TermsDir(terms)), nk.name(Logical::TermsDoc(terms)))
}

pub fn record_bytes(r: &Record) -> Vec<u8> {
    let mut m: Vec<(String, Value)> = vec![
        ("exclusive".to_string(), Value::Bool(r.exclusive)),
        ("grant".to_string(), Value::Str(r.grant.clone())),
        ("terms".to_string(), Value::Str(r.terms.clone())),
    ];
    if let Some(d) = &r.doc {
        m.push(("doc".to_string(), Value::Str(d.clone())));
    }
    if let Some(n) = &r.name {
        m.push(("name".to_string(), Value::Str(n.clone())));
    }
    m.sort_by(|a, b| a.0.cmp(&b.0));
    zikaron::json::canon_bytes(&Value::Obj(m))
}

pub fn record_of(bytes: &[u8]) -> Option<Record> {
    let v = zikaron::json::parse(bytes).ok()?;
    let s = |k: &str| match v.member(k) {
        Some(Value::Str(x)) => Some(x.clone()),
        _ => None,
    };
    Some(Record {
        grant: s("grant")?,
        terms: s("terms")?,
        exclusive: matches!(v.member("exclusive"), Some(Value::Bool(true))),
        doc: s("doc").filter(|d| zikaron_kit::kitdir::is_kit_path(d)),
        name: s("name").filter(|n| !n.is_empty() && !n.contains('/')),
    })
}


// ───────────────────────── issuing a grant ─────────────────────────

/// A grant of this ledger as the double-sale gate reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: String,
    pub work: String,
    pub window: Option<(u64, u64)>,
    /// A revocation in this ledger names it (law §6.4: only the issuing ledger revokes).
    pub revoked: bool,
    /// Its issuance record says exclusive.
    pub exclusive: bool,
}

/// A grant's window (law §6.3): `window.from` and `window.to`, both ints; anything else is none.
pub fn window_of(body: &Value) -> Option<(u64, u64)> {
    let w = body.member("window")?;
    match (w.member("from"), w.member("to")) {
        (Some(Value::Int(a)), Some(Value::Int(b))) => Some((*a, *b)),
        _ => None,
    }
}

/// Whether two windows overlap. A side without a window counts as "forever" (law §6.3: what a grant without a window
/// means is up to the terms), so it overlaps anything.
pub fn overlaps(a: Option<(u64, u64)>, b: Option<(u64, u64)>) -> bool {
    match (a, b) {
        (Some((a0, a1)), Some((b0, b1))) => a0 <= b1 && b0 <= a1,
        _ => true,
    }
}

/// The grants of `entries` (one ledger, both segments), each with whether it is revoked here and whether its issuance
/// record among `records` says exclusive (a grant without one is not).
pub fn held_of(entries: &[zikaron_glue::book::Entry], records: &[Record]) -> Vec<Held> {
    use zikaron_glue::book::Kind;
    let text = |e: &zikaron_glue::book::Entry, k: &str| e.body.member(k).and_then(Value::as_str).map(str::to_string);
    let revoked: Vec<String> = entries.iter().filter(|e| e.kind == Kind::Revocation).filter_map(|e| text(e, "grant")).collect();
    entries
        .iter()
        .filter(|e| e.kind == Kind::Grant)
        .map(|e| {
            let id = e.id_hex();
            Held {
                work: text(e, "work").unwrap_or_default(),
                window: window_of(&e.body),
                revoked: revoked.iter().any(|r| r.eq_ignore_ascii_case(&id)),
                exclusive: records.iter().any(|r| r.grant.eq_ignore_ascii_case(&id) && r.exclusive),
                id,
            }
        })
        .collect()
}

/// The double-sale gate: the ids of the grants a new grant of `work` over `window` clashes with, those not revoked
/// whose issuance record says exclusive, of the same work, whose windows overlap. The author's own note of
/// exclusivity at issuance, not a rule of the law (law §6.3: two grants say nothing about each other); terms are a
/// hash, and exclusivity cannot be read from them.
pub fn clashes(held: &[Held], work: &str, window: Option<(u64, u64)>) -> Vec<String> {
    let w = work.trim();
    held.iter().filter(|h| !h.revoked && h.exclusive && h.work.eq_ignore_ascii_case(w) && overlaps(h.window, window)).map(|h| h.id.clone()).collect()
}

/// Why a grant is not signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Withheld {
    /// Every record of the work in this ledger is deleted (`zikaron_glue::retraction::work_deleted`).
    Deleted,
    /// It clashes with these exclusive grants ([`clashes`]).
    Clash(Vec<String>),
}

impl Withheld {
    pub fn token(&self) -> &'static str {
        match self {
            Withheld::Deleted => "E_GRANT_WORK_DELETED",
            Withheld::Clash(_) => "E_GRANT_EXCLUSIVE_CLASH",
        }
    }
}

/// Whether this ledger may issue a grant of `work` over `window` now, the one gate every road that writes a grant
/// asks: the work not deleted here, then no clash with an exclusive grant ([`clashes`]). `pile` is the ledger's byte
/// strings, read as the one reading lists them (both segments, `zikaron_glue::book::read`); a pile naming no single
/// root is not asked here (the write is refused at its tip). `records` are the issuance records the home keeps (a
/// plain ledger folder keeps none, and only the deleted work is asked of it).
pub fn may_grant(pile: &[Vec<u8>], records: &[Record], work: &str, window: Option<(u64, u64)>) -> Result<(), Withheld> {
    let Ok(read) = zikaron_glue::book::read(pile, &zikaron_glue::book::empty_fragment()) else { return Ok(()) };
    let w = work.trim();
    let histories: Vec<String> = read.entries.iter().filter(|e| zikaron_glue::recordcheck::work_of(e.kind, &e.body).is_some_and(|x| x.eq_ignore_ascii_case(w))).map(|e| e.id_hex()).collect();
    if zikaron_glue::retraction::work_deleted(&zikaron_glue::retraction::lines_of(&read.entries), &histories) {
        return Err(Withheld::Deleted);
    }
    match clashes(&held_of(&read.entries, records), w, window) {
        c if c.is_empty() => Ok(()),
        c => Err(Withheld::Clash(c)),
    }
}

// ───────────────────────── a grant package from a home ─────────────────────────

/// What a grant package carries from the home it is exported from, both ends' one assembly (`zikaron.kit/2` §5): the
/// chain to the root and the issuer's ledger (`ledger`, the home's own pile `mine` naming the root), the grant code,
/// each hop's terms document the home keeps (`terms_of`, by the hop's id), the network the home anchors on
/// (`anchoredOn`, from `ground`), the anchors of its last self-audit (`last`), and its publish address. The original is
/// the caller's to add.
pub fn package_parts<E>(
    chain: &[Vec<u8>],
    ledger: &[Vec<u8>],
    mine: &[Vec<u8>],
    code: String,
    mut terms_of: impl FnMut(&str) -> Result<Option<(String, Vec<u8>)>, E>,
    ground: &crate::ground::Ground,
    last: Option<&crate::lastaudit::Anchored>,
) -> Result<zikaron_glue::grantfile::Parts, E> {
    let mut terms = Vec::new();
    for h in chain {
        if let Some(d) = terms_of(&zikaron::hexfmt::encode(&zikaron_glue::book::entry_id(h)))? {
            terms.push(d);
        }
    }
    Ok(zikaron_glue::grantfile::Parts {
        root: zikaron_glue::grantfile::first_root(chain, mine),
        code,
        hops: chain.to_vec(),
        ledger: ledger.to_vec(),
        terms,
        publish: ground.publish.clone(),
        anchored_on: match (ground.chain_id, ground.registry) {
            (Some(chain_id), Some(r)) => Some(zikaron_glue::anchoredon::AnchoredOn { chain_id, from_block: ground.from_block, registry: zikaron::hexfmt::encode(&r) }),
            _ => None,
        },
        anchors: last.map(|a| a.rows.iter().map(|(entry_id, (chain_id, tx))| zikaron_glue::pack::Anchor { entry_id: entry_id.clone(), chain_id: *chain_id, tx: tx.clone() }).collect()).unwrap_or_default(),
        ..Default::default()
    })
}
