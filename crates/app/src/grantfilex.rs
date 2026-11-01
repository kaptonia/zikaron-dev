//! Grant package (`zikaron.kit/2` §5; a grant file of 0.1.x reads too): a single-file container that bundles
//! everything needed to check a grant, and, when chosen, the original it is over.
//!
//! A grant code is to a grant file as a magnet link is to a torrent file. The grant code is still the
//! smallest verifiable unit; the grant file itself is not signed, and everything in it is tied to the grant
//! code and the chain by hashes:
//!
//! - `entries/`: the entry bytes of each hop of the grant chain, optionally with the issuer's ledger (so the
//!   grantee's six checks have material at once);
//! - `files/zikaron-grant.txt`: the grant code text (the same text as "copy grant code", the kit crate's
//!   `badge::encode`);
//! - `files/terms/<digest>/<kit name>`: the terms document itself (the one kept at signing, `termsx`);
//! - `files/publish.txt`: the publish address pointer (a hint only, may be absent).
//!
//! The shape is the glue crate's single-file bundle (`zikaron_glue::container`, kit law §7.1's
//! enumeration); opened, it is an enumeration handed to the same kit verification (`verify_enumeration`).
//! The grant chain is taken from the grant code inside, and each hop's bytes must also be in the manifest's
//! entry table (the two must agree, otherwise it is refused by name), so the container cannot hold a chain
//! different from its grant code.

use crate::fault::{Fault, Known};
use crate::home::{Home, Slot};
use std::path::{Path, PathBuf};

/// File names of the grant code and the publish pointer inside the container (under `files/`), shared with
/// the command line (`zikaron_glue::grantfile`).
pub use zikaron_glue::grantfile::{CODE_FILE, PUBLISH_FILE};
/// Vault subdirectory holding kept grant files (under `grants-held/`; mirroring carries the whole vault).
pub const KEPT: &str = zikaron_seal::envelope::KEPT_DIR;

/// A grant file's name stem: `grant-<first ten hex digits of the id>` (the extension is added separately).
pub fn stem(id: &str) -> String {
    let head: String = id.trim().trim_start_matches("0x").chars().take(10).collect();
    format!("grant-{head}")
}

/// An opened grant file.
#[derive(Clone, Debug)]
pub struct Opened {
    /// The grant chain, from the root (the segment order in the grant code).
    pub hops: Vec<Vec<u8>>,
    /// Every entry in the container that passes the core (each chain hop and the issuer's ledger).
    pub ledger: Vec<Vec<u8>>,
    /// Terms documents: (in-bundle path, bytes).
    pub terms: Vec<(String, Vec<u8>)>,
    /// Publish address pointer (when present).
    pub publish: Option<String>,
    /// The ledger root of the first hop's issuer, as a grant package's manifest names it (`None` for a grant file of
    /// 0.1.x).
    pub root: Option<String>,
    /// The originals the package delivers (`contents`: content, path).
    pub contents: Vec<(String, String)>,
    /// The bundle id (sha256 of the manifest).
    pub kit_id: String,
    /// How many items in the bundle (including the manifest).
    pub files: usize,
}

impl Opened {
    /// Whether it carries ledger entries besides the grant chain's hops.
    pub fn carries_ledger(&self) -> bool {
        self.ledger.len() > self.hops.len()
    }
}

/// Opens a grant file's bytes with the reader shared with the command line (`zikaron_glue::grantfile::open`).
/// A wrong container shape (magic, order, caps) is `GRANT_FILE`; failed kit verification, a missing grant
/// code, or a chain hop missing from the entry table is `GRANT_FILE_KIT`; a grant code the kit core refuses
/// is `PAYLOAD_REFUSED`. Returned only when all pass.
pub fn open_bytes(bytes: &[u8]) -> Result<Opened, Fault> {
    use zikaron_glue::grantfile::Refused;
    crate::trace::mark(crate::feature::Feature::D6);
    let o = zikaron_glue::grantfile::open(bytes).map_err(|r| match r {
        Refused::Shape(b) => Fault::known(Known::GrantFileBad, format!("{}:{}", b.code(), b.subject())),
        Refused::Kit(verdict, subject) | Refused::Package(verdict, subject) => {
            Fault::known(Known::GrantFileKit, format!("{verdict}{}", subject.map(|s| format!(":{s}")).unwrap_or_default()))
        }
        Refused::NoCode(at) => Fault::known(Known::GrantFileKit, format!("E_GRANT_FILE_CODE:{at}")),
        Refused::Code(r) => crate::payloadx::refused(r),
        Refused::Uncarried(id) => Fault::known(Known::GrantFileKit, format!("E_GRANT_FILE_CHAIN:{id}")),
    })?;
    Ok(Opened { hops: o.hops, ledger: o.ledger, terms: o.terms, publish: o.publish, root: o.root, contents: o.contents, kit_id: o.kit_id, files: o.files })
}

/// Opens a grant file. The size is checked first: a file over the single-file bundle cap is refused without
/// reading it in.
pub fn open(path: &Path) -> Result<Opened, Fault> {
    let md = std::fs::metadata(path).map_err(|e| crate::fault::classify(&e, &path.display().to_string()))?;
    if md.len() > zikaron_glue::container::MAX_TOTAL {
        return Err(Fault::known(Known::GrantFileBad, format!("E_FILE_OVERSIZE:{}", path.display())));
    }
    let bytes = std::fs::read(path).map_err(|e| crate::fault::classify(&e, &path.display().to_string()))?;
    open_bytes(&bytes)
}

/// Whether this file is a grant file, judged by its first bytes. Unreadable means no (the caller that reads
/// it reports its own error).
pub fn is_grant_file(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 32];
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let n = f.read(&mut head).unwrap_or(0);
    zikaron_glue::container::is_container(&head[..n])
}

/// Builds a grant package's bytes (`zikaron.kit/2` §5): the hops and the issuer's ledger as entries, the grant
/// code, terms documents, publish pointer and, when given, the original the grant is over as files, the issuer's
/// root and anchoring in the manifest (`zikaron_glue::grantfile::build`). Laid out and self-verified as a kit
/// (`pack::enumerate`, returned only on KIT_OK), then judged as a package (`grantfile::check_built`, only on
/// GP_OK): a package that would not open is never written.
pub fn build(parts: zikaron_glue::grantfile::Parts) -> Result<(Vec<u8>, usize), Fault> {
    built(parts).map(|(b, files, _)| (b, files))
}

/// [`build`], with the package's id.
fn built(parts: zikaron_glue::grantfile::Parts) -> Result<(Vec<u8>, usize, String), Fault> {
    let (bytes, landed) = zikaron_glue::grantfile::lay(parts).map_err(|t| match t {
        zikaron_glue::grantfile::Unbuilt::Name(n) => Fault::of_landing(zikaron_glue::pack::Trouble::BadPath(n)),
        zikaron_glue::grantfile::Unbuilt::Kit(t) => Fault::of_landing(t),
        zikaron_glue::grantfile::Unbuilt::Package(t, at) => Fault::known(Known::GrantFileKit, format!("{t}{}", at.map(|x| format!(":{x}")).unwrap_or_default())),
    })?;
    Ok((bytes, landed.files, landed.kit_id))
}

/// What a grant package carries of a chain (`chain`, from the root), the issuer's ledger held here (`ledger`, may be
/// empty), terms documents and a publish pointer: the grant code of the chain, and the first hop's issuer root
/// (kit/2 §5.1: the ledger's own root when the hop is in it, else the hop's `ledger`, else its author). The one
/// assembly every grant package this desktop writes starts from.
pub fn parts(chain: &[Vec<u8>], ledger: &[Vec<u8>], terms: &[(String, Vec<u8>)], publish: Option<&str>) -> Result<zikaron_glue::grantfile::Parts, Fault> {
    Ok(zikaron_glue::grantfile::Parts {
        root: zikaron_glue::grantfile::first_root(chain, ledger),
        code: crate::badgex::payload_text(chain)?,
        hops: chain.to_vec(),
        ledger: ledger.to_vec(),
        terms: terms.to_vec(),
        publish: publish.map(str::to_string),
        ..Default::default()
    })
}

/// One export's reading.
#[derive(Clone, Debug)]
pub struct Exported {
    pub path: PathBuf,
    pub chosen: crate::home::Chosen,
    pub hops: usize,
    pub terms: usize,
    pub ledger: bool,
    pub files: usize,
    /// The package's id (`doc_id` of its manifest).
    pub kit_id: String,
    /// Whether the original the grant is over went in.
    pub original: bool,
    /// The original's path in the package, when it went in.
    pub taken: Vec<String>,
    /// The places this machine lists for the work and did not take ([`Pick::Listed`]).
    pub left_out: Vec<String>,
    /// Whether the package was sealed to the grantee (its key in office, `addressedx::key_for`).
    pub sealed: bool,
}

/// The original at `path` as a grant package delivers it, when its digest is the grant's `work` (a file by its
/// bytes, a folder by its manifest in any spelling its record may have, `kitx::digest_of`); anything else is
/// refused by name (`NOT_AN_ORIGINAL`) and nothing is written.
fn original_of(path: &Path, work: &str) -> Result<zikaron_glue::grantfile::Original, Fault> {
    let digests = crate::kitx::digest_of(path)?;
    if !digests.iter().any(|d| zikaron::hexfmt::encode(d).eq_ignore_ascii_case(work.trim())) {
        return Err(Fault::known(Known::NotAnOriginal, path.display().to_string()));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| Fault::known(Known::FileMissing, path.display().to_string()))?;
    if path.is_dir() {
        let mut got: Vec<(String, Vec<u8>)> = Vec::new();
        zikaron_glue::pack::gather(path, "", &mut got).map_err(Fault::of_landing)?;
        return Ok(zikaron_glue::grantfile::Original::Dir(name, got));
    }
    let bytes = std::fs::read(path).map_err(|e| crate::fault::classify(&e, &path.display().to_string()))?;
    Ok(zikaron_glue::grantfile::Original::File(name, bytes))
}

/// Where the original of a grant's `work` lies, as this machine's index of signed files has it and every road takes it
/// (`zikaron_seal::records::take`: the record whose `content` is the work, its place still holding it), for the export
/// sheet to offer; `None` when none is listed.
pub fn listed_original(home: &Home, grant: &str) -> Option<String> {
    let mine = home.ledger().ok()?.pile().ok()?.items;
    let work = mine.iter().filter_map(|b| zikaron_glue::book::check(b).ok()).find(|e| e.id_hex().eq_ignore_ascii_case(grant.trim()))?.body.member("work")?.as_str()?.to_string();
    zikaron_seal::records::take(&crate::recordsx::read(&crate::home::machine_dir().ok()?).ok()?, &mine, &work).place
}

/// Which original a grant package delivers.
#[derive(Clone, Copy, Debug)]
pub enum Pick<'a> {
    /// None.
    No,
    /// The grant's work as this machine's index of signed files lists it (`zikaron_seal::records::take`, the command
    /// line's too): taken and left out are answered.
    Listed,
    /// The one at this place, which must be the grant's work ([`original_of`]).
    At(&'a Path),
}

/// Exports a grant package (kit/2 §5). The chain is followed to the root through the vault and this seat's ledger
/// (`badgex::chain_for`); when the grant is in this seat's ledger, that ledger (the issuer's, every succession and
/// migration with it, read whole: an entry that does not open refuses the export) goes along. What the package
/// carries from the home is both ends' one assembly (`zikaron_seal::terms::package_parts`: each hop's kept terms
/// document, `anchoredOn`, the last self-audit's anchors, the publish address); the original is the one `original`
/// picks. `to`, when given, seals the one file to that key (`addressedx::seal_out`, the key in office of the grantee
/// found before this runs). The file is written into the chosen folder (named by `home::choose`, numbered if the name
/// exists) only through the glue crate's landing path. `_pass` is the exit gate's [`crate::exitgate::Pass`]: this
/// effect cannot be reached without the gate.
pub fn export(_pass: &crate::exitgate::Pass, home: &Home, id: &str, folder: &Path, original: Pick<'_>, to: Option<&[u8; 33]>) -> Result<Exported, Fault> {
    let pool = crate::badgex::pool(home)?;
    let chain = crate::badgex::chain_for(&pool, id)?;
    let mine: Vec<Vec<u8>> = home.ledger()?.pile()?.items;
    let ledger: Vec<Vec<u8>> = if chain.iter().any(|h| mine.contains(h)) { mine.clone() } else { Vec::new() };
    let work = chain.last().and_then(|h| zikaron_glue::book::check(h).ok()).and_then(|e| e.body.member("work").and_then(|v| v.as_str()).map(str::to_string)).unwrap_or_default();
    let settings = crate::settings::Settings::read(home)?;
    let last = crate::lastread::load_anchored(home)?.map(|a| zikaron_seal::lastaudit::Anchored { rows: a.rows, at: a.at, whole: a.whole });
    let mut parts = zikaron_seal::terms::package_parts(
        &chain,
        &ledger,
        &mine,
        crate::badgex::payload_text(&chain)?,
        |hid| match crate::termsx::record(home, hid)? {
            Some(r) => crate::termsx::doc_bytes(home, &r),
            None => Ok(None),
        },
        &settings.ground(),
        last.as_ref(),
    )?;
    let terms = parts.terms.len();
    let (taken, left_out) = match original {
        Pick::No => (Vec::new(), Vec::new()),
        Pick::At(p) => {
            let o = original_of(p, &work)?;
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            parts.original = Some(o);
            (vec![zikaron_glue::kitnames::kit_segment(&name).unwrap_or(name)], Vec::new())
        }
        Pick::Listed => {
            let t = zikaron_seal::records::take(&crate::recordsx::read(&crate::home::machine_dir()?)?, &mine, &work);
            let left_out = zikaron_glue::grantfile::left_out(&work, t.original.is_some(), t.left_out);
            parts.original = t.original;
            (t.taken, left_out)
        }
    };
    let delivered = parts.original.is_some();
    let (bytes, files, kit_id) = built(parts)?;
    let chosen = crate::home::choose(&crate::home::Kind::File { stem: stem(id), ext: zikaron_glue::container::EXT.to_string() }, folder);
    if let Some(d) = chosen.at.parent() {
        std::fs::create_dir_all(d).map_err(|e| crate::fault::classify(&e, &d.display().to_string()))?;
    }
    match to {
        None => zikaron_glue::landing::land_bytes(&chosen.at, &bytes).map_err(Fault::of_landing)?,
        Some(k) => {
            crate::addressedx::seal_out(k, &chosen.at, |plain| zikaron_glue::landing::land_bytes(plain, &bytes).map_err(Fault::of_landing))?;
        }
    }
    Ok(Exported { path: chosen.at.clone(), chosen, hops: chain.len(), terms, ledger: !ledger.is_empty(), files, kit_id, original: delivered, taken, left_out, sealed: to.is_some() })
}

/// Path of the copy kept in the vault (named by bundle id, kept once).
pub fn kept_path(home: &Home, kit_id: &str) -> Result<PathBuf, Fault> {
    // Named through the names key (`names`), so the file name does not reveal the bundle.
    let name = crate::names::key()?.name(crate::names::Logical::Kept(kit_id));
    Ok(home.dir(Slot::GrantsHeld).join(KEPT).join(format!("{name}.{}", zikaron_glue::container::EXT)))
}

/// Keep a copy when storing. When a grant file carries the issuer's ledger, the vault keeps it, and checks
/// and re-checks take material from here (the "vault" level). Not written again when already present.
pub fn keep(home: &Home, bytes: &[u8], kit_id: &str) -> Result<PathBuf, Fault> {
    let at = kept_path(home, kit_id)?;
    if at.exists() {
        return Ok(at);
    }
    if let Some(d) = at.parent() {
        std::fs::create_dir_all(d).map_err(|e| crate::fault::classify(&e, &d.display().to_string()))?;
    }
    // Sealed (`local::Doc::KeptGrant`): the copy kept in the vault is local data.
    crate::local::land(&at, crate::local::Doc::KeptGrant, bytes)?;
    Ok(at)
}


/// Every grant file kept in the vault that passes kit verification (one that fails it is not a grant file of
/// this vault and is left out); a file that cannot be opened (locked, sealed under another key) is refused by
/// name, never left out silently.
pub fn kept(home: &Home) -> Result<Vec<(PathBuf, Opened)>, Fault> {
    let dir = home.dir(Slot::GrantsHeld).join(KEPT);
    let listing = match std::fs::read_dir(&dir) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(crate::fault::classify(&e, &dir.display().to_string())),
    };
    let mut paths: Vec<PathBuf> = listing.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        if let Some(bytes) = crate::local::read(&p, crate::local::Doc::KeptGrant)? {
            if let Ok(o) = open_bytes(&bytes) {
                out.push((p, o));
            }
        }
    }
    Ok(out)
}
