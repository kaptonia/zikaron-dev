//! The one reading of a ledger: the desktop and the command line read every ledger here, their own and anyone
//! else's, and nowhere else.
//!
//! A ledger is one list of entries under one root. Since `zikaron/2` (law §12.6) a ledger may hold two segments:
//! the `zikaron/1` entries up to the closing succession (read by the frozen `zikaron/1` core) and the
//! `zikaron/2` entries from the genesis that continues it (read by the `zikaron/2` core). Nothing here decides a
//! label, a finding or an anchor: [`read`] hands the pile and the anchor records to the `zikaron/2` core's audit,
//! which embeds the `zikaron/1` core for the old segment, and lays its answer out as one list.
//!
//! - [`check`]: one byte string under the law its `spec` names (the two cores' own entry checks).
//! - [`root_of`]: the root a pile names (the author of a `zikaron/1` genesis, or the root a `zikaron/2` genesis
//!   continues, or that genesis's author).
//! - [`read`]: the ledger of a pile under a scan's records, in one of four forms ([`Form`]).
//! - [`seal`]: a new entry under either law, signed by the caller's signer and passed through that law's check.
//!
//! Where the anchor set holds no record of the closing succession (offline, or a scan that has not reached it)
//! the law reads the ledger as not continued and lists the old entries as `MALFORMED`; this reading then shows
//! the old segment as `zikaron/1` reads it, marked [`Form::Pending`], and changes to [`Form::Continued`] as soon
//! as a scan reaches that record.

use std::collections::{BTreeMap, BTreeSet};
use zikaron::hexfmt;
use zikaron::json::{self, Value};
use zikaron::tokens::Token;
use zikaron::v2::tokens::Label;

pub use crate::recordcheck::FirstAnchor;

/// The two ledger laws an entry can be written under.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Law {
    /// `zikaron/1`: the old segment of a continued ledger, or a ledger not yet moved.
    One,
    /// `zikaron/2`: every entry this program writes.
    Two,
}

impl Law {
    /// The spec literal (law §4.1), from each core's own table.
    pub fn spec(self) -> &'static str {
        match self {
            Law::One => zikaron::tokens::SPEC,
            Law::Two => zikaron::v2::tokens::SPEC,
        }
    }

    /// The signing domain of an entry (each law's §5).
    pub fn domain(self) -> &'static str {
        match self {
            Law::One => zikaron::tokens::Domain::Entry.as_str(),
            Law::Two => zikaron::v2::tokens::Domain::Entry.as_str(),
        }
    }
}

/// An entry's type as both laws' tables read it. `Adoption` exists only in `zikaron/1`; `Migration` and
/// `Retraction` only as `zikaron/2` types, except that a `zikaron/1` entry of the open type `retraction` (the
/// convention this program wrote before `zikaron/2` named the type) reads as a retraction too.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Genesis,
    History,
    Grant,
    Revocation,
    Succession,
    Migration,
    Annotation,
    Retraction,
    Adoption,
    Other,
}

impl Kind {
    /// The type literal as both laws spell it (`Other` has none).
    pub fn as_str(self) -> &'static str {
        // The names both laws share are the core's own (`zikaron::tokens::EntryType`); the retraction's is the one
        // this crate keeps (`retraction::ENTRY_TYPE`).
        use zikaron::tokens::EntryType as T;
        match self {
            Kind::Genesis => T::Genesis.as_str(),
            Kind::History => T::History.as_str(),
            Kind::Grant => T::Grant.as_str(),
            Kind::Revocation => T::Revocation.as_str(),
            Kind::Succession => T::Succession.as_str(),
            Kind::Migration => "migration",
            Kind::Annotation => T::Annotation.as_str(),
            Kind::Retraction => crate::retraction::ENTRY_TYPE,
            Kind::Adoption => T::Adoption.as_str(),
            Kind::Other => "",
        }
    }

    /// The kind a type literal names in `zikaron/2` (an unlisted literal is `Other`).
    pub fn of_literal(t: &str) -> Kind {
        Kind::of_v2(zikaron::v2::tokens::EntryType::of(t))
    }

    fn of_v1(e: &zikaron::entry::Entry) -> Kind {
        use zikaron::tokens::EntryType as T;
        match e.kind {
            T::Genesis => Kind::Genesis,
            T::History => Kind::History,
            T::Grant => Kind::Grant,
            T::Revocation => Kind::Revocation,
            T::Adoption => Kind::Adoption,
            T::Succession => Kind::Succession,
            T::Annotation => Kind::Annotation,
            T::Other if e.entry_type == Kind::Retraction.as_str() => Kind::Retraction,
            T::Other => Kind::Other,
        }
    }

    fn of_v2(t: zikaron::v2::tokens::EntryType) -> Kind {
        use zikaron::v2::tokens::EntryType as T;
        match t {
            T::Genesis => Kind::Genesis,
            T::History => Kind::History,
            T::Grant => Kind::Grant,
            T::Revocation => Kind::Revocation,
            T::Succession => Kind::Succession,
            T::Migration => Kind::Migration,
            T::Annotation => Kind::Annotation,
            T::Retraction => Kind::Retraction,
            T::Other => Kind::Other,
        }
    }

    /// Whether an entry of this kind may be named by a new entry (a grant's `history`, a revocation's `grant`,
    /// a retraction's or annotation's `subject`). A `zikaron/1` adoption is shown and never named (it is read
    /// by no law this program writes under).
    pub fn may_be_named(self) -> bool {
        self != Kind::Adoption
    }

    /// Whether an entry of this kind goes on chain in a batch of its own (law §5.7): a succession (of either law,
    /// the `zikaron/1` closing succession among them) or a migration, which every entry before it precedes in block
    /// time and every entry after it follows.
    pub fn goes_alone(self) -> bool {
        matches!(self, Kind::Succession | Kind::Migration)
    }
}

/// A byte string that passed the entry check of the law its `spec` names.
#[derive(Clone, Debug)]
pub struct Entry {
    pub law: Law,
    pub bytes: Vec<u8>,
    pub id: [u8; 32],
    pub value: Value,
    /// The entryType bytes as they came.
    pub entry_type: String,
    pub kind: Kind,
    pub author: String,
    pub seq: u64,
    /// `None` at seq 0.
    pub prev: Option<String>,
    pub body: Value,
}

impl Entry {
    pub fn id_hex(&self) -> String {
        hexfmt::encode(&self.id)
    }

    /// A `zikaron/2` genesis's `continues`: the root and the closing succession it names (law §6.1).
    pub fn continues(&self) -> Option<(String, String)> {
        if self.law != Law::Two || self.kind != Kind::Genesis {
            return None;
        }
        let c = self.body.member("continues")?;
        let root = c.member("root")?.as_str()?.to_string();
        let id = c.member("entry_id")?.as_str()?.to_string();
        Some((root, id))
    }

    /// A succession's `to`.
    pub fn to(&self) -> Option<&str> {
        if self.kind != Kind::Succession {
            return None;
        }
        self.body.member("to")?.as_str()
    }

    /// Whether this is the `zikaron/1` succession that closes its ledger (law §12.6): its author handing the seat to
    /// itself, `kind` the token `migration`. The one reading of that form: the desktop's upgrade, `migrate` and
    /// the handoff's line ask it.
    pub fn closes(&self) -> bool {
        self.law == Law::One
            && self.to().is_some_and(|t| t.eq_ignore_ascii_case(&self.author))
            && self.body.member("kind").and_then(Value::as_str) == Some(CLOSING_KIND)
    }

    /// Whether this succession hands the ledger to another holder: a `zikaron/2` succession of `kind` `handover`
    /// (law §6.5; a `keyrotation` moves the seat to the same holder's next key), or a `zikaron/1` succession to
    /// another key that does not close the ledger (that law names no other kind of moving on).
    pub fn hands_off(&self) -> bool {
        let Some(to) = self.to() else { return false };
        match self.law {
            Law::Two => self.body.member("kind").and_then(Value::as_str) == Some(HANDOVER_KIND),
            Law::One => !to.eq_ignore_ascii_case(&self.author) && !self.closes(),
        }
    }

    fn of_v1(e: zikaron::entry::Entry) -> Entry {
        let kind = Kind::of_v1(&e);
        Entry {
            law: Law::One,
            bytes: e.bytes,
            id: e.id,
            value: e.value,
            entry_type: e.entry_type,
            kind,
            author: e.author,
            seq: e.seq,
            prev: e.prev,
            body: e.body,
        }
    }

    fn of_v2(e: zikaron::v2::entry::Entry) -> Entry {
        Entry {
            law: Law::Two,
            bytes: e.bytes,
            id: e.id,
            value: e.value,
            entry_type: e.entry_type,
            kind: Kind::of_v2(e.kind),
            author: e.author,
            seq: e.seq,
            prev: e.prev,
            body: e.body,
        }
    }
}

/// The law a byte string's `spec` names; anything that is not `zikaron/1` is read as `zikaron/2`, whose check
/// then names its fault.
fn law_of(b: &[u8]) -> Law {
    let one = format!("\"spec\":\"{}\"", zikaron::tokens::SPEC);
    if b.windows(one.len()).any(|w| w == one.as_bytes()) {
        if let Ok(v) = json::parse(b) {
            if v.member("spec").and_then(Value::as_str) == Some(zikaron::tokens::SPEC) {
                return Law::One;
            }
        }
    }
    Law::Two
}

/// The entry check of the law the byte string's `spec` names (each law's §4.3, by its own core).
pub fn check(b: &[u8]) -> Result<Entry, Token> {
    match law_of(b) {
        Law::One => zikaron::entry::check(b).map(Entry::of_v1),
        Law::Two => zikaron::v2::entry::check(b).map(Entry::of_v2),
    }
}

/// Law §2.1: the identity of any byte string (both laws state it alike).
pub fn entry_id(b: &[u8]) -> [u8; 32] {
    zikaron::entry::entry_id(b)
}

/// Why a pile names no single root.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoRoot {
    /// No genesis.
    Empty,
    /// Geneses of this many roots.
    Forked(usize),
}

/// The root a genesis names: a `zikaron/1` genesis's author; a `zikaron/2` genesis's `continues.root`, or its
/// author when it continues nothing.
fn root_named(e: &Entry) -> Option<String> {
    if e.seq != 0 || e.kind != Kind::Genesis {
        return None;
    }
    Some(match e.continues() {
        Some((root, _)) => root,
        None => e.author.clone(),
    })
}

/// The one root a pile names, or why there is none: two geneses of one continued ledger name one root.
pub fn root_of(items: &[Vec<u8>]) -> Result<String, NoRoot> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for b in items {
        if let Ok(e) = check(b) {
            if let Some(r) = root_named(&e) {
                found.insert(r);
            }
        }
    }
    match found.len() {
        0 => Err(NoRoot::Empty),
        1 => Ok(found.into_iter().next().unwrap_or_default()),
        n => Err(NoRoot::Forked(n)),
    }
}

/// The ledger's root entry: its first genesis (law §12.6: a continued ledger's `zikaron/1` genesis, else the
/// `zikaron/2` one; among several of one law the smallest id). What a ledger is keyed by on this machine (pens,
/// the adopted list, the kit index's root) is this entry's id, so a ledger keeps its key when it moves to
/// `zikaron/2`.
pub fn root_entry(items: &[Vec<u8>]) -> Option<Entry> {
    items.iter().filter_map(|b| check(b).ok()).filter(|e| e.seq == 0 && e.kind == Kind::Genesis).min_by_key(|e| (e.law, e.id))
}

/// The senders a scan of this pile declares: the author of every entry of either law, and every succession's
/// `to`, sorted and once each. A superset: the audit trims what is not the lineage's (law §8.1).
pub fn senders_of(items: &[Vec<u8>]) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for b in items {
        let Ok(e) = check(b) else { continue };
        if let Some(to) = e.to() {
            out.insert(to.to_string());
        }
        out.insert(e.author);
    }
    out.into_iter().collect()
}

/// The ledger in a pile of several that holds `want` (a grant file carries the issuer's ledger and the chain
/// above it): entries are grouped by the head their `prev` line reaches, a continuing genesis joined to the
/// closing succession it names. The group holding `want`; failing that, the one whose senders hold `author`.
pub fn ledger_of(items: &[Vec<u8>], want: &str, author: &str) -> Option<Vec<Vec<u8>>> {
    let entries: Vec<Entry> = items.iter().filter_map(|b| check(b).ok()).collect();
    let by_id: BTreeMap<String, &Entry> = entries.iter().map(|e| (e.id_hex(), e)).collect();
    let up = |e: &Entry| -> Option<String> { e.prev.clone().or_else(|| e.continues().map(|(_, id)| id)) };
    let head_of = |e: &Entry| -> String {
        let mut at = e;
        for _ in 0..=entries.len() {
            match up(at).as_ref().and_then(|p| by_id.get(p)) {
                Some(next) => at = next,
                None => break,
            }
        }
        at.id_hex()
    };
    let mut books: Vec<(String, Vec<Vec<u8>>)> = Vec::new();
    for e in &entries {
        let h = head_of(e);
        match books.iter_mut().find(|(k, _)| *k == h) {
            Some((_, v)) => v.push(e.bytes.clone()),
            None => books.push((h, vec![e.bytes.clone()])),
        }
    }
    let holds = |v: &Vec<Vec<u8>>| v.iter().any(|b| hexfmt::encode(&entry_id(b)).eq_ignore_ascii_case(want));
    if let Some((_, v)) = books.iter().find(|(_, v)| holds(v)) {
        return Some(v.clone());
    }
    books.into_iter().find(|(_, v)| senders_of(v).iter().any(|a| a.eq_ignore_ascii_case(author))).map(|(_, v)| v)
}

// ───────────────────────── the reading ─────────────────────────

/// What kind of ledger a reading found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// `zikaron/2` from its genesis: no old segment.
    New,
    /// A `zikaron/1` ledger the anchor set shows continued (law §12.6): two segments.
    Continued,
    /// A `zikaron/2` genesis continues this root's `zikaron/1` ledger, but the anchor set holds no record of
    /// the closing succession: the old segment is shown as `zikaron/1` reads it until a scan reaches that record.
    Pending,
    /// A `zikaron/1` ledger that has not moved: read only, until it moves.
    Old,
}

/// Why a pile gives no reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The pile names no single root.
    Root(NoRoot),
    /// The scan fragment lacks its members.
    Fragment,
    /// The assembled input is outside the law's value domain (a number past §3's ceiling, say).
    Domain(String),
    /// The core gives no label (law §9.4: not a `zikaron/2` audit input).
    NoLabel,
}

/// One ledger as both laws read it, laid out as one list.
#[derive(Clone, Debug)]
pub struct Ledger {
    pub root: String,
    pub form: Form,
    /// The label (law §8.6 item 15, over both segments).
    pub label: Label,
    /// The `zikaron/2` report (law §8.6) of the reading; `None` for a ledger that has not moved ([`Form::Old`]).
    pub report: Option<Value>,
    /// The `zikaron/1` report of the old segment: `continues.report` of a continued ledger, or that core's
    /// reading of a ledger not continued (yet).
    pub old_report: Option<Value>,
    /// The ledger entries, old segment first, each segment in `(seq, entry_id)` order: one list.
    pub entries: Vec<Entry>,
    /// How many of [`Ledger::entries`] are the old segment's.
    pub old_len: usize,
    /// The keys of both segments' lineages (law §7.4, `zikaron/1` §7.4).
    pub lineage: BTreeSet<String>,
    /// The key in office at the ledger's last position (law §7.3); `None` once a migration closed it.
    pub office: Option<String>,
    /// The keys that have handed off by an anchored succession or migration (law §7.4 retirement).
    pub retired: BTreeSet<String>,
    /// Each ledger entry's first anchor (law §9.5, kit/2 §6.2): the record behind its bound.
    pub first: BTreeMap<String, FirstAnchor>,
}

impl Ledger {
    /// The rows of one report list, the old segment's first: the two reports read as one ledger. Names are the
    /// report member names both laws share (`anchored`, `missing`, `unanchored`, `excluded`, `findings`, …);
    /// a list only one law has (`retired`, `discarded`) comes from that report alone.
    pub fn rows(&self, name: &str) -> Vec<Value> {
        let list = |r: &Option<Value>| -> Vec<Value> { r.as_ref().and_then(|r| r.member(name)).and_then(Value::as_arr).cloned().unwrap_or_default() };
        let mut out = list(&self.old_report);
        out.extend(list(&self.report));
        out
    }

    /// The two reports laid out as one, for pages that show one ledger: the members of law §8.6 in its order,
    /// each list the old segment's rows then the new segment's ([`Ledger::rows`]), `entries` the count of the
    /// one list, `continues` and `label` the reading's. This is a page's layout, never a report of either law
    /// (those are [`Ledger::report`] and [`Ledger::old_report`]).
    pub fn merged(&self) -> Value {
        use zikaron::v2::tokens::Key as K;
        let list = |k: K| (k.as_str().to_string(), Value::Arr(self.rows(k.as_str())));
        let basis = self
            .report
            .as_ref()
            .and_then(|r| r.member(K::Basis.as_str()))
            .or_else(|| self.old_report.as_ref().and_then(|r| r.member(K::Basis.as_str())))
            .cloned()
            .unwrap_or(Value::Null);
        let continues = self.report.as_ref().and_then(|r| r.member(K::Continues.as_str())).cloned().unwrap_or(Value::Null);
        Value::Obj(vec![
            (K::Root.as_str().to_string(), Value::Str(self.root.clone())),
            (K::Basis.as_str().to_string(), basis),
            (K::Entries.as_str().to_string(), Value::Int(self.entries.len() as u64)),
            list(K::Findings),
            list(K::Missing),
            list(K::Anchored),
            list(K::Unanchored),
            list(K::Excluded),
            list(K::Retired),
            list(K::UnknownType),
            list(K::Malformed),
            list(K::Unproven),
            list(K::Void),
            list(K::Discarded),
            (K::Continues.as_str().to_string(), continues),
            (K::LabelKey.as_str().to_string(), Value::Str(self.label.as_str().to_string())),
        ])
    }

    /// The ids of the ledger entries some counted record anchors (the `anchored` rows of both reports).
    pub fn anchored_ids(&self) -> BTreeSet<String> {
        self.rows("anchored").iter().filter_map(|r| r.member("entry_id").and_then(Value::as_str).map(str::to_ascii_lowercase)).collect()
    }

    /// Whether `key` may sign this ledger's next entry: the ledger has a `zikaron/2` segment, the key is the one
    /// in office there, and it has not handed off (law §7.3, §7.4). A ledger that has not moved takes no new
    /// entry until it moves.
    pub fn may_write(&self, key: &str) -> bool {
        self.form != Form::Old
            && self.office.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(key))
            && !self.retired.iter().any(|r| r.eq_ignore_ascii_case(key))
    }

    /// The new segment's head (highest `seq`, then smallest id), which the next entry follows; `None` without a
    /// `zikaron/2` segment.
    pub fn head(&self) -> Option<&Entry> {
        let new = &self.entries[self.old_len..];
        let top = new.iter().map(|e| e.seq).max()?;
        new.iter().find(|e| e.seq == top)
    }

    /// The position of an entry in the one list.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id_hex().eq_ignore_ascii_case(id))
    }

    /// An entry of this ledger by id.
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id_hex().eq_ignore_ascii_case(id))
    }

    /// Whether an entry is of the old segment.
    pub fn is_old(&self, id: &str) -> bool {
        self.position(id).is_some_and(|p| p < self.old_len)
    }

    /// The successions of both segments, in ledger order.
    pub fn successions(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.kind == Kind::Succession)
    }

    /// Whether the two segments join into one line (law §12.6): every `zikaron/2` genesis of this ledger that
    /// continues its root names, by `continues.entry_id`, a succession of the old segment that closes it
    /// ([`Entry::closes`]), signed by the genesis's own author. A ledger of one law joins trivially.
    pub fn joined(&self) -> bool {
        let old = &self.entries[..self.old_len];
        self.entries[self.old_len..].iter().filter(|e| e.continues().is_some_and(|(r, _)| r.eq_ignore_ascii_case(&self.root))).all(|g| {
            let named = g.continues().map(|(_, id)| id).unwrap_or_default();
            old.iter().any(|s| s.id_hex().eq_ignore_ascii_case(&named) && s.closes() && s.author.eq_ignore_ascii_case(&g.author))
        })
    }

    /// Whether `key` handed the seat to another key under `zikaron/1`: a succession of the old segment it signed
    /// whose `to` is another key. Such a key closes nothing (law §12.6: its handing off, once anchored, is earlier
    /// than any cut it could set), even where the seat came back to it.
    pub fn handed_off_old(&self, key: &str) -> bool {
        self.entries[..self.old_len].iter().any(|e| e.law == Law::One && e.author.eq_ignore_ascii_case(key) && e.to().is_some_and(|t| !t.eq_ignore_ascii_case(key)))
    }

    /// Whether a succession may hand this ledger to `to` (law §7.4: one key, one ledger): `to` is not this ledger's
    /// root and not a key of either segment's lineage, a key that held the seat or holds it now. Handing it to one of
    /// them leaves the ledger with no key that can write it. The part of the check a ledger alone can tell; every
    /// road that writes a succession asks it.
    pub fn may_succeed(&self, to: &str) -> bool {
        let bare = |k: &str| k.trim().trim_start_matches("0x").to_ascii_lowercase();
        let t = bare(to);
        bare(&self.root) != t && !self.lineage.iter().any(|k| bare(k) == t)
    }

    /// The old segment's closing succession by `author`, when one is there (law §12.6).
    pub fn closing_by(&self, author: &str) -> Option<&Entry> {
        self.entries[..self.old_len].iter().find(|e| e.closes() && e.author.eq_ignore_ascii_case(author))
    }
}

/// A scan fragment with no chain: what an offline reading declares.
pub fn empty_fragment() -> Value {
    Value::Obj(vec![
        ("anchors".to_string(), Value::Arr(Vec::new())),
        ("basis".to_string(), Value::Obj(vec![("chains".to_string(), Value::Arr(Vec::new()))])),
    ])
}

fn hex_pile(items: &[Vec<u8>]) -> Vec<String> {
    items.iter().map(|b| hexfmt::encode(b)).collect()
}

/// The `zikaron/2` audit input of a pile under a fragment (`zikaron_anchor::input::assemble` is the one
/// assembler), checked to lie in the law's value domain.
pub fn input_of(root: &str, items: &[Vec<u8>], fragment: &Value) -> Result<Value, Unread> {
    let input = zikaron_anchor::input::assemble(fragment, root, &hex_pile(items)).ok_or(Unread::Fragment)?;
    json::parse(&json::canon_bytes(&input)).map_err(|t| Unread::Domain(format!("{t:?}")))?;
    Ok(input)
}

/// The basis spelled as `zikaron/1` §9.4 spells it: a `zikaron/2` basis with empty `bareTx` and `adoptionChains` (law
/// §12.6); a reading of 0.1.x as it came, for that core to judge.
fn v1_basis(basis: &Value) -> Value {
    let Value::Obj(members) = basis else { return basis.clone() };
    let mut out = members.clone();
    for k in ["adoptionChains", "bareTx"] {
        if basis.member(k).is_none() {
            out.push((k.to_string(), Value::Arr(Vec::new())));
        }
    }
    Value::Obj(out)
}

/// The `zikaron/1` core's reading of some byte strings under some records (the empty unavailable set of law §12.6,
/// the evidence a reading of 0.1.x carries, none otherwise).
fn v1_read(root: &str, bytes: &[Vec<u8>], anchors: &[Value], basis: &Value, evidence: &[Value]) -> Option<zikaron::audit::Outcome> {
    let input = Value::Obj(vec![
        ("anchors".into(), Value::Arr(anchors.to_vec())),
        ("basis".into(), v1_basis(basis)),
        ("evidence".into(), Value::Arr(evidence.to_vec())),
        ("pile".into(), Value::Arr(hex_pile(bytes).into_iter().map(Value::Str).collect())),
        ("root".into(), Value::Str(root.to_string())),
        ("unavailable".into(), Value::Arr(Vec::new())),
    ]);
    zikaron::audit::audit_full(&input)
}

/// The key in office after walking `ledger` (in `(seq, entry_id)` order) from `seed` (law §7.3): at each
/// position the first succession signed by the key in office moves the seat; a `zikaron/2` migration signed by
/// it closes the ledger.
fn office_after(seed: &str, ledger: &[Entry]) -> Option<String> {
    let mut at = Some(seed.to_string());
    let mut moved_at: Option<u64> = None;
    for e in ledger {
        let Some(cur) = at.clone() else { break };
        if !e.author.eq_ignore_ascii_case(&cur) || moved_at == Some(e.seq) {
            continue;
        }
        match e.kind {
            Kind::Succession => {
                if let Some(to) = e.to() {
                    at = Some(to.to_string());
                    moved_at = Some(e.seq);
                }
            }
            Kind::Migration if e.law == Law::Two => at = None,
            _ => {}
        }
    }
    at
}

/// First anchors of an old segment read by the `zikaron/1` core (the kit/1 reading of bounds).
fn v1_first(outcome: &zikaron::audit::Outcome, anchors: &[Value]) -> BTreeMap<String, FirstAnchor> {
    let fragment = Value::Obj(vec![("anchors".to_string(), Value::Arr(anchors.to_vec()))]);
    crate::recordcheck::first_anchors(outcome, &fragment).into_iter().collect()
}

/// First anchors of a `zikaron/2` reading (kit/2 §6.2 over both segments).
fn v2_first(outcome: &zikaron::v2::audit::Outcome) -> BTreeMap<String, FirstAnchor> {
    let view = zikaron_kit::v2::read::view_of(outcome);
    view.ledger
        .iter()
        .filter_map(|r| {
            let a = view.first_anchor(&r.id)?;
            Some((
                r.id.clone(),
                FirstAnchor {
                    chain_id: a.chain_id,
                    block_number: a.block_number,
                    block_timestamp: a.block_timestamp,
                    tx: a.tx.clone(),
                    hash: a.hash.clone(),
                    registry: None,
                },
            ))
        })
        .collect()
}

fn retired_of(new_entries: &[zikaron::v2::entry::Entry], input: &Value) -> BTreeSet<String> {
    let Some(inputs) = zikaron::v2::audit::read_inputs(input) else { return BTreeSet::new() };
    zikaron::v2::audit::retirements(new_entries, &inputs.anchors).into_keys().collect()
}

fn hash_of(r: &Value) -> Option<String> {
    r.member("hash").and_then(Value::as_str).map(str::to_ascii_lowercase)
}

/// The ledger of a pile under a scan fragment (`{anchors, basis}`; [`empty_fragment`] offline).
pub fn read(items: &[Vec<u8>], fragment: &Value) -> Result<Ledger, Unread> {
    let root = root_of(items).map_err(Unread::Root)?;
    read_under(&root, items, fragment)
}

/// [`read`] under a root the caller names (someone else's ledger, read under the address asked for).
pub fn read_under(root: &str, items: &[Vec<u8>], fragment: &Value) -> Result<Ledger, Unread> {
    let input = input_of(root, items, fragment)?;
    let basis = fragment.member("basis").cloned().unwrap_or(Value::Null);
    let anchors: Vec<Value> = fragment.member("anchors").and_then(Value::as_arr).cloned().unwrap_or_default();
    let parsed: Vec<Entry> = items.iter().filter_map(|b| check(b).ok()).collect();
    let v2_all: Vec<zikaron::v2::entry::Entry> = items.iter().filter_map(|b| zikaron::v2::entry::check(b).ok()).collect();
    let continuing = parsed.iter().any(|e| e.continues().is_some_and(|(r, _)| r.eq_ignore_ascii_case(root)));
    let has_v1 = parsed.iter().any(|e| e.law == Law::One);
    // Whether this root has moved is its own genesis's to say; a stranger's in the pile says nothing of it.
    let has_v2_genesis = parsed.iter().any(|e| e.law == Law::Two && e.seq == 0 && e.kind == Kind::Genesis && e.author.eq_ignore_ascii_case(root));

    // A `zikaron/1` ledger that has not moved, and a reading of it, are read by the law they were written in: the
    // `zikaron/1` core alone, a basis or evidence of 0.1.x as they came. This law's audit has nothing to say of them.
    if has_v1 && !continuing && !has_v2_genesis {
        let evidence = fragment.member("evidence").and_then(Value::as_arr).cloned().unwrap_or_default();
        let old_out = v1_read(root, items, &anchors, &basis, &evidence).ok_or(Unread::NoLabel)?;
        let old: Vec<Entry> = old_out.ledger.iter().cloned().map(Entry::of_v1).collect();
        return Ok(Ledger {
            root: root.to_string(),
            form: Form::Old,
            label: Label::of_v1(old_out.label.as_str()).unwrap_or(Label::BrokenChain),
            report: None,
            old_report: Some(old_out.report.clone()),
            old_len: old.len(),
            lineage: old_out.lineage.iter().cloned().collect(),
            office: office_after(root, &old),
            retired: BTreeSet::new(),
            first: v1_first(&old_out, &anchors),
            entries: old,
        });
    }

    let outcome = zikaron::v2::audit::audit_full(&input).ok_or(Unread::NoLabel)?;
    if let Some(c) = &outcome.continuation {
        let mut old: Vec<Entry> =
            c.old.entries.iter().filter(|e| c.old.ledger.contains(&e.id_hex())).cloned().map(Entry::of_v1).collect();
        old.sort_by(|a, b| (a.seq, a.id).cmp(&(b.seq, b.id)));
        let new: Vec<Entry> = outcome.new.ledger.iter().cloned().map(Entry::of_v2).collect();
        let mut lineage: BTreeSet<String> = outcome.new.lineage.clone();
        lineage.extend(c.old.lineage.iter().cloned());
        let office = office_after(&outcome.new.seed, &new);
        let old_len = old.len();
        let mut entries = old;
        entries.extend(new);
        return Ok(Ledger {
            root: root.to_string(),
            form: Form::Continued,
            label: outcome.label,
            report: Some(outcome.report.clone()),
            old_report: Some(c.old.report.clone()),
            old_len,
            lineage,
            office,
            retired: retired_of(&v2_all, &input),
            first: v2_first(&outcome),
            entries,
        });
    }
    if !has_v1 || !continuing {
        let new: Vec<Entry> = outcome.new.ledger.iter().cloned().map(Entry::of_v2).collect();
        return Ok(Ledger {
            root: root.to_string(),
            form: Form::New,
            label: outcome.label,
            report: Some(outcome.report.clone()),
            old_report: None,
            old_len: 0,
            lineage: outcome.new.lineage.clone(),
            office: office_after(&outcome.new.seed, &new),
            retired: retired_of(&v2_all, &input),
            first: v2_first(&outcome),
            entries: new,
        });
    }

    // Moved, its closing not read under these records yet: the old segment as the `zikaron/1` core reads it, from the
    // byte strings that pass its check and the records of them; the rest as this law reads it.
    let v1_bytes: Vec<Vec<u8>> = parsed.iter().filter(|e| e.law == Law::One).map(|e| e.bytes.clone()).collect();
    let v1_ids: BTreeSet<String> = v1_bytes.iter().map(|b| hexfmt::encode(&entry_id(b))).collect();
    let (old_anchors, new_anchors): (Vec<Value>, Vec<Value>) = anchors.iter().cloned().partition(|r| hash_of(r).is_some_and(|h| v1_ids.contains(&h)));
    let old_out = v1_read(root, &v1_bytes, &old_anchors, &basis, &[]).ok_or(Unread::NoLabel)?;
    let old_label = Label::of_v1(old_out.label.as_str()).unwrap_or(Label::BrokenChain);
    let old: Vec<Entry> = old_out.ledger.iter().cloned().map(Entry::of_v1).collect();
    let mut first = v1_first(&old_out, &old_anchors);
    let old_len = old.len();
    let new_items: Vec<Vec<u8>> = items.iter().filter(|b| !v1_ids.contains(&hexfmt::encode(&entry_id(b)))).cloned().collect();
    let new_fragment = Value::Obj(vec![("anchors".to_string(), Value::Arr(new_anchors)), ("basis".to_string(), basis)]);
    // Read as the continuation will read it (law §7.3): from the key that signed the continuing genesis.
    let seed = parsed
        .iter()
        .filter(|e| e.continues().is_some_and(|(r, _)| r.eq_ignore_ascii_case(root)))
        .min_by_key(|e| e.id)
        .map(|e| e.author.clone())
        .unwrap_or_else(|| root.to_string());
    let new_input = input_of(&seed, &new_items, &new_fragment)?;
    let new_out = zikaron::v2::audit::audit_full(&new_input).ok_or(Unread::NoLabel)?;
    let new: Vec<Entry> = new_out.new.ledger.iter().cloned().map(Entry::of_v2).collect();
    first.extend(v2_first(&new_out));
    let mut lineage: BTreeSet<String> = new_out.new.lineage.clone();
    lineage.extend(old_out.lineage.iter().cloned());
    let office = office_after(&new_out.new.seed, &new);
    let mut entries = old;
    entries.extend(new);
    Ok(Ledger {
        root: root.to_string(),
        form: Form::Pending,
        label: new_out.label.min(old_label),
        report: Some(new_out.report.clone()),
        old_report: Some(old_out.report.clone()),
        old_len,
        lineage,
        office,
        retired: retired_of(&v2_all, &new_input),
        first,
        entries,
    })
}

// ───────────────────────── the next entry ─────────────────────────

/// Why a pile gives no next place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoTip {
    /// No entry to follow under this root (none, or none that reads).
    Absent,
    /// More than one entry at the highest `seq` (the lineage forked), or more than one root.
    Forked,
    /// A `zikaron/1` ledger that has not moved: it takes no entry until it does.
    NotMoved,
}

/// The tip, every writer's one: the `seq` and `prev` of the next entry under `root`, following the `zikaron/2`
/// segment's highest `seq` (the one reading's list). More than one entry there means the lineage forked and no writer
/// can choose ([`NoTip::Forked`]); a ledger of `zikaron/1` entries alone has not moved ([`NoTip::NotMoved`]).
pub fn tip(root: &str, items: &[Vec<u8>]) -> Result<(u64, String), NoTip> {
    let read = read_under(root, items, &empty_fragment()).map_err(|_| NoTip::Absent)?;
    if read.form == Form::Old {
        return Err(NoTip::NotMoved);
    }
    let new = &read.entries[read.old_len..];
    let Some(top) = new.iter().map(|e| e.seq).max() else { return Err(NoTip::Absent) };
    let mut ids: Vec<String> = new.iter().filter(|e| e.seq == top).map(|e| e.id_hex()).collect();
    ids.sort();
    ids.dedup();
    match ids.len() {
        1 => Ok((top + 1, ids.remove(0))),
        _ => Err(NoTip::Forked),
    }
}

/// What writing `candidate` would newly break, every writer's one gate: one offline reading of this pile and one of
/// this pile with the candidate, under the same root, and the chain findings only the second has (law §8.3's five,
/// hard or not, each as its name; both segments). Empty means the candidate adds no finding the pile did not already
/// have. The root is the one the writer names when given; otherwise the pile's own, and a pile that would hold two
/// roots cannot be read under one ([`NoTip::Forked`]); a pile with no root has nothing to read and gives none.
pub fn new_findings(items: &[Vec<u8>], candidate: &[u8], named: Option<&str>) -> Result<Vec<String>, NoTip> {
    let mut all = items.to_vec();
    all.push(candidate.to_vec());
    let root = match (named, root_of(&all)) {
        (Some(r), _) => r.to_string(),
        (None, Ok(r)) => r,
        (None, Err(NoRoot::Forked(_))) => return Err(NoTip::Forked),
        (None, Err(_)) => return Ok(Vec::new()),
    };
    let found = |pile: &[Vec<u8>]| -> Vec<(String, String)> {
        let text = |f: &Value, k: &str| f.member(k).and_then(Value::as_str).unwrap_or("").to_string();
        read_under(&root, pile, &empty_fragment()).map(|r| r.rows("findings").iter().map(|f| (text(f, "name"), text(f, "entry_id"))).collect()).unwrap_or_default()
    };
    let before = found(items);
    let mut names: Vec<String> = found(&all).into_iter().filter(|f| !before.contains(f)).map(|(n, _)| n).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

// ───────────────────────── grants, as read ─────────────────────────

/// A `zikaron/2` audit input spelled for the `zikaron/1` core: the basis with empty `bareTx` and `adoptionChains`,
/// the empty evidence and unavailable sets (law §12.6).
fn v1_input(input: &Value) -> Value {
    let basis = input.member("basis").cloned().unwrap_or(Value::Null);
    Value::Obj(vec![
        ("anchors".into(), input.member("anchors").cloned().unwrap_or(Value::Arr(Vec::new()))),
        ("basis".into(), v1_basis(&basis)),
        ("evidence".into(), Value::Arr(Vec::new())),
        ("pile".into(), input.member("pile").cloned().unwrap_or(Value::Arr(Vec::new()))),
        ("root".into(), input.member("root").cloned().unwrap_or(Value::Null)),
        ("unavailable".into(), Value::Arr(Vec::new())),
    ])
}

/// Whether a copy of an issuer's ledger is behind the succession book: the book names a key in office (`key`, for the
/// copy's root) that no entry of the copy names (the keys of both segments' lineages and every succession's `to`,
/// [`senders_of`]). Such a copy is not the issuer's ledger as it stands (a revocation may stand after the succession
/// it lacks), so no grant is judged from it: the checks that need the ledger stay unknown until a copy that holds the
/// succession is had. No key from the book (none read, or the book names the root itself) is no judgement: the copy
/// is read as it is.
pub fn behind_book(copy: &[Vec<u8>], key: Option<&str>) -> bool {
    let bare = |k: &str| k.trim().trim_start_matches("0x").to_ascii_lowercase();
    key.is_some_and(|k| !copy.is_empty() && !senders_of(copy).iter().any(|x| bare(x) == bare(k)))
}

/// An issuer's audit input as a grant check takes it under the succession book, every reader's one: none when the copy
/// it carries (its `pile`) is behind the book ([`behind_book`], `key` the book's key in office for the issuer's root),
/// else the input as given.
pub fn under_book<'a>(input: Option<&'a Value>, key: Option<&str>) -> Option<&'a Value> {
    let copy: Vec<Vec<u8>> = input.and_then(|i| i.member("pile")).and_then(Value::as_arr).map(|a| a.iter().filter_map(|x| x.as_str().and_then(hexfmt::decode)).collect()).unwrap_or_default();
    input.filter(|_| !behind_book(&copy, key))
}

/// The six checks of a grant `g` against its issuer's audit input (`None`: no ledger read), and `now`: the one
/// grant check both the desktop and the command line ask. A `zikaron/2` grant, and a `zikaron/1` grant of a ledger
/// the input shows continued, go to the `zikaron.kit/2` core, which reads both segments; a `zikaron/1` grant of a
/// ledger not continued under the input is read under the law it was written in, by the `zikaron.kit/1` core
/// (client requirement 3: the reader never picks a law). The result object is the core's, unchanged.
pub fn grant_check(g: &[u8], input: Option<&Value>, now: Option<u64>) -> Value {
    let view = input.and_then(|i| zikaron_kit::v2::read::load_view(i, Some(g)));
    if under_old_law(g, view.as_ref()) {
        let v1 = input.map(v1_input);
        return zikaron_kit::check::grant_check(g, v1.as_ref(), now).value;
    }
    zikaron_kit::v2::read::grant_check(g, view.as_ref(), now).result
}

/// Whether a grant is read under the law it was written in, by the `zikaron.kit/1` core: a `zikaron/1` grant whose
/// issuer's ledger the input does not show continued (`view`: that input read with the grant in its pile).
fn under_old_law(g: &[u8], view: Option<&zikaron_kit::v2::read::View>) -> bool {
    check(g).is_ok_and(|e| e.law == Law::One) && !view.is_some_and(|v| v.continued)
}

/// The check of a chain of grants, each hop with its issuer's audit input (`None`: none read). A chain every hop of
/// which [`grant_check`] reads under the old law (`zikaron/1` grants of ledgers not continued) is read by the
/// `zikaron.kit/1` core (§10.5), each input spelled for it; every other chain, one of grants of either law
/// included, by the `zikaron.kit/2` core (§7.5).
pub fn chain_check(hops: &[(Vec<u8>, Option<Value>)], now: Option<u64>) -> Value {
    let read: Vec<(Vec<u8>, Option<zikaron_kit::v2::read::View>)> =
        hops.iter().map(|(g, i)| (g.clone(), i.as_ref().and_then(|i| zikaron_kit::v2::read::load_view(i, Some(g))))).collect();
    if !read.is_empty() && read.iter().all(|(g, v)| under_old_law(g, v.as_ref())) {
        let inputs: Vec<Option<Value>> = hops.iter().map(|(_, i)| i.as_ref().map(v1_input)).collect();
        let old: Vec<zikaron_kit::check::Hop> = hops.iter().zip(inputs).map(|((g, _), input)| zikaron_kit::check::Hop { grant: g, input }).collect();
        return zikaron_kit::check::chain_check(&old, now);
    }
    zikaron_kit::v2::read::chain_check(&read, now)
}

/// What a kit that passes says of itself (§4.4 step 7): its id, how many entries and files it lists, how many proof
/// kits (a `zikaron.kit/1` kit only), and how many listed entries fail `accept`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitCounts {
    pub kit_id: String,
    pub entries: usize,
    pub files: usize,
    pub proofs: usize,
    pub invalid: usize,
}

/// A record kit folder's verdict under the law its manifest names (`zikaron_kit::v2::dispatch`: a
/// `zikaron.kit/1` manifest by that law, every other by `zikaron.kit/2`): its counts, or the verdict token and its
/// subject.
pub fn kit_counts(dir: &std::path::Path) -> Result<KitCounts, (String, Option<String>)> {
    use zikaron_kit::v2::dispatch::{read_kit_dir, KitReading};
    match read_kit_dir(dir) {
        KitReading::Kit1(zikaron_kit::kitdir::KitVerdict::Ok { kit_id, entries, files, proofs, invalid }) => {
            Ok(KitCounts { kit_id: hexfmt::encode(&kit_id), entries, files, proofs, invalid: invalid.len() })
        }
        KitReading::Kit1(zikaron_kit::kitdir::KitVerdict::Fail { verdict, subject }) => Err((verdict.as_str().to_string(), subject)),
        KitReading::Kit2(zikaron_kit::v2::kit::KitVerdict::Ok { kit_id, entries, files, invalid, .. }) => Ok(KitCounts { kit_id, entries, files, proofs: 0, invalid: invalid.len() }),
        KitReading::Kit2(zikaron_kit::v2::kit::KitVerdict::Fail { token, subject }) => Err((token.as_str().to_string(), subject)),
    }
}

/// A record kit folder's verdict under the law its manifest names ([`kit_counts`]): its id, or the verdict token
/// and its subject.
pub fn kit_verdict(dir: &std::path::Path) -> Result<String, (String, Option<String>)> {
    kit_counts(dir).map(|c| c.kit_id)
}

// ───────────────────────── writing ─────────────────────────

/// Names of the seven envelope members (law §4.1), shared by both laws.
pub mod envelope {
    pub const SPEC: &str = "spec";
    pub const ENTRY_TYPE: &str = "entryType";
    pub const AUTHOR: &str = "author";
    pub const SEQ: &str = "seq";
    pub const PREV: &str = "prev";
    pub const BODY: &str = "body";
    pub const SIG: &str = "sig";
}

/// The six members without `sig` (law §5.1) of a new entry, in canonical member order once spelled.
pub fn six(law: Law, author: &str, entry_type: &str, seq: u64, prev: Option<&str>, body: Value) -> Value {
    Value::Obj(vec![
        (envelope::SPEC.to_string(), Value::Str(law.spec().to_string())),
        (envelope::ENTRY_TYPE.to_string(), Value::Str(entry_type.to_string())),
        (envelope::AUTHOR.to_string(), Value::Str(author.to_string())),
        (envelope::SEQ.to_string(), Value::Int(seq)),
        (envelope::PREV.to_string(), prev.map(|p| Value::Str(p.to_string())).unwrap_or(Value::Null)),
        (envelope::BODY.to_string(), body),
    ])
}

/// The bytes a signer signs for these six members (law §5.1 preimage).
pub fn preimage(six: &Value) -> Vec<u8> {
    zikaron::entry::b6_bytes(six)
}

/// What sealing an entry gave: the signer's own refusal, or the entry check's verdict.
pub enum Sealed<E> {
    Signer(E),
    Refused(Token),
    Done(Entry),
}

/// A new entry under `law`: the six members laid out, `sign` given the preimage and the law's domain and
/// returning the hex65 signature, the seven members spelled canonically and passed through the law's entry
/// check, so nothing leaves here that the law refuses.
pub fn seal<E>(
    law: Law,
    author: &str,
    entry_type: &str,
    seq: u64,
    prev: Option<&str>,
    body: Value,
    sign: impl FnOnce(&[u8], &str) -> Result<String, E>,
) -> Sealed<E> {
    let six = six(law, author, entry_type, seq, prev, body);
    let sig = match sign(&preimage(&six), law.domain()) {
        Ok(s) => s,
        Err(e) => return Sealed::Signer(e),
    };
    let Value::Obj(mut members) = six else { return Sealed::Refused(Token::Envelope) };
    members.push((envelope::SIG.to_string(), Value::Str(sig)));
    let bytes = json::canon_bytes(&Value::Obj(members));
    match check(&bytes) {
        Ok(e) if e.law == law => Sealed::Done(e),
        Ok(_) => Sealed::Refused(Token::Spec),
        Err(t) => Sealed::Refused(t),
    }
}

/// The `kind` of a `zikaron/2` succession that hands the ledger to another holder (law §6.5).
pub const HANDOVER_KIND: &str = "handover";

/// A body member a closing step names: the token `migration` (law §12.6) as the `kind` of the `zikaron/1`
/// succession that closes a ledger and as the type of nothing else.
pub const CLOSING_KIND: &str = zikaron::v2::tokens::CLOSING_KIND;

/// The body of the `zikaron/1` succession that closes a ledger for `zikaron/2` (law §12.6): `to` the key in
/// office itself, `kind` `migration`.
pub fn closing_body(key: &str, effective: u64, statement_md: &str) -> Value {
    Value::Obj(vec![
        ("effective".to_string(), Value::Int(effective)),
        ("kind".to_string(), Value::Str(CLOSING_KIND.to_string())),
        ("statement_md".to_string(), Value::Str(statement_md.to_string())),
        ("to".to_string(), Value::Str(key.to_string())),
    ])
}

/// The body of a `zikaron/2` genesis (law §6.1), continuing `continues` (`root`, closing succession id) when
/// given.
pub fn genesis_body(statement_md: &str, continues: Option<(&str, &str)>) -> Value {
    let mut m = Vec::new();
    if let Some((root, id)) = continues {
        m.push((
            "continues".to_string(),
            Value::Obj(vec![("entry_id".to_string(), Value::Str(id.to_string())), ("root".to_string(), Value::Str(root.to_string()))]),
        ));
    }
    m.push(("statement_md".to_string(), Value::Str(statement_md.to_string())));
    Value::Obj(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_office_moves_once_per_position_and_a_migration_closes_it() {
        let mk = |seq: u64, kind: Kind, author: &str, to: Option<&str>, id: u8| Entry {
            law: Law::Two,
            bytes: Vec::new(),
            id: [id; 32],
            value: Value::Null,
            entry_type: kind.as_str().to_string(),
            kind,
            author: author.to_string(),
            seq,
            prev: None,
            body: match to {
                Some(t) => Value::Obj(vec![("to".to_string(), Value::Str(t.to_string()))]),
                None => Value::Obj(Vec::new()),
            },
        };
        let a = "0x00000000000000000000000000000000000000aa";
        let b = "0x00000000000000000000000000000000000000bb";
        let c = "0x00000000000000000000000000000000000000cc";
        let ledger = vec![mk(0, Kind::Genesis, a, None, 1), mk(1, Kind::Succession, a, Some(b), 2), mk(1, Kind::Succession, a, Some(c), 3)];
        assert_eq!(office_after(a, &ledger).as_deref(), Some(b));
        let closed = vec![mk(0, Kind::Genesis, a, None, 1), mk(1, Kind::Migration, a, None, 2)];
        assert_eq!(office_after(a, &closed), None);
    }
}

// ───────────────────────── moving a `zikaron/1` ledger ─────────────────────────

/// What moving a `zikaron/1` ledger to `zikaron/2` writes next (law §12.6), as its reading stands: the one
/// reading of it, which the desktop's upgrade and the command line's `migrate` both ask.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// The succession closing the ledger, after the old tip: its `seq`, `prev` and body (signed under
    /// `zikaron/1`). The genesis follows it ([`genesis_for`]).
    Close { seq: u64, prev: String, body: Value },
    /// The closing succession by this key is the old tip already: only the genesis continuing it is left (its
    /// body, signed under `zikaron/2` at `seq` 0).
    Genesis { closing: String, body: Value },
}

/// Why nothing is left to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMove {
    /// The ledger is under `zikaron/2` already (a genesis of its own, or one continuing it).
    Moved,
    /// No old entry at all.
    TipAbsent,
    /// More than one old entry at the highest `seq`.
    TipForked,
}

/// The next entry that moves the ledger `read` for `author`, the key in office: the closing succession after the
/// old tip (`effective` and `statement`, the token `migration` without one), or, where the tip is this key's
/// closing succession already, the genesis continuing it.
pub fn next_move(read: &Ledger, author: &str, effective: u64, statement: Option<&str>) -> Result<Move, NoMove> {
    if read.form != Form::Old {
        return Err(NoMove::Moved);
    }
    let old = &read.entries;
    let top = old.iter().map(|e| e.seq).max().ok_or(NoMove::TipAbsent)?;
    let tips: Vec<&Entry> = old.iter().filter(|e| e.seq == top).collect();
    let [tip] = tips.as_slice() else { return Err(NoMove::TipForked) };
    if tip.closes() && tip.author.eq_ignore_ascii_case(author) {
        return Ok(Move::Genesis { closing: tip.id_hex(), body: genesis_for(read, &tip.id_hex(), statement) });
    }
    Ok(Move::Close { seq: top + 1, prev: tip.id_hex(), body: closing_body(author, effective, statement.unwrap_or(CLOSING_KIND)) })
}

/// The body of the genesis continuing the ledger `read` from its closing succession `closing`: what it registers
/// in `statement`, or in the words its first genesis said them.
pub fn genesis_for(read: &Ledger, closing: &str, statement: Option<&str>) -> Value {
    let said = statement.map(str::to_string).or_else(|| {
        read.entries
            .iter()
            .find(|e| e.law == Law::One && e.seq == 0 && e.kind == Kind::Genesis)
            .and_then(|g| g.body.member("statement_md"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    genesis_body(&said.unwrap_or_default(), Some((&read.root, closing)))
}
