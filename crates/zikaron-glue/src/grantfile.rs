//! Grant packages and the grant files of 0.1.x, read and written in one place for the app and the CLI.
//!
//! A grant package (`zikaron.kit/2` §5) is a record kit in the one-file form ([`crate::container`]) whose `files/`
//! carry the grant code (`files/zikaron-grant.txt`), the terms documents (`files/terms/…`), a publish pointer
//! (`files/publish.txt`) and, where delivered, the originals the grant is over (`contents`); whose `entries/` carry
//! every hop of the grant chain and the issuer's ledger; and whose manifest's `root` names the ledger root of the
//! first hop's issuer. Every grant package this program writes is one of these ([`build`]). A grant file of 0.1.x
//! (a `zikaron.kit/1` kit of the same layout, read only) still opens. This module decides nothing itself: kit
//! validity, the package's verdict (§5.2), grant code decoding and whether every named hop is carried are the kit
//! cores' answers, passed on unchanged.

/// The grant code text file in the bundle (under `files/`).
pub const CODE_FILE: &str = "zikaron-grant.txt";
/// The publish address pointer file (under `files/`).
pub const PUBLISH_FILE: &str = "publish.txt";
/// The terms folder (under `files/`, and in a home's kits folder).
pub const TERMS_ROOM: &str = "terms";

/// Which law the package was read under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A grant package (`zikaron.kit/2` §5).
    Package,
    /// A grant file of 0.1.x (`zikaron.kit/1`, read only).
    File,
}

/// An opened grant package (or grant file of 0.1.x).
#[derive(Clone, Debug)]
pub struct Opened {
    pub form: Form,
    /// The grant chain, from the root (the segment order in the grant code).
    pub hops: Vec<Vec<u8>>,
    /// Every entry in the bundle that passes the core (each chain hop and the issuer's ledger).
    pub ledger: Vec<Vec<u8>>,
    /// Terms documents: (path under `files/`, bytes).
    pub terms: Vec<(String, Vec<u8>)>,
    /// Publish address pointer (when present).
    pub publish: Option<String>,
    /// The ledger root of the first hop's issuer (§5.2 `GP_OK` `root`); `None` for a grant file of 0.1.x.
    pub root: Option<String>,
    /// The originals the package delivers (`contents`: content, path), each over the grant's work (§5.2 step 6).
    pub contents: Vec<(String, String)>,
    /// The bundle id (`doc_id` of the manifest, `0x` and sixty-four hex digits).
    pub kit_id: String,
    /// How many items in the bundle (including the manifest).
    pub files: usize,
}

/// Why a grant package did not open, with the refusing layer's answer unchanged.
#[derive(Debug)]
pub enum Refused {
    /// The single-file bundle shape (this crate's own format): its code and subject.
    Shape(crate::container::Bad),
    /// The kit core's verdict on the kit inside, and its subject.
    Kit(String, Option<String>),
    /// No grant code file in the bundle (its path).
    NoCode(String),
    /// The kit core refused the grant code.
    Code(zikaron_kit::v2::doc::DecodeReject),
    /// The kit core found a hop of the grant code that the bundle does not carry (its entry id).
    Uncarried(String),
    /// A grant package's own verdict (`zikaron.kit/2` §5.2: `E_GP_NO_CODE`, `E_GP_ROOT`, `E_GP_UNCARRIED` with the
    /// hop's entry id, `E_GP_CONTENT` and `E_GP_TERMS` with the path) and its subject.
    Package(String, Option<String>),
}

fn under(rel: &str) -> String {
    format!("{}/{rel}", crate::names::FILES_DIR)
}

/// Open a grant package's bytes (or a grant file's of 0.1.x), under the law its manifest names.
pub fn open(bytes: &[u8]) -> Result<Opened, Refused> {
    crate::seam_v2();
    let pairs = crate::container::decode(bytes).map_err(Refused::Shape)?;
    open_pairs(&pairs)
}

/// What a package asked to carry its work's original names as left out: the places listed and not taken; where it
/// delivered nothing and no place is listed (the index of signed files lists no folder), the work itself. Asked and
/// not delivered is never said by silence.
pub fn left_out(work: &str, delivered: bool, places: Vec<String>) -> Vec<String> {
    if delivered || !places.is_empty() {
        places
    } else {
        vec![work.to_string()]
    }
}

/// Whether an enumeration carries a grant code (`files/zikaron-grant.txt`): a grant package, to be read as one
/// ([`open_pairs`]), rather than a record package.
pub fn is_package(pairs: &[(String, Vec<u8>)]) -> bool {
    pairs.iter().any(|(p, _)| *p == under(CODE_FILE))
}

/// Open a grant package given as an enumeration (a folder walked, one file read, a package opened from its seal),
/// under the law its manifest names.
pub fn open_pairs(pairs: &[(String, Vec<u8>)]) -> Result<Opened, Refused> {
    crate::seam_v2();
    let pairs = pairs.to_vec();
    let manifest = pairs.iter().find(|(p, _)| p == crate::names::MANIFEST).map(|(_, b)| b.as_slice());
    let (form, kit_id, root, contents) = match zikaron_kit::v2::dispatch::manifest_law(manifest) {
        zikaron_kit::v2::dispatch::Law::Kit1 => match zikaron_kit::kitdir::verify_enumeration(&pairs) {
            zikaron_kit::kitdir::KitVerdict::Ok { kit_id, .. } => (Form::File, zikaron::hexfmt::encode(&kit_id), None, Vec::new()),
            zikaron_kit::kitdir::KitVerdict::Fail { verdict, subject } => return Err(Refused::Kit(verdict.as_str().to_string(), subject)),
        },
        zikaron_kit::v2::dispatch::Law::Kit2 => {
            let en: zikaron_kit::v2::kit::Enumeration = pairs.iter().cloned().collect();
            package_verdict(&en)?
        }
    };
    let code = pairs
        .iter()
        .find(|(p, _)| *p == under(CODE_FILE))
        .map(|(_, b)| b.clone())
        .ok_or_else(|| Refused::NoCode(under(CODE_FILE)))?;
    let trimmed: Vec<u8> = code.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
    let hops: Vec<Vec<u8>> = zikaron_kit::v2::doc::badge_decode(&trimmed).map_err(Refused::Code)?.iter().map(|e| e.bytes().to_vec()).collect();
    let entries_dir = format!("{}/", crate::names::ENTRIES_DIR);
    let ledger: Vec<Vec<u8>> = pairs
        .iter()
        .filter(|(p, _)| p.starts_with(&entries_dir))
        .filter(|(_, b)| crate::book::check(b).is_ok())
        .map(|(_, b)| b.clone())
        .collect();
    if let Some(h) = zikaron_kit::badge::uncarried(&hops, &ledger) {
        return Err(Refused::Uncarried(zikaron::hexfmt::encode(&zikaron::entry::entry_id(h))));
    }
    let files_dir = crate::names::FILES_DIR;
    let terms_dir = format!("{files_dir}/{TERMS_ROOM}/");
    let terms: Vec<(String, Vec<u8>)> = pairs
        .iter()
        .filter(|(p, _)| p.starts_with(&terms_dir))
        .map(|(p, b)| (p[files_dir.len() + 1..].to_string(), b.clone()))
        .collect();
    let publish = pairs
        .iter()
        .find(|(p, _)| *p == under(PUBLISH_FILE))
        .map(|(_, b)| String::from_utf8_lossy(b).trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(Opened { form, hops, ledger, terms, publish, root, contents, kit_id, files: pairs.len() })
}

/// A grant package's verdict (`zikaron.kit/2` §5.2) as one of [`Refused`], or its id, root and `contents` rows.
/// Every `E_GP_*` verdict is [`Refused::Package`] under its own name (the two names a grant file of 0.1.x answers
/// with, [`Refused::NoCode`] and [`Refused::Uncarried`], are that reading's alone); a kit verdict is
/// [`Refused::Kit`], a badge token [`Refused::Code`] (read again below for its index).
fn package_verdict(en: &zikaron_kit::v2::kit::Enumeration) -> Result<(Form, String, Option<String>, Vec<(String, String)>), Refused> {
    use zikaron::json::Value;
    use zikaron_kit::v2::tokens::GpToken;
    let v = zikaron_kit::v2::kit::verify_grant_package(en);
    let text = |k: &str| v.member(k).and_then(Value::as_str).map(str::to_string);
    let verdict = text("verdict").unwrap_or_default();
    if verdict == zikaron_kit::v2::tokens::GP_OK {
        let contents = match v.member("contents") {
            Some(Value::Arr(rows)) => rows
                .iter()
                .filter_map(|r| Some((r.member("content")?.as_str()?.to_string(), r.member("path")?.as_str()?.to_string())))
                .collect(),
            _ => Vec::new(),
        };
        return Ok((Form::Package, text("kit_id").unwrap_or_default(), text("root"), contents));
    }
    let subject = match v.member("subject") {
        Some(Value::Str(s)) => Some(s.clone()),
        Some(Value::Int(n)) => Some(n.to_string()),
        _ => None,
    };
    if [GpToken::NoCode, GpToken::Root, GpToken::Uncarried, GpToken::Content, GpToken::Terms].iter().any(|t| t.as_str() == verdict) {
        return Err(Refused::Package(verdict, subject));
    }
    if verdict.starts_with("E_KIT") {
        return Err(Refused::Kit(verdict, subject));
    }
    // A badge token: decoded again below by the same core, which names it with its index.
    let code = en.get(&under(CODE_FILE)).cloned().unwrap_or_default();
    let trimmed: Vec<u8> = code.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
    match zikaron_kit::v2::doc::badge_decode(&trimmed) {
        Err(r) => Err(Refused::Code(r)),
        Ok(_) => Err(Refused::Package(verdict, subject)),
    }
}

/// What a grant package carries ([`build`]).
#[derive(Default)]
pub struct Parts {
    /// The grant chain, from the root.
    pub hops: Vec<Vec<u8>>,
    /// The issuer's ledger (every entry this program holds of it), carried beside the hops.
    pub ledger: Vec<Vec<u8>>,
    /// The ledger root of the first hop's issuer (the manifest's `root`, §5.1).
    pub root: Option<String>,
    /// The grant code text (`badge` of the hops).
    pub code: String,
    /// Terms documents: (path under `files/`, under [`TERMS_ROOM`]; bytes).
    pub terms: Vec<(String, Vec<u8>)>,
    pub publish: Option<String>,
    /// The original the grant is over, when delivered: a file (its name, bytes) or a directory (its name, its files
    /// by path in it), put in as every package puts originals ([`crate::kitnames`]).
    pub original: Option<Original>,
    pub anchored_on: Option<crate::anchoredon::AnchoredOn>,
    pub anchors: Vec<crate::pack::Anchor>,
}

/// An original a grant package delivers.
pub enum Original {
    File(String, Vec<u8>),
    Dir(String, Vec<(String, Vec<u8>)>),
}

/// A grant package's bundle: the hops and the issuer's ledger as entries, the grant code, terms, publish pointer and
/// original as files, the root and anchoring as the manifest names them. Written by [`crate::pack`], which lays it
/// out and self-verifies it as a kit; [`check_built`] judges it again as a package.
pub fn build(p: Parts) -> Result<crate::pack::Bundle, String> {
    crate::seam_v2();
    let mut entries: Vec<Vec<u8>> = p.hops.clone();
    for b in p.ledger {
        if !entries.contains(&b) {
            entries.push(b);
        }
    }
    let mut b = crate::pack::Bundle { entries, root: p.root, anchored_on: p.anchored_on, anchors: p.anchors, one_work: true, ..Default::default() };
    b.files.push((CODE_FILE.to_string(), p.code.into_bytes()));
    for (rel, bytes) in p.terms {
        if !b.files.iter().any(|(x, _)| *x == rel) {
            b.files.push((rel, bytes));
        }
    }
    if let Some(u) = p.publish.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        b.files.push((PUBLISH_FILE.to_string(), u.as_bytes().to_vec()));
    }
    match p.original {
        None => {}
        Some(Original::File(name, bytes)) => {
            crate::kitnames::put_original(&name, bytes, &mut b)?;
        }
        Some(Original::Dir(name, files)) => {
            crate::kitnames::put_directory(&name, files, &mut b)?;
        }
    }
    Ok(b)
}

/// The ledger root of a chain's first hop's issuer (kit/2 §5.1, §7.1): the root of `ledger` when the hop is in it;
/// else the hop's `ledger` member; else its author. The one reading both ends name a package's `root` by.
pub fn first_root(chain: &[Vec<u8>], ledger: &[Vec<u8>]) -> Option<String> {
    let first = chain.first()?;
    if ledger.contains(first) {
        if let Ok(r) = crate::book::root_of(ledger) {
            return Some(r);
        }
    }
    let e = crate::book::check(first).ok()?;
    Some(e.body.member("ledger").and_then(|v| v.as_str()).map(str::to_ascii_lowercase).unwrap_or(e.author))
}

/// Why a grant package was not laid out.
#[derive(Debug)]
pub enum Unbuilt {
    /// A name that cannot be made kit-legal.
    Name(String),
    /// The kit did not lay out or verify (`crate::pack`).
    Kit(crate::pack::Trouble),
    /// It laid out as a kit and does not pass as a package (§5.2): its verdict and subject.
    Package(String, Option<String>),
}

/// Lay a grant package out in memory, as one file's bytes, and its landing reading: built ([`build`]), laid out and
/// self-verified as a kit (`pack::enumerate`, only on KIT_OK), judged as a package ([`check_built`], only on GP_OK).
/// Both ends write a package through here, so a package that would not open is never written.
pub fn lay(parts: Parts) -> Result<(Vec<u8>, crate::pack::Landed), Unbuilt> {
    let b = build(parts).map_err(Unbuilt::Name)?;
    let (pairs, landed) = crate::pack::enumerate(b).map_err(Unbuilt::Kit)?;
    check_built(&pairs).map_err(|(t, at)| Unbuilt::Package(t, at))?;
    Ok((crate::container::encode(&pairs), landed))
}

/// Judge a laid-out grant package's enumeration as a package (§5.2): `Ok` on `GP_OK`, else its verdict and subject.
/// Every writer runs it before a package leaves, so a package that would not open is never written.
pub fn check_built(pairs: &[(String, Vec<u8>)]) -> Result<(), (String, Option<String>)> {
    let en: zikaron_kit::v2::kit::Enumeration = pairs.iter().cloned().collect();
    match package_verdict(&en) {
        Ok(_) => Ok(()),
        Err(Refused::Kit(t, s)) | Err(Refused::Package(t, s)) => Err((t, s)),
        Err(Refused::NoCode(at)) => Err(("E_GRANT_FILE_CODE".to_string(), Some(at))),
        Err(Refused::Uncarried(id)) => Err(("E_GRANT_FILE_CHAIN".to_string(), Some(id))),
        Err(Refused::Code(r)) => Err((r.token.as_str().to_string(), r.index.map(|i| i.to_string()))),
        Err(Refused::Shape(b)) => Err((b.code().to_string(), Some(b.subject()))),
    }
}
