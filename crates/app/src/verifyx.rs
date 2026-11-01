//! Record verifier. Drop in a disclosure kit or raw bytes for kit verification and anchor review, and name a
//! record to look for; every mismatch is listed individually.
//!
//! Each has its own owner:
//!
//! 1. Kit verification belongs to the kit crate, under the law the manifest names (`zikaron_kit::v2::dispatch`:
//!    `zikaron.kit/2` §4.4, or `zikaron.kit/1` for a package of 0.1.x; the manifest must match the bytes one by
//!    one, or the kit is refused). This layer reads no manifest and compares no hash;
//!    it shows the kit crate's verdict and subject unchanged.
//! 2. Anchor review belongs to the anchoring crate (anchor scan, endpoint rule) and the one ledger reading
//!    (`zikaron_glue::book`, both segments). It takes the same path as the self-audit (`auditx::ask_from`), and
//!    the lineage is computed from the bytes themselves.
//! 3. Whether the named record is among the bytes: a `history` whose `content` is it ([`work_present`]).
//!
//! "Which file's hash does not match, which entry's signature fails" is one line each, with its subject; a
//! failed kit verification carries the kit crate's verdict. The mismatch list is built only in
//! [`mismatches`], and every reader uses that list.
//!
//! Raw bytes are entry files in a directory (names recognized by the store crate's `layout`) or a single
//! entry file. Files that cannot be read as entries are listed individually (`Rejected`), never skipped
//! silently: the other-ledger reader skipping them is its honest state ("bytes not seen"); the verifier's
//! honest state is showing the refusals.

use crate::fault::{Fault, Known};
use std::path::{Path, PathBuf};
use zikaron::json::Value;

/// What was dropped in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A disclosure kit (a directory with `manifest.json`).
    Kit(PathBuf),
    /// Raw bytes: a directory or a file.
    Bytes(PathBuf),
    /// A single-file bundle (grant file, `grantfilex`).
    File(PathBuf),
    /// A record package sealed to one key (`zikaron_glue::addressed`): opened on the verify page only, with this
    /// machine's identities (`addressedx::open`); everywhere else refused by name.
    Addressed(PathBuf),
    /// A publish address (`https://`, `fetchx`): fetched file by file from its manifest.
    Remote(crate::fetchx::Base),
}

impl Source {
    /// Where this came from (path or address), for the UI's "from …" line.
    pub fn said(&self) -> String {
        match self {
            Source::Kit(p) | Source::Bytes(p) | Source::File(p) | Source::Addressed(p) => p.display().to_string(),
            Source::Remote(b) => b.as_str().to_string(),
        }
    }
}

/// Recognize a path. Anything unrecognized is an error, so a nonexistent path is never verified. An
/// `http(s)://` address is the publish-address form (https only, anything else refused); a file starting
/// with the single-file bundle magic is a grant file.
pub fn source_of(path: &str) -> Result<Source, Fault> {
    // Public functions emit their trace mark, so direct calls that bypass `apply` (tests, CLI) are traced
    // too.
    crate::trace::mark(crate::feature::Feature::D2);
    let p = Path::new(path.trim());
    if path.trim().is_empty() {
        return Err(Fault::known(Known::FieldMissing, crate::lang::t(crate::lang::Key::Tail222).to_string()));
    }
    if crate::fetchx::is_address(path) {
        return Ok(Source::Remote(crate::fetchx::base_of(path)?));
    }
    let md = std::fs::symlink_metadata(p).map_err(|e| crate::fault::classify(&e, &p.display().to_string()).at_place(path.trim()))?;
    if md.is_dir() {
        if p.join(zikaron_glue::names::MANIFEST).is_file() {
            Ok(Source::Kit(p.to_path_buf()))
        } else {
            Ok(Source::Bytes(p.to_path_buf()))
        }
    } else if md.is_file() && crate::grantfilex::is_grant_file(p) {
        Ok(Source::File(p.to_path_buf()))
    } else if md.is_file() && zikaron_glue::addressed::is_addressed_at(p) {
        Ok(Source::Addressed(p.to_path_buf()))
    } else if md.is_file() {
        Ok(Source::Bytes(p.to_path_buf()))
    } else {
        Err(Fault::known(Known::NotAdoptable, crate::lang::filln(crate::lang::Key::Tail027, &[&(p.display()).to_string()])).at_place(path.trim()))
    }
}

/// A file that could not be read as an entry, with the reason (`why`: the core's token unchanged, kept as
/// evidence for details and the log). The UI text comes from `say`, never from `why`: law refusals use the
/// token-to-text table (`fault::entry_token_say`); a refusal that is a fault uses that fault's own text; one
/// with neither says the file could not be read and that the reason is under details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected {
    pub file: String,
    pub why: String,
    pub say: Option<crate::lang::Key>,
}

impl Rejected {
    /// The law refused this file (the core's token).
    pub fn token(file: impl Into<String>, t: zikaron::tokens::Token) -> Rejected {
        Rejected { file: file.into(), why: format!("{t:?}"), say: Some(crate::fault::entry_token_say(t)) }
    }

    /// This file could not be read (or another refusal whose text is already plain).
    pub fn plain(file: impl Into<String>, why: impl Into<String>) -> Rejected {
        Rejected { file: file.into(), why: why.into(), say: None }
    }

    /// Refused by a fault: `why` is its evidence, the text is the fault's own.
    pub fn of_fault(file: impl Into<String>, f: &Fault) -> Rejected {
        Rejected { file: file.into(), why: format!("{} · {}", f.said(), f.tail()), say: f.what_key() }
    }

    /// The system could not read this file or folder: `why` is the error kind, the text the classified fault's.
    pub fn io(file: impl Into<String>, e: &std::io::Error) -> Rejected {
        let file = file.into();
        let say = crate::fault::classify(e, &file).what_key();
        Rejected { file, why: e.kind().to_string(), say }
    }

    /// The UI text: from the table, never the evidence.
    pub fn human(&self) -> String {
        crate::lang::t(self.say.unwrap_or(crate::lang::Key::CheckRejectedUnsaid)).to_string()
    }
}

/// Read raw bytes. A directory is walked (only names matching the store crate's entry names count); a file
/// is that one file. Each goes through the core's thirteen steps: passes go to `entries`, failures to
/// `rejected`. Both empty is an error: nothing to verify.
pub fn entries_of(p: &Path) -> Result<(Vec<Vec<u8>>, Vec<Rejected>), Fault> {
    let mut good: Vec<Vec<u8>> = Vec::new();
    let mut bad: Vec<Rejected> = Vec::new();
    let md = std::fs::symlink_metadata(p).map_err(|e| crate::fault::classify(&e, &p.display().to_string()))?;
    let mut files: Vec<PathBuf> = Vec::new();
    if md.is_file() {
        files.push(p.to_path_buf());
    } else {
        let mut stack = vec![p.to_path_buf()];
        while let Some(at) = stack.pop() {
            let listing = match std::fs::read_dir(&at) {
                Ok(l) => l,
                Err(e) => {
                    // An unreadable directory must be reported: skipping it would mean judging green on a subset.
                    bad.push(Rejected::io(at.display().to_string(), &e));
                    continue;
                }
            };
            let mut names: Vec<PathBuf> = listing.filter_map(|e| e.ok().map(|e| e.path())).collect();
            names.sort();
            for q in names {
                let m = match std::fs::symlink_metadata(&q) {
                    Ok(m) => m,
                    Err(e) => {
                        bad.push(Rejected::io(q.display().to_string(), &e));
                        continue;
                    }
                };
                if m.is_dir() {
                    stack.push(q);
                    continue;
                }
                if !m.is_file() {
                    continue;
                }
                let name = q.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                if zikaron_store::layout::parse_entry_file(&name).is_some() {
                    files.push(q);
                }
            }
        }
    }
    for f in files {
        let bytes = std::fs::read(&f).map_err(|e| crate::fault::classify(&e, &f.display().to_string()))?;
        // A sealed file is this machine's own local data: opened under the local data key (while unlocked)
        // and judged by its plain bytes; one that does not open is reported with the reason, never skipped.
        let bytes = if crate::local::is_sealed(&bytes) {
            let name = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            match crate::keybox::local_key().and_then(|k| crate::local::open_with(&k, &crate::local::expect_entry(f.parent().unwrap_or(&f))?, &bytes, &name)) {
                Ok(plain) => plain,
                Err(e) => {
                    bad.push(Rejected::of_fault(f.display().to_string(), &e));
                    continue;
                }
            }
        } else {
            bytes
        };
        match zikaron_glue::book::check(&bytes) {
            Ok(_) => good.push(bytes),
            Err(t) => bad.push(Rejected::token(f.display().to_string(), t)),
        }
    }
    if good.is_empty() && bad.is_empty() {
        return Err(Fault::known(Known::NoBytes, p.display().to_string()));
    }
    Ok((good, bad))
}

/// Entries in a disclosure kit, following the kit's own manifest (the `entries` table, one id per row), each
/// at `entries/<id without 0x>.zk1` (kit law §7.3's file naming). Manifest keys, directory names and suffixes
/// come from the glue crate's `names` (shared with the kit writer); no literal is spelled here. Each goes
/// through the core's thirteen steps: passes go to `entries`, failures to `rejected`; rows the manifest lists
/// but the disk lacks are rejected too.
pub fn kit_entries(dir: &Path) -> Result<(Vec<Vec<u8>>, Vec<Rejected>), Fault> {
    use zikaron_glue::names::{Field, ENTRIES_DIR, ENTRY_SUFFIX, MANIFEST};
    let m = dir.join(MANIFEST);
    let raw = std::fs::read(&m).map_err(|e| crate::fault::classify(&e, &m.display().to_string()))?;
    let v = zikaron::json::parse(&raw)
        .map_err(|t| Fault::known(Known::KitRefused, format!("{}:{t:?}", m.display())))?;
    let ids: Vec<String> = match &v {
        Value::Obj(ms) => ms
            .iter()
            .find(|(k, _)| k == Field::Entries.as_str())
            .and_then(|(_, x)| match x {
                Value::Arr(a) => Some(a.iter().filter_map(|i| match i {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                }).collect()),
                _ => None,
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut good: Vec<Vec<u8>> = Vec::new();
    let mut bad: Vec<Rejected> = Vec::new();
    for id in ids {
        let f = dir.join(ENTRIES_DIR).join(format!("{}{ENTRY_SUFFIX}", id.trim_start_matches("0x")));
        match std::fs::read(&f) {
            Ok(bytes) => match zikaron_glue::book::check(&bytes) {
                Ok(_) => good.push(bytes),
                Err(t) => bad.push(Rejected::token(f.display().to_string(), t)),
            },
            Err(e) => bad.push(Rejected::io(f.display().to_string(), &e)),
        }
    }
    if good.is_empty() && bad.is_empty() {
        return Err(Fault::known(Known::NoBytes, dir.display().to_string()));
    }
    Ok((good, bad))
}

/// Entries in a file list that passed kit verification: each item under `entries/` goes through the core's
/// thirteen steps; passes are returned, failures listed.
pub fn entries_of_pairs(pairs: &[(String, Vec<u8>)]) -> (Vec<Vec<u8>>, Vec<Rejected>) {
    let dir = format!("{}/", zikaron_glue::names::ENTRIES_DIR);
    let mut good: Vec<Vec<u8>> = Vec::new();
    let mut bad: Vec<Rejected> = Vec::new();
    for (p, b) in pairs.iter().filter(|(p, _)| p.starts_with(&dir)) {
        match zikaron_glue::book::check(b) {
            Ok(_) => good.push(b.clone()),
            Err(t) => bad.push(Rejected::token(p.clone(), t)),
        }
    }
    (good, bad)
}

/// Kit verification for a file list (single-file bundles and fetched kits); same verdict as
/// [`verify_kit_at`].
pub fn kit_facts_of(pairs: &[(String, Vec<u8>)]) -> KitFacts {
    let en: zikaron_kit::v2::kit::Enumeration = pairs.iter().cloned().collect();
    facts(zikaron_kit::v2::dispatch::read_kit(&en))
}

/// Bytes at a path. An empty string means "not given" (`Ok` with no entries); given but unreadable is an
/// error, never silently empty (`unwrap_or_default` would read "unreadable" as "no bytes").
pub fn bytes_or_none(typed: &str) -> Result<Vec<Vec<u8>>, Fault> {
    Ok(bytes_named(typed)?.0)
}

/// As [`bytes_or_none`], also returning the files that could not be read as entries.
pub fn bytes_named(typed: &str) -> Result<(Vec<Vec<u8>>, Vec<Rejected>), Fault> {
    if typed.trim().is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // Any error reading a named place includes that place as a value.
    source_of(typed).and_then(|s| bytes_at(&s)).map_err(|f| f.at_place(typed.trim()))
}

/// Bytes at a path: a kit is read by its manifest, raw bytes by the store crate's names. The diligence desk
/// and the verifier share this.
pub fn bytes_at(source: &Source) -> Result<(Vec<Vec<u8>>, Vec<Rejected>), Fault> {
    match source {
        Source::Kit(d) => kit_entries(d),
        // One file: a record package is read as its folder is; a grant package, or a file that does not read out, by the
        // grant file's reading, which says what it is.
        Source::File(p) => match zikaron_glue::read::unpack(p) {
            Ok(out) if !out.dir.join(zikaron_glue::names::FILES_DIR).join(zikaron_glue::grantfile::CODE_FILE).is_file() => kit_entries(&out.dir),
            _ => Ok((crate::grantfilex::open(p)?.ledger, Vec::new())),
        },
        Source::Remote(b) => Ok(entries_of_pairs(&crate::fetchx::fetch_kit(b)?.pairs)),
        Source::Bytes(p) => entries_of(p),
        // A sealed package is opened on the verify page alone: where someone else's material is read (their ledger,
        // due diligence, a hop, the grant vault) it is refused by name, never read as bytes that do not read.
        Source::Addressed(p) => Err(Fault::known(Known::AddressedElsewhere, p.display().to_string())),
    }
}

/// Kit verification result: the kit crate's verdict unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitFacts {
    pub ok: bool,
    pub entries: usize,
    pub files: usize,
    pub proofs: usize,
    pub kit_id: String,
    /// On failure, the kit crate's verdict (token) and subject; empty on success.
    pub verdict: String,
    pub subject: String,
    /// On success, the entries the manifest lists that fail the law (path, token).
    pub invalid: Vec<(String, String)>,
}

/// Kit verification, delegated to the kit crate; no hash is compared here.
pub fn verify_kit_at(dir: &Path) -> KitFacts {
    // Public functions emit their trace mark, so direct calls that bypass `apply` (tests, CLI) are traced
    // too.
    crate::trace::mark(crate::feature::Feature::D2);
    facts(zikaron_kit::v2::dispatch::read_kit_dir(dir))
}

/// The kit crate's verdict under the law the manifest names (`zikaron_kit::v2::dispatch`: a `zikaron.kit/1`
/// manifest by that law, read only; every other by `zikaron.kit/2`), unchanged.
fn facts(v: zikaron_kit::v2::dispatch::KitReading) -> KitFacts {
    use zikaron_kit::v2::dispatch::KitReading;
    use zikaron_kit::v2::kit::KitVerdict as V2;
    match v {
        KitReading::Kit1(v) => facts_v1(v),
        KitReading::Kit2(V2::Ok { kit_id, entries, files, invalid, .. }) => KitFacts {
            ok: true,
            entries,
            files,
            proofs: 0,
            kit_id,
            verdict: String::new(),
            subject: String::new(),
            invalid: invalid.into_iter().map(|(p, t)| (p, format!("{t:?}"))).collect(),
        },
        KitReading::Kit2(V2::Fail { token, subject }) => KitFacts {
            ok: false,
            entries: 0,
            files: 0,
            proofs: 0,
            kit_id: String::new(),
            verdict: token.as_str().to_string(),
            subject: subject.unwrap_or_default(),
            invalid: Vec::new(),
        },
    }
}

fn facts_v1(v: zikaron_kit::kitdir::KitVerdict) -> KitFacts {
    match v {
        zikaron_kit::kitdir::KitVerdict::Ok { entries, files, proofs, invalid, kit_id } => KitFacts {
            ok: true,
            entries,
            files,
            proofs,
            kit_id: zikaron::hexfmt::encode(&kit_id),
            verdict: String::new(),
            subject: String::new(),
            invalid: invalid.into_iter().map(|(p, t)| (p, format!("{t:?}"))).collect(),
        },
        zikaron_kit::kitdir::KitVerdict::Fail { verdict, subject } => KitFacts {
            ok: false,
            entries: 0,
            files: 0,
            proofs: 0,
            kit_id: String::new(),
            verdict: verdict.as_str().to_string(),
            subject: subject.unwrap_or_default(),
            invalid: Vec::new(),
        },
    }
}

/// The original file of a record in the package, and whether the record is anchored, as decided by the shared
/// record check (`zikaron_glue::recordcheck`, which the command line's `kit-verify` uses too).
pub use zikaron_glue::recordcheck::{contents_of, originals_in_dir, originals_in_pairs, OnChain, Original};

/// The originals a package holds (`zikaron_glue::extract::originals_in_dir`) as the record check takes them: (content,
/// fingerprint bytes).
pub fn originals_of(held: &[(zikaron_glue::extract::Original, Option<Vec<u8>>)]) -> Vec<(String, Option<Vec<u8>>)> {
    held.iter().map(|(o, b)| (o.content.clone(), b.clone())).collect()
}

/// One row of record package verification: one record (`history`), as the shared check reports it, plus the
/// record's name for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordRow {
    /// Entry id (record hash).
    pub id: String,
    /// This record's `content` (hex32, lowercase).
    pub content: String,
    /// The record's name (the note of the entry that anchored it), when it has one.
    pub name: Option<String>,
    pub original: Original,
    pub chain: OnChain,
    /// The first anchor reaching it, in full (the same reading as `chain`'s time); `None` when not anchored or
    /// not read.
    pub first: Option<crate::auditx::FirstAnchor>,
}

/// Verify a record package record by record (`zikaron_glue::recordcheck::records`, on the first anchors of the one
/// reading of these entries under `fragment` when the chain was read), each row given the record's name.
pub fn records(bytes: &[Vec<u8>], originals: &[(String, Option<Vec<u8>>)], fragment: Option<&Value>) -> Vec<RecordRow> {
    crate::trace::mark(crate::feature::Feature::D2);
    let first = fragment.and_then(|f| crate::auditx::read(bytes, f).ok()).map(|r| r.first);
    let read = first.as_ref();
    let names: Vec<(String, Option<String>)> =
        bytes.iter().filter_map(|b| zikaron_glue::book::check(b).ok()).map(|e| (e.id_hex(), crate::ledgerx::facts_of(&e).note)).collect();
    zikaron_glue::recordcheck::records(bytes, originals, read)
        .into_iter()
        .map(|r| RecordRow {
            name: names.iter().find(|(id, _)| *id == r.id).and_then(|(_, n)| n.clone()),
            id: r.id,
            content: r.content,
            original: r.original,
            chain: r.chain,
            first: r.first,
        })
        .collect()
}

/// Anchor review result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorReview {
    pub label: String,
    pub anchors: usize,
    pub asked: usize,
    /// The ids the report lists as UNANCHORED, when this pass read every network it was to read.
    pub unanchored: Vec<String>,
    pub anchored: usize,
    /// The ids the report lists as UNANCHORED when this pass left a network out ([`unread_where_missed`]): their
    /// anchor may be on the chain not read, so they are not called unanchored.
    pub unread: Vec<String>,
}

/// A pass that left a network out (unreachable, fingerprint mismatch) cannot say a record it did not reach is
/// not anchored: its anchor may be on the network not read. So with any network missed, every record row read
/// "not anchored" reads "chain not read", and the review's unanchored ids move to `unread`. A pass that read
/// every network it was to read (always so with no read-only network) is left exactly as it is.
pub fn unread_where_missed(missed: &[crate::widex::Missed], review: &mut Result<AnchorReview, String>, records: &mut [RecordRow]) {
    if missed.is_empty() {
        return;
    }
    if let Ok(r) = review.as_mut() {
        r.unread.append(&mut r.unanchored);
    }
    for row in records.iter_mut().filter(|row| row.chain == OnChain::NotAnchored) {
        row.chain = OnChain::Unread;
    }
}

/// What a grant package verified on the verify page says (`zikaron.kit/2` §5, §7.5): the package's own verdict,
/// the chain check of the grant it carries, and whether it delivers the original of the grant's work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantRead {
    /// `Ok` on `GP_OK`; else the package's verdict token (a kit verdict, a badge token, an `E_GP_*` name) and subject.
    pub package: Result<(), (String, Option<String>)>,
    /// The chain check's verdict (`GREEN`, `PARTIAL`, `FAIL`), when the package opened.
    pub verdict: Option<String>,
    /// The tokens of the checks that failed, hop by hop, and the chain's own token when it names one.
    pub failed: Vec<String>,
    /// Whether the package delivers an original (`contents` not empty; §5.2 step 6 matched each to the grant's work).
    pub delivers: bool,
    /// Whether a hop's issuer ledger as carried is behind the succession book (`readerx::behind_book`), so it was not
    /// judged from.
    pub behind: bool,
}

/// The grant check of a grant package given as an enumeration (`None` for one that carries no grant code): the
/// package opened by the one reading every end reads it with (`zikaron_glue::grantfile::open_pairs`), each hop read
/// under its issuer's ledger as the package carries it with this pass's chain reading (`fragment`; `None` when no
/// chain was read, so a check that needs the chain is unknown; a ledger copy behind the succession book as `book` reads
/// it is not judged from), and the chain checked as the kit core checks it (§7.5) at `now`.
pub fn grant_read(pairs: &[(String, Vec<u8>)], fragment: Option<&Value>, now: Option<u64>, book: &dyn Fn(&str) -> Option<String>) -> Option<GrantRead> {
    use zikaron_glue::grantfile::Refused;
    if !zikaron_glue::grantfile::is_package(pairs) {
        return None;
    }
    let o = match zikaron_glue::grantfile::open_pairs(pairs) {
        Ok(o) => o,
        Err(r) => {
            let (t, sub) = match r {
                Refused::Kit(t, s) | Refused::Package(t, s) => (t, s),
                Refused::NoCode(at) => ("E_GRANT_FILE_CODE".to_string(), Some(at)),
                Refused::Uncarried(id) => ("E_GRANT_FILE_CHAIN".to_string(), Some(id)),
                Refused::Code(d) => (d.token.as_str().to_string(), d.index.map(|i| i.to_string())),
                Refused::Shape(b) => (b.code().to_string(), Some(b.subject())),
            };
            return Some(GrantRead { package: Err((t, sub)), verdict: None, failed: Vec::new(), delivers: false, behind: false });
        }
    };
    let mut behind = false;
    let hops: Vec<(Vec<u8>, Option<Value>)> = o
        .hops
        .iter()
        .map(|h| {
            // The issuer's ledger as the package carries it; a copy behind the succession book is no ground to judge
            // from (`readerx::behind_book`).
            let pile = zikaron_glue::book::check(h).ok().and_then(|e| crate::auditx::ledger_of(&o.ledger, &e.id_hex(), &e.author));
            let late = pile.as_ref().is_some_and(|p| crate::auditx::root_of(p).ok().is_some_and(|r| crate::readerx::behind_book(p, book(&r).as_deref())));
            behind |= late;
            let pile = pile.filter(|_| !late);
            let input = pile.and_then(|p| fragment.and_then(|f| crate::auditx::input_of(&p, f).ok()));
            (h.clone(), input)
        })
        .collect();
    let checked = zikaron_glue::book::chain_check(&hops, now);
    let verdict = checked.member("verdict").and_then(Value::as_str).map(str::to_string);
    let mut failed: Vec<String> = Vec::new();
    if let Some(Value::Arr(hs)) = checked.member("hops") {
        for h in hs {
            if let Some(Value::Arr(f)) = h.member("failed") {
                failed.extend(f.iter().filter_map(Value::as_str).map(str::to_string));
            }
        }
    }
    if let Some(t) = checked.member("token").and_then(Value::as_str) {
        failed.push(t.to_string());
    }
    failed.dedup();
    Some(GrantRead { package: Ok(()), verdict, failed, delivers: !o.contents.is_empty(), behind })
}

/// One chain a pass read: its id, registry, and the window read (`basis.chains` of the fragment).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasisRead {
    pub chain: u64,
    pub registries: Vec<String>,
    pub from_block: u64,
    pub to_block: u64,
}

/// The chains a fragment's basis names, each with its registries and window, by ascending chain id.
pub fn basis_read(fragment: &Value) -> Vec<BasisRead> {
    let mut out: Vec<BasisRead> = match fragment.member("basis").and_then(|b| b.member("chains")) {
        Some(Value::Arr(a)) => a
            .iter()
            .filter_map(|w| {
                let int = |k: &str| match w.member(k) {
                    Some(Value::Int(n)) => Some(*n),
                    _ => None,
                };
                let registries = match w.member("registries") {
                    Some(Value::Arr(r)) => r.iter().filter_map(Value::as_str).map(str::to_string).collect(),
                    _ => Vec::new(),
                };
                Some(BasisRead { chain: int("chainId")?, registries, from_block: int("fromBlock")?, to_block: int("toBlock")? })
            })
            .collect(),
        _ => Vec::new(),
    };
    out.sort_by_key(|b| b.chain);
    out
}

/// One verification's result. Every field comes from the background pass.
#[derive(Clone, Debug)]
pub struct Verified {
    pub path: String,
    pub source: Source,
    /// When a kit was dropped in, its kit verification reading.
    pub kit: Option<KitFacts>,
    pub entries: usize,
    pub rejected: Vec<Rejected>,
    /// Anchor review: the result on success, the error otherwise (chain unreachable, basis not configured).
    pub review: Result<AnchorReview, String>,
    pub work: String,
    /// Whether the named record is among the bytes ([`work_present`]); `None` when no record was named.
    pub work_found: Option<bool>,
    /// The mismatch list.
    pub mismatches: Vec<String>,
    /// Per record: one row per record when a record bundle was dropped in (directory, grant file, publish
    /// address); empty otherwise.
    pub records: Vec<RecordRow>,
    /// What taking the originals out would take from a local package that passes (`zikaron_glue::extract::plan_of`):
    /// the originals and the records left, or why none; `None` for anything else (no package, a package that does not
    /// pass, one fetched from a publish address).
    pub takes: Option<Result<zikaron_glue::extract::Plan, zikaron_glue::extract::Refused>>,
    /// The network the kit says it is anchored on, when that network is neither the main network nor a
    /// read-only one: then no chain was read, and the page says which network to add.
    pub not_added: Option<crate::kitsindex::AnchoredOn>,
    /// Networks this pass could not read (unreachable, fingerprint mismatch), each named.
    pub missed: Vec<crate::widex::Missed>,
    /// The chains this pass read (its basis), by ascending chain id; empty when no chain was read.
    pub read: Vec<u64>,
    /// The basis this pass read, each chain with its registries and window; empty when no chain was read.
    pub basis: Vec<BasisRead>,
    /// A grant package's grant check (`None` for anything else).
    pub grant: Option<GrantRead>,
    /// The result file: where it was written, or why not (`None`: not written because the network is not
    /// added or there is no kit).
    pub filed: Option<Result<String, String>>,
}

/// The chains a fragment's basis names, by ascending chain id.
pub fn chains_of(fragment: &Value) -> Vec<u64> {
    let mut out: Vec<u64> = match fragment.member("basis").and_then(|b| b.member("chains")) {
        Some(Value::Arr(a)) => a.iter().filter_map(|w| match w.member("chainId") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        }).collect(),
        _ => Vec::new(),
    };
    out.sort_unstable();
    out.dedup();
    out
}

/// The manifest bytes of a kit given as a file list.
pub fn manifest_in(pairs: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    pairs.iter().find(|(p, _)| p == zikaron_glue::names::MANIFEST).map(|(_, b)| b.clone())
}

/// Where a kit's manifest says it is anchored (`zikaron_glue::anchoredon::of_manifest`: a `zikaron.kit/2` manifest's
/// `anchoredOn`, a `zikaron.kit/1` one's note line). The author's statement, a pointer only: no verdict reads it.
pub fn stated_on(manifest: &[u8]) -> Option<crate::kitsindex::AnchoredOn> {
    zikaron_glue::anchoredon::of_manifest(manifest).1
}

/// A record hash as typed: hex32; empty or anything else is refused by name.
pub fn work_of(typed: &str) -> Result<String, Fault> {
    let t = typed.trim();
    if t.is_empty() {
        return Err(Fault::known(Known::ContentShape, crate::lang::t(crate::lang::Key::Tail107).to_string()));
    }
    if !zikaron::hexfmt::is_hex32(t) {
        return Err(Fault::known(Known::ContentShape, t.to_string()));
    }
    Ok(t.to_string())
}

/// Whether a `history` among the bytes records `work` as its `content` (law §6.2).
pub fn work_present(bytes: &[Vec<u8>], work: &str) -> bool {
    bytes
        .iter()
        .filter_map(|b| zikaron_glue::book::check(b).ok())
        .filter_map(|e| zikaron_glue::recordcheck::work_of(e.kind, &e.body))
        .any(|c| c.eq_ignore_ascii_case(work))
}

/// Every mismatch: a failed kit verification (verdict and subject), manifest entries that fail the law, files
/// whose signature fails, incomplete labels, unanchored entries, entries not reached on a pass that left a
/// network out, records not found. One line each, with its subject; an empty list means no mismatches.
pub fn mismatches(
    kit: Option<&KitFacts>,
    rejected: &[Rejected],
    review: &Result<AnchorReview, String>,
    work_found: Option<bool>,
) -> Vec<String> {
    // Public functions emit their trace mark, so direct calls that bypass `apply` (tests, CLI) are traced
    // too.
    crate::trace::mark(crate::feature::Feature::D2);
    let mut out: Vec<String> = Vec::new();
    if let Some(k) = kit {
        if !k.ok {
            out.push(format!("kit {} {}", k.verdict, k.subject));
        }
        for (p, t) in &k.invalid {
            out.push(format!("invalid {p} {t}"));
        }
    }
    for r in rejected {
        out.push(format!("rejected {} {}", r.file, r.why));
    }
    match review {
        Ok(r) => {
            // A record bundle carries only the chosen entries plus the ledger's spine, so gaps in sequence
            // numbers (GAPS) are normal for a bundle and are not a mismatch; other labels (broken chain,
            // empty) are still listed. The whole-ledger bytes path still requires COMPLETE.
            let partial_kit = kit.is_some() && r.label == zikaron::v2::tokens::Label::Gaps.as_str();
            if r.label != zikaron::v2::tokens::Label::Complete.as_str() && !partial_kit {
                out.push(format!("label {}", r.label));
            }
            for id in &r.unanchored {
                out.push(format!("unanchored {id}"));
            }
            for id in &r.unread {
                out.push(format!("unread {id}"));
            }
        }
        Err(said) => out.push(format!("review {said}")),
    }
    if work_found == Some(false) {
        out.push("work absent".to_string());
    }
    out
}
