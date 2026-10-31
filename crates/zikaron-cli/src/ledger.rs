//! Ledger directory access without any direct disk write. Open, append, read the pile and read by name all go
//! through the storage crate's `LedgerDir`; entry names through its `EntryName::parse` (64 lowercase hex, no
//! other shape can be built).
//!
//! The lineage questions (who is the root, which entry to follow, which entries are the ledger's) are not judged
//! here either: the one ledger reading (`zikaron_glue::book`, both segments of a ledger continued from
//! `zikaron/1`) answers them. The shell only picks the highest seq of the `zikaron/2` segment; when that is not
//! unique (a fork) it says so and does not guess.

use crate::codes::Reason;
use zikaron::hexfmt;
use zikaron::json::Value;
use zikaron_glue::book::{self, Entry};
use zikaron_store::codes::Trouble;
use zikaron_store::layout::EntryName;
use zikaron_store::ledger::{LedgerDir, Stored};

/// Open an existing ledger directory.
pub fn open(root: &str) -> Result<LedgerDir, Trouble> {
    crate::seam();
    LedgerDir::open(root)
}

/// Open a ledger directory, creating it when missing (`init` takes this path).
pub fn open_or_create(root: &str) -> Result<LedgerDir, Trouble> {
    crate::seam();
    LedgerDir::open_or_create(root)
}

/// Append an entry. The file name is the 64-hex entry id (without `0x`), through the storage crate's only
/// constructor.
pub fn append(dir: &LedgerDir, entry: &Entry, bytes: &[u8]) -> Result<Stored, Trouble> {
    crate::seam();
    let hex = entry.id_hex();
    let name = match EntryName::parse(hex.trim_start_matches("0x")) {
        Some(n) => n,
        // An id is a 32-byte sha256 whose hex is always 64 lowercase digits, so this branch is unreachable;
        // if it were reached, the storage crate's naming rule would decide, reported with its own code.
        None => return Err(Trouble::named(zikaron_store::codes::Code::BadName, hex)),
    };
    dir.append(&name, bytes)
}

/// The strict read's bytes are the audit pile.
pub fn pile(dir: &LedgerDir) -> Result<Vec<Vec<u8>>, Trouble> {
    crate::seam();
    let items = dir.pile()?.items;
    refuse_sealed(&dir.root().to_string_lossy(), &items);
    Ok(items)
}

/// The sentence said when refusing a sealed ledger, in the language of the lines for people
/// ([`crate::out::lang`]). One name, one home.
pub fn sealed_said() -> &'static str {
    crate::out::Said::Sealed.text()
}

/// A ledger ZIKARON Desk keeps is sealed local data, and the command line holds no passcode: it reads such a
/// ledger as the app does while locked, refused by the existing unreadable reason, naming "locked".
/// `subject` is the ledger read (its path), named on the first stderr line.
pub fn refuse_sealed(subject: &str, items: &[Vec<u8>]) {
    if items.iter().any(|b| zikaron_glue::sealed::is_sealed(b)) {
        crate::out::misuse(crate::codes::Reason::Unreadable, crate::out::typed(subject), crate::out::Said::Sealed);
    }
}

/// Transport spelling of the pile: `0x` plus an even number of lowercase hex, one per item (HARNESS `audit`
/// input).
pub fn pile_hex(items: &[Vec<u8>]) -> Vec<String> {
    items.iter().map(|b| hexfmt::encode(b)).collect()
}

/// A basis (law §9.4) naming no chain: what an offline reading declares.
pub fn empty_basis() -> Value {
    book::empty_fragment().member("basis").cloned().unwrap_or(Value::Null)
}

/// The root a pile names (`book::root_of`: a continued ledger's two geneses name one).
pub fn root_of(items: &[Vec<u8>]) -> Result<String, Reason> {
    crate::seam();
    book::root_of(items).map_err(|n| match n {
        book::NoRoot::Empty => Reason::TipAbsent,
        book::NoRoot::Forked(_) => Reason::TipForked,
    })
}

/// The ledger read offline under `root` (`book::read_under`).
pub fn read(root: &str, items: &[Vec<u8>]) -> Result<book::Ledger, Reason> {
    crate::seam();
    book::read_under(root, items, &book::empty_fragment()).map_err(|_| Reason::TipAbsent)
}

/// Ledger entries, both segments as one list (the one reading). [`tip`] and the retraction writing rule ask this
/// same question.
pub fn entries(root: &str, items: &[Vec<u8>]) -> Result<Vec<Entry>, Reason> {
    Ok(read(root, items)?.entries)
}

/// The tip: the `seq` and `prev` of the next entry (`book::tip`, every writer's one). A forked lineage is
/// `E_TIP_FORKED`; a ledger of `zikaron/1` entries alone has not moved (`E_NOT_MOVED`).
pub fn tip(root: &str, items: &[Vec<u8>]) -> Result<(u64, String), Reason> {
    crate::seam();
    book::tip(root, items).map_err(reason_of)
}

/// What writing `candidate` would newly break (`book::new_findings`, every writer's one gate): the chain findings
/// only the pile with the candidate has, each as its name. The root is the one the writer names (`--root`) when
/// given; otherwise the pile's own, and a pile that would hold two roots is `E_TIP_FORKED`.
pub fn new_findings(items: &[Vec<u8>], candidate: &[u8], named: Option<&str>) -> Result<Vec<String>, Reason> {
    crate::seam();
    book::new_findings(items, candidate, named).map_err(reason_of)
}

fn reason_of(n: book::NoTip) -> Reason {
    match n {
        book::NoTip::Absent => Reason::TipAbsent,
        book::NoTip::Forked => Reason::TipForked,
        book::NoTip::NotMoved => Reason::NotMoved,
    }
}

/// Why a read-only verb could not read what `--ledger` names.
pub enum ReadRefused {
    /// A ledger directory the storage crate refused (its own code).
    Ledger(Trouble),
    /// A record package the kit core judged invalid (its verdict token and subject).
    Kit(String, Option<String>),
    /// A mirror bundle whose manifest is not this kind or shape (what it says, as `kind/version`), or does
    /// not read.
    Mirror(String),
    /// A file of the bundle or package that does not read (its path).
    Unreadable(String),
    /// A record package in one file that does not read as one (the layout's code and subject).
    File(zikaron_glue::container::Bad),
    /// A home the desktop keeps sealed, refused on the way in (the credential, another machine's mark, a file
    /// that does not open: the sealed layer's code).
    Sealed(zikaron_seal::Trouble),
    /// A record package addressed to one key: it is opened to be verified (`kit-verify`), not read here.
    Addressed,
}

/// What a read-only verb reads at `path` (`audit`, and through it `check-grant` and `chain-check`;
/// `show --entry`): a mirror bundle by its manifest, read by the names the app writes it with
/// (`zikaron_glue::mirror`: each listed entry from the entries room); a record package (a disclosure kit), a
/// folder or one file (read out first, `zikaron_glue::read::unpack`), once the kit core verifies it
/// under the law its manifest names (`book::kit_verdict`), the entries in its entries room; the ledger of a home the desktop keeps sealed, with
/// this machine's credential (`sealed::read`, at `now`); a package addressed to one key refused by name (it opens
/// for `kit-verify` alone); anything else as a ledger directory, strictly. Whether
/// each entry is an entry is the core's call, in the audit. Writing verbs and `init` never come here.
pub fn read_any(path: &str, now: u64) -> Result<Vec<Vec<u8>>, ReadRefused> {
    crate::seam();
    let at = std::path::Path::new(path);
    if crate::sealed::is_home(path) {
        return crate::sealed::read(path, now).map(|r| r.items).map_err(ReadRefused::Sealed);
    }
    // A package addressed to one key is opened only to be verified (`kit-verify`); here it is refused by name.
    if zikaron_glue::addressed::is_addressed_at(at) {
        return Err(ReadRefused::Addressed);
    }
    // A package in one file is read out into a folder first (removed when this returns).
    let unpacked = if zikaron_glue::container::is_container_at(at) { Some(zikaron_glue::read::unpack(at).map_err(ReadRefused::File)?) } else { None };
    let dir = unpacked.as_ref().map(|u| u.dir.as_path()).unwrap_or(at);
    if zikaron_glue::mirror::is_bundle(dir) {
        return zikaron_glue::mirror::entries(dir).map_err(|t| match t {
            zikaron_glue::mirror::ReadTrouble::Unreadable(p) => ReadRefused::Unreadable(p),
            zikaron_glue::mirror::ReadTrouble::NotJson(x) | zikaron_glue::mirror::ReadTrouble::NotThisKind(x) | zikaron_glue::mirror::ReadTrouble::NotAnEntryName(x) => ReadRefused::Mirror(x),
        });
    }
    if zikaron_glue::read::is_kit(dir) {
        // Under the law its manifest names (`zikaron_glue::book::kit_verdict`).
        if let Err((verdict, subject)) = book::kit_verdict(dir) {
            return Err(ReadRefused::Kit(verdict, subject));
        }
        return zikaron_glue::read::kit_entries(dir).map_err(ReadRefused::Unreadable);
    }
    let d = open(path).map_err(ReadRefused::Ledger)?;
    pile(&d).map_err(ReadRefused::Ledger)
}

