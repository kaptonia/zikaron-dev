//! Anchor reconciliation. No audit conclusion is reached here.
//!
//! The basis and fragment shapes belong to the anchoring crate (`scan::fragment`), and reading a ledger, both
//! segments of it, to the one reading (`zikaron_glue::book`), which hands the pile and the records to the
//! `zikaron/2` core. This layer only builds the pile from the ledger and passes the reading through unchanged.
//!
//! Only an audit returning COMPLETE releases the pen: [`Verdict::complete`] is true only when the core's
//! label equals [`complete`]. Every other label is passed through unchanged and the pen stays held.

use crate::chainx::Endpoint;
use crate::fault::{Fault, Known};
use crate::home::Home;
use crate::key::Address;
use zikaron::json::Value;
use zikaron::v2::tokens::{Key, Label};
use zikaron_anchor::rpc;
use zikaron_glue::book;
use zikaron_anchor::scan::{self, Scanned};

/// The label that releases the pen, spelled by the core's closed type (labels are defined only in the core).
///
/// A local string constant would not break if the core changed a letter, and the shell would silently never
/// release the pen again.
pub fn complete() -> &'static str {
    Label::Complete.as_str()
}

/// Whether this pass's chain reading is whole (decided only here): endpoints were asked (the offline path asks
/// none), every endpoint answered, and the core's label is readable and says the data is all here
/// (`COMPLETE` or `GAPS`). `GAPS` means some ledger entry is unanchored or missing, which concerns the ledger;
/// the reading itself is whole. `UNPROVEN`, `BROKEN_CHAIN` and an unreadable label are not whole.
/// Decisions based on "this entry is not in the last anchor set" (re-queueing the root) accept only a whole
/// reading: in an incomplete one, absent does not mean unanchored.
pub fn whole(label: &str, asked: usize, unanswered: &[String]) -> bool {
    (label == Label::Complete.as_str() || label == Label::Gaps.as_str()) && asked > 0 && unanswered.is_empty()
}

/// One reconciliation's reading.
pub struct Verdict {
    /// The core's label, unchanged. An empty string when the label is unreadable (then `complete` is always
    /// false).
    pub label: String,
    /// The only condition for releasing the pen: the label is COMPLETE.
    pub complete: bool,
    /// The two segments' reports laid out as one (`book::Ledger::merged`), for the UI to expand.
    pub report: Value,
    /// The reading itself: the ledger as one list, its form, lineage, office and both laws' reports; `None`
    /// when the scan gave no label (then no reading came about).
    pub book: Option<book::Ledger>,
    /// How many ledger entries this pass reconciled.
    pub entries: usize,
    /// Which endpoints did not answer this pass. An empty list does not mean all answered: the offline path
    /// asks no endpoint at all.
    pub unanswered: Vec<String>,
    /// How many endpoints were asked (zero offline).
    pub asked: usize,
    /// Only one endpoint answered a load-bearing read; flagged explicitly.
    pub single_source: bool,
    /// The fragment this pass used, unchanged. First anchors are read on the same basis, so the fragment travels
    /// with the reading; it cannot be derived from the report (which has no anchor set).
    pub fragment: Value,
    /// Whose ledger this pass reconciled: the author of the genesis entry in those bytes. The reading travels
    /// bound to its owner, so no consumer can show one ledger under another person's name (see
    /// `readerx::read`).
    pub root: String,
}

impl Verdict {
    /// The label's closed type. Read from the core's closed table, not by comparing strings in this layer.
    pub fn tag(&self) -> Option<Label> {
        Label::parse(&self.label)
    }

    /// Whether the chain is broken. The write lock depends on this field.
    pub fn broken(&self) -> bool {
        self.tag() == Some(Label::BrokenChain)
    }
}

/// The report's sixteen members (law §8.6: fifteen items; the first has two keys). Keys come from the core's
/// closed type: if the core renames or removes one, this table stops compiling; if the core adds one, the
/// self-check's count catches it.
pub const ITEMS: [Key; 16] = [
    Key::Root,
    Key::Basis,
    Key::Entries,
    Key::Findings,
    Key::Missing,
    Key::Anchored,
    Key::Unanchored,
    Key::Excluded,
    Key::Retired,
    Key::UnknownType,
    Key::Malformed,
    Key::Unproven,
    Key::Void,
    Key::Discarded,
    Key::Continues,
    Key::LabelKey,
];

/// One report item laid out for display. `count` exists only for table items.
pub struct Item {
    pub key: &'static str,
    pub count: Option<usize>,
    /// A one-line reading for the non-table items (root, entries, label).
    pub said: String,
}

/// Lays the report out as sixteen items. A missing item gets no count rather than zero, so "the core did not
/// give this item" and "this item is an empty table" stay distinguishable.
pub fn items(report: &Value) -> Vec<Item> {
    ITEMS
        .into_iter()
        .map(|k| {
            let name = k.as_str();
            match member(report, name) {
                Some(Value::Arr(a)) => Item { key: name, count: Some(a.len()), said: String::new() },
                Some(Value::Str(s)) => Item { key: name, count: None, said: s.clone() },
                Some(Value::Int(n)) => Item { key: name, count: None, said: n.to_string() },
                Some(Value::Obj(m)) => Item { key: name, count: Some(m.len()), said: String::new() },
                Some(other) => Item { key: name, count: None, said: format!("{other:?}") },
                None => Item { key: name, count: None, said: String::new() },
            }
        })
        .collect()
}

/// One item's table from the report (used when listing MISSING / UNPROVEN / VOID / EXCLUDED row by row).
pub fn rows_of(report: &Value, k: Key) -> Vec<Value> {
    match member(report, k.as_str()) {
        Some(Value::Arr(a)) => a.clone(),
        _ => Vec::new(),
    }
}

/// The entry ids one list of a report names (each row the id itself, or a row carrying `entry_id`), lowercase.
/// Over the merged report of a ledger (`book::Ledger::merged`), `UNANCHORED` names every ledger entry of either
/// segment no counted record anchors: the entries a seat may anchor (law §5.7). Retired, excluded and malformed
/// byte strings, and a `zikaron/1` entry signed after the cut, are in none of them.
pub fn entry_ids(report: &Value, k: Key) -> std::collections::BTreeSet<String> {
    rows_of(report, k)
        .iter()
        .filter_map(|r| match r {
            Value::Str(id) => Some(id.to_ascii_lowercase()),
            other => member(other, "entry_id").and_then(|v| v.as_str()).map(str::to_ascii_lowercase),
        })
        .collect()
}

/// Whether `chain` holds the anchor of entry `id` that its signer `by` sent: as the report counts it ([`anchored_on`]),
/// or as a record of its own the trim set aside (law §8.1): a key that handed off and anchors its succession on the next
/// chain of the basis sends after its retirement (law §5.7, §7.4), and that record stands in `DISCARDED`, on chain all
/// the same. Another sender's record in `DISCARDED` says nothing of this seat's anchor.
pub fn held_on(report: &Value, chain: u64, id: &str, by: &str) -> bool {
    if anchored_on(report, chain).contains(&id.to_ascii_lowercase()) {
        return true;
    }
    let text = |row: &Value, k: &str| member(row, k).and_then(|v| v.as_str()).map(str::to_ascii_lowercase);
    matches!(member(report, "discarded"), Some(Value::Arr(rows)) if rows.iter().any(|r| {
        (chain == 0 || matches!(member(r, "chainId"), Some(Value::Int(c)) if *c == chain))
            && text(r, "hash").as_deref() == Some(id.to_ascii_lowercase().as_str())
            && text(r, "sender").as_deref() == Some(by.to_ascii_lowercase().as_str())
    }))
}


/// The ids a report finds anchored on `chain`, of either segment: its `ANCHORED` rows (and, for a continued ledger,
/// those of the report of the ledger it continues) with a record on that chain. An entry anchored on one chain of the
/// basis is not yet on another.
pub fn anchored_on(report: &Value, chain: u64) -> std::collections::BTreeSet<String> {
    // Chain 0 (a row queued while the home named no chain) asks about every chain.
    let on = |row: &Value| matches!(member(row, "anchors"), Some(Value::Arr(rs)) if rs.iter().any(|r| matches!(member(r, "chainId"), Some(Value::Int(c)) if chain == 0 || *c == chain)));
    let mut out = std::collections::BTreeSet::new();
    let mut take = |rows: &[Value]| {
        for r in rows.iter().filter(|r| on(r)) {
            if let Some(id) = member(r, "entry_id").and_then(|v| v.as_str()) {
                out.insert(id.to_ascii_lowercase());
            }
        }
    };
    if let Some(Value::Arr(rows)) = member(report, "anchored") {
        take(rows);
    }
    if let Some(Value::Arr(rows)) = member(report, "continues").and_then(|c| member(c, "report")).and_then(|r| member(r, "anchored")) {
        take(rows);
    }
    out
}

fn member<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Obj(m) => m.iter().find(|(n, _)| n == k).map(|(_, x)| x),
        _ => None,
    }
}

/// An empty basis (law §9.4): `chains`, empty.
fn empty_basis() -> Value {
    Value::Obj(vec![("chains".to_string(), Value::Arr(Vec::new()))])
}

/// A pile that names no single root, as a fault.
fn no_root(n: book::NoRoot) -> Fault {
    match n {
        book::NoRoot::Empty => Fault::known(Known::NoGenesis, "这本账里没有创世条目".to_string()),
        book::NoRoot::Forked(n) => Fault::known(Known::ForkedRoot, crate::lang::filln(crate::lang::Key::Tail079, &[&(n).to_string()])),
    }
}

/// A reading that did not come about, as a fault.
fn unread(u: book::Unread) -> Fault {
    match u {
        book::Unread::Root(n) => no_root(n),
        book::Unread::Fragment => Fault::known(Known::AuditInput, crate::lang::t(crate::lang::Key::Tail080).to_string()),
        book::Unread::Domain(t) => Fault::known(Known::AuditInput, format!("{} · {t}", crate::lang::t(crate::lang::Key::Tail081))),
        book::Unread::NoLabel => Fault::known(Known::AuditInput, crate::lang::t(crate::lang::Key::Tail081).to_string()),
    }
}

/// Root: the one root the pile's geneses name (`book::root_of`: a continued ledger's two geneses name one).
pub fn root_of(items: &[Vec<u8>]) -> Result<String, Fault> {
    book::root_of(items).map_err(no_root)
}

/// The ledger in a pile of bytes that contains this entry (`book::ledger_of`): a grant file carries the issuer's
/// ledger and the chain above it, and the audit input takes one ledger.
pub fn ledger_of(items: &[Vec<u8>], want: &str, author: &str) -> Option<Vec<Vec<u8>>> {
    book::ledger_of(items, want, author)
}

/// Offline reconciliation: a basis naming no chain. Used when the chain is unreachable; the label comes
/// from the core, never guessed here, since "chain not read" and "not on chain" differ and the core's labels
/// tell them apart.
pub fn offline(home: &Home) -> Result<Verdict, Fault> {
    let ledger = home.ledger()?;
    let pile = ledger
        .pile()?;
    ask(&pile.items, &Scanned { anchors: Vec::new(), basis: empty_basis() })
}

/// Offline reconciliation of a set of entries (nothing written; used to reconcile a fetched ledger before it
/// lands).
pub fn offline_items(items: &[Vec<u8>]) -> Result<Verdict, Fault> {
    ask(items, &Scanned { anchors: Vec::new(), basis: empty_basis() })
}

/// Builds the audit input from a scan result and the ledger, and has the core produce the report.
pub fn ask(items: &[Vec<u8>], scanned: &Scanned) -> Result<Verdict, Fault> {
    ask_from(items, &scan::fragment(scanned), Vec::new(), 0, false)
}

/// Like [`ask`], with the fragment given by the caller (the online path has already reconciled the endpoints).
pub fn ask_from(
    items: &[Vec<u8>],
    fragment: &Value,
    unanswered: Vec<String>,
    asked: usize,
    single_source: bool,
) -> Result<Verdict, Fault> {
    let read = book::read(items, fragment).map_err(unread)?;
    let label = read.label.as_str().to_string();
    Ok(Verdict {
        complete: label == complete(),
        label,
        report: read.merged(),
        entries: items.len(),
        root: read.root.clone(),
        book: Some(read),
        unanswered,
        asked,
        single_source,
        fragment: fragment.clone(),
    })
}

/// An audit input, for the places that pass it to the kit crate (`book::input_of`, the one assembly).
///
/// The input is validated as the core reads it: one whose canonical bytes the core's reader refuses (for
/// example a number a node returned past the canonical integer ceiling) is not an audit input, so it is refused
/// by name and nothing (no label, no first-anchor time) is derived from it that the bytes would not give.
pub fn input_of(items: &[Vec<u8>], fragment: &Value) -> Result<Value, Fault> {
    let root = root_of(items)?;
    book::input_of(&root, items, fragment).map_err(unread)
}

/// The reading of a pile under a fragment (`book::read`), for the pages that read anchors beside it.
pub fn read(items: &[Vec<u8>], fragment: &Value) -> Result<book::Ledger, Fault> {
    book::read(items, fragment).map_err(unread)
}

/// The earliest counted anchor that reaches a ledger entry, in full (the shared record check,
/// `zikaron_glue::recordcheck`).
pub use zikaron_glue::recordcheck::FirstAnchor;

/// **Each entry's first-anchor block time**: the earliest block timestamp among the counted anchors that reach
/// it (law §9.5 as the kit law reads it, both segments; `book::Ledger::first`). `None` when the fragment does
/// not audit; entries no anchor reaches are left out.
pub fn first_anchored(items: &[Vec<u8>], fragment: &Value) -> Option<Vec<(String, u64)>> {
    let read = read(items, fragment).ok()?;
    Some(read.first.iter().map(|(id, f)| (id.clone(), f.block_timestamp)).collect())
}

/// **Each entry's first anchor, in full** (`book::Ledger::first`). `None` when the fragment does not audit;
/// entries no anchor reaches are left out.
pub fn first_anchors(items: &[Vec<u8>], fragment: &Value) -> Option<Vec<(String, FirstAnchor)>> {
    let read = read(items, fragment).ok()?;
    Some(read.first.into_iter().collect())
}

/// Names the registry of each first anchor from a scan's side reading (if several, the lowest address).
pub fn name_registry(first: &mut FirstAnchor, emitters: &zikaron_anchor::scan::Emitters) {
    let h32 = |s: &str| -> Option<[u8; 32]> { zikaron::hexfmt::decode(s)?.try_into().ok() };
    let (Some(tx), Some(hash)) = (h32(&first.tx), h32(&first.hash)) else { return };
    if let Some(set) = emitters.get(&(first.chain_id, first.block_number, tx, hash)) {
        first.registry = set.iter().next().map(|a| zikaron::hexfmt::encode(a));
    }
}

/// A fragment with an empty basis (the offline path needs it).
pub fn empty_fragment() -> Value {
    scan::fragment(&Scanned { anchors: Vec::new(), basis: empty_basis() })
}

// ───────────────────────── Basis and the online pass ─────────────────────────

/// The fields of a basis declaration. Filled from the settings page (chain id, endpoints, scan window); the
/// senders are computed from this ledger itself (see [`senders_of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ground {
    pub chain: u64,
    pub registry: Address,
    pub from_block: u64,
    pub to_block: u64,
    /// Sender addresses scanned (hex20, sorted and deduplicated).
    pub senders: Vec<String>,
    /// The basis's other chains (law §9.4: `chains`), each a window of its own: the chains this home anchored on
    /// before (`settings.earlier`), read with the same senders.
    pub earlier: Vec<Window>,
}

/// One more chain of a basis: chain, registry, and the blocks read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub chain: u64,
    pub registry: Address,
    pub from_block: u64,
    pub to_block: u64,
}

impl Ground {
    /// This ground with one chain alone: the anchoring chain (`None`) or one of the others.
    pub fn only(&self, w: Option<&Window>) -> Ground {
        match w {
            None => Ground { earlier: Vec::new(), ..self.clone() },
            Some(w) => Ground { chain: w.chain, registry: w.registry, from_block: w.from_block, to_block: w.to_block, senders: self.senders.clone(), earlier: Vec::new() },
        }
    }
}

/// The senders this ledger declares: the author of every entry in the pile, plus every succession's `to`.
///
/// This is a superset: the audit discards anchor records outside the whole set's lineage and lists them as
/// DISCARDED, so declaring wider only scans more, never counts more. Sorting and deduplicating is required
/// (one scan, one assembly).
pub fn senders_of(items: &[Vec<u8>]) -> Vec<String> {
    zikaron_glue::basis::senders_of(items)
}

/// Lays out a basis (`zikaron_glue::basis`, where the command line lays its out too).
pub fn basis_of(g: &Ground) -> Value {
    let registry = g.registry.hex();
    zikaron_glue::basis::basis_of(&zikaron_glue::basis::Window { chain: g.chain, registry: &registry, from_block: g.from_block, to_block: g.to_block, senders: &g.senders })
}

/// Whether a scan uses this machine's record of already-checked chain facts (`checkedx`). Every scan does,
/// except the grant check page's: that page has no privileges (no key, no disk, no sending), so it reads and
/// writes no local file and asks about every log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facts {
    /// Read the record; an agreed scan adds what its endpoints read alike.
    Local,
    /// Neither read nor write it.
    Bare,
}

impl Facts {
    fn known(self) -> scan::Known {
        match self {
            Facts::Local => crate::checkedx::read(),
            Facts::Bare => scan::Known::default(),
        }
    }
}

/// Scans once without an audit. The succession desk asks how many anchors an address has sent, not for a
/// report.
///
/// Returns one scan's reading. The scan is still the anchoring crate's `scan::run`, and the basis is still
/// validated by the core.
pub struct Scanned1 {
    /// How many anchor records this pass found.
    pub anchors: usize,
    /// How many endpoints were asked.
    pub asked: usize,
    /// This pass's fragment, unchanged. The report built from it gives the anchor status lights a real source;
    /// without it every row read back could only say "recorded, not anchored", which was never verified.
    pub fragment: zikaron::json::Value,
}

pub fn scan_once(eps: &[Endpoint], g: &Ground) -> Result<Scanned1, Fault> {
    scan_once_noting(eps, g).map(|(s, _)| s)
}

/// Like [`scan_once`], also noting which registry each record came from (the scan's side reading).
pub fn scan_once_noting(eps: &[Endpoint], g: &Ground) -> Result<(Scanned1, scan::Emitters), Fault> {
    scan_first(eps, &zikaron::json::canon_bytes(&basis_of(g)))
}

/// One scan of the given basis bytes at each chain's first endpoint: the body of [`scan_once`], shared with
/// the read side across networks (`widex`), whose windows may name several registries.
pub fn scan_first(eps: &[Endpoint], basis_bytes: &[u8]) -> Result<(Scanned1, scan::Emitters), Fault> {
    let mut chains: Vec<u64> = eps.iter().map(|e| e.chain).collect();
    chains.sort_unstable();
    chains.dedup();
    let mut https: Vec<(u64, Box<dyn rpc::Endpoint>)> = Vec::new();
    for c in &chains {
        crate::chainx::speak();
        if let Some(h) = zikaron_send::agree::open_nth(eps, *c, 0) {
            https.push((*c, h));
        }
    }
    if https.is_empty() {
        return Err(Fault::known(Known::NoEndpoint, crate::lang::t(crate::lang::Key::Tail082).to_string()));
    }
    let asked = https.len();
    let mut handed: Vec<(u64, &mut dyn rpc::Endpoint)> = https
        .iter_mut()
        .map(|(c, h)| (*c, &mut **h as &mut dyn rpc::Endpoint))
        .collect();
    // One endpoint per chain: already-checked facts save questions, but nothing this single source reads is
    // added to the record.
    match scan::run_knowing(basis_bytes, &mut handed, &Facts::Local.known()) {
        Ok(Ok((s, emitters, _))) => Ok((Scanned1 { anchors: s.anchors.len(), asked, fragment: scan::fragment(&s) }, emitters)),
        Ok(Err(_)) => Err(Fault::known(Known::AuditInput, crate::lang::t(crate::lang::Key::Tail083).to_string())),
        Err(r) => Err(Fault::scan_refused(Fault::scan_tail(&r), std::slice::from_ref(&r))),
    }
}

/// A scan reconciled by the endpoint rule. Each round scans every chain at its k-th endpoint, and rounds are
/// compared by the endpoint rule (`agree_over`); the single-source flag comes from the endpoints that
/// actually answered. No home, no ledger: this touches only the chain, so the check page (no privileges) and
/// the periodic self-audit share it, each assembling its own ledger half.
pub struct Agreed {
    /// The reconciled fragment, unchanged.
    pub fragment: Value,
    pub unanswered: Vec<String>,
    /// How many endpoints were asked.
    pub asked: usize,
    /// The single-source flag, given by the endpoint rule; this layer does not count.
    pub single_source: bool,
}

/// The two outcomes of a scan: a basis, or the core's validation saying this is not a basis (that no-label
/// result is passed through unchanged).
pub enum Scan {
    Basis(Agreed),
    NoLabel { report: Value, unanswered: Vec<String>, asked: usize },
}

pub fn scan_agreed(eps: &[Endpoint], g: &Ground) -> Result<Scan, Fault> {
    scan_agreed_with(eps, g, Facts::Local)
}

/// [`scan_agreed`], choosing whether this machine's record of checked facts is used ([`Facts`]).
pub fn scan_agreed_with(eps: &[Endpoint], g: &Ground, facts: Facts) -> Result<Scan, Fault> {
    scan_agreed_bytes_with(eps, &zikaron::json::canon_bytes(&basis_of(g)), facts)
}

/// [`scan_agreed`] over the given basis bytes: the read side across networks (`widex`) asks each chain's
/// window this way, which may name several registries.
pub fn scan_agreed_bytes(eps: &[Endpoint], basis_bytes: &[u8]) -> Result<Scan, Fault> {
    scan_agreed_bytes_with(eps, basis_bytes, Facts::Local)
}

/// [`scan_agreed_bytes`], choosing whether this machine's record of checked facts is used ([`Facts`]): the
/// sender's agreed scan (`zikaron_send::agree::scan`, one with the exit gate's), its evidence said here. With
/// [`Facts::Local`], once the endpoints agree, the facts every run read identically on a chain where more than
/// one endpoint answered are added to the record (`checkedx::agreed`); failing to add them only costs extra
/// questions next time, never this scan's answer.
pub fn scan_agreed_bytes_with(eps: &[Endpoint], basis_bytes: &[u8], facts: Facts) -> Result<Scan, Fault> {
    crate::chainx::speak();
    let got = match facts {
        Facts::Local => zikaron_send::agree::scan(eps, basis_bytes, &crate::sendx::Local),
        Facts::Bare => zikaron_send::agree::scan(eps, basis_bytes, &zikaron_send::Bare),
    }?;
    let said = |w: &[zikaron_send::Why]| w.iter().map(crate::chainx::said_of).collect::<Vec<String>>();
    Ok(match got {
        zikaron_send::agree::Scan::Basis(a) => Scan::Basis(Agreed { fragment: a.fragment, unanswered: said(&a.unanswered), asked: a.asked, single_source: a.single_source }),
        zikaron_send::agree::Scan::NoLabel { report, unanswered, asked } => Scan::NoLabel { report, unanswered: said(&unanswered), asked },
    })
}

/// One scan of every chain of the basis, chain by chain (law §9.4): each chain's window read on its own and agreed
/// by its endpoints, the windows read put together into one fragment, whose basis is exactly the chains read. A chain
/// that cannot be read is named in `unanswered` and left out of the basis (a range not read is never an empty
/// result); with no chain read, the first chain's refusal. A basis of one chain is that chain's scan unchanged.
pub fn scan_basis(eps: &[Endpoint], g: &Ground) -> Result<Scan, Fault> {
    if g.earlier.is_empty() {
        return scan_agreed(eps, g);
    }
    let windows: Vec<Ground> = std::iter::once(g.only(None)).chain(g.earlier.iter().map(|w| g.only(Some(w)))).collect();
    let (mut anchors, mut chains, mut unanswered) = (Vec::new(), Vec::new(), Vec::new());
    let (mut asked, mut single_source, mut first) = (0usize, false, None);
    for w in &windows {
        let mine: Vec<Endpoint> = eps.iter().filter(|e| e.chain == w.chain).cloned().collect();
        match scan_agreed(&mine, w) {
            Ok(Scan::Basis(a)) => {
                if let Some(Value::Arr(xs)) = member(&a.fragment, "anchors") {
                    anchors.extend(xs.iter().cloned());
                }
                if let Some(Value::Arr(xs)) = member(&a.fragment, "basis").and_then(|b| member(b, "chains")) {
                    chains.extend(xs.iter().cloned());
                }
                asked += a.asked;
                single_source |= a.single_source;
                unanswered.extend(a.unanswered);
            }
            Ok(nolabel @ Scan::NoLabel { .. }) => return Ok(nolabel),
            Err(f) => {
                unanswered.push(format!("chainId={} {}", w.chain, f.evidence()));
                first.get_or_insert(f);
            }
        }
    }
    if chains.is_empty() {
        return Err(first.unwrap_or_else(|| Fault::known(Known::NoEndpoint, String::new())));
    }
    let fragment = Value::Obj(vec![("anchors".to_string(), Value::Arr(anchors)), ("basis".to_string(), Value::Obj(vec![("chains".to_string(), Value::Arr(chains))]))]);
    Ok(Scan::Basis(Agreed { fragment, unanswered, asked, single_source }))
}

pub fn online(home: &Home, eps: &[Endpoint], g: &Ground) -> Result<Verdict, Fault> {
    // Public functions of a component emit its trace mark, so direct calls that bypass `apply` (tests, the
    // CLI) are traced too.
    crate::trace::mark(crate::feature::Feature::W2);
    if eps.is_empty() {
        return Err(Fault::known(Known::NoEndpoint, crate::lang::t(crate::lang::Key::Tail021).to_string()));
    }
    let ledger = home.ledger()?;
    let pile = ledger
        .pile()?;
    match scan_basis(eps, g)? {
        Scan::NoLabel { report, unanswered, asked } => Ok(Verdict {
            label: String::new(),
            complete: false,
            report,
            entries: pile.items.len(),
            unanswered,
            asked,
            single_source: true,
            fragment: empty_fragment(),
            root: root_of(&pile.items).unwrap_or_default(),
            book: None,
        }),
        Scan::Basis(a) => ask_from(&pile.items, &a.fragment, a.unanswered, a.asked, a.single_source),
    }
}

/// What the last reconciliation or self-audit said of this ledger, as the pen: shown, never a write gate (the write
/// gates are on disk, `zikaron_send::shut::check`: a restored home not fetched, or anchors on chain this ledger lacks,
/// hold the home's read-only mark).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pen {
    /// The label was COMPLETE (or none was read yet).
    Granted,
    /// The label was not COMPLETE.
    Held,
}

impl Pen {
    pub fn as_str(self) -> &'static str {
        match self {
            Pen::Granted => "granted",
            Pen::Held => "held",
        }
    }

    pub fn writable(self) -> bool {
        matches!(self, Pen::Granted)
    }
}

#[cfg(test)]
mod held_on_tests {
    /// A key that handed off anchors its succession on the second chain after its retirement: that record is set aside
    /// and the chain still holds it, for the signer's record alone. Guards: whoever hands a ledger on with two chains in
    /// its basis (the change never ends, the queue row never leaves).
    #[test]
    fn a_retired_keys_own_record_is_on_chain() {
        let report = zikaron::json::parse(br#"{"anchored":[{"anchors":[{"chainId":7}],"entry_id":"0xab"}],"discarded":[{"chainId":9,"hash":"0xab","sender":"0x01"},{"chainId":8,"hash":"0xab","sender":"0x02"}]}"#).ok().expect("json");
        assert!(super::held_on(&report, 7, "0xAB", "0x01"), "in the report");
        assert!(super::held_on(&report, 9, "0xab", "0x01"), "set aside, its signer's");
        assert!(!super::held_on(&report, 8, "0xab", "0x01"), "set aside, another sender's");
        assert!(!super::held_on(&report, 10, "0xab", "0x01"), "not on that chain");
        assert!(!super::held_on(&report, 9, "0xcd", "0x01"), "another entry");
    }
}
