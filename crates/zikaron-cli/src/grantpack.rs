//! `grant-package` and `clean`: a grant package exported from a ledger or verified (`zikaron.kit/2` §5), and this
//! machine's plain exports cleared (`zikaron_seal::exports`). Written and judged by the one reading every end uses
//! (`zikaron_glue::grantfile`, `zikaron_seal::exports`); with `--home` the desktop does both (`crate::desk`).

use crate::args::Args;
use crate::codes::{Key, Reason};
use crate::out::{self, s, Answer};
use crate::verbs;
use zikaron::hexfmt;
use zikaron::json::Value;
use zikaron_glue::book::{self, Kind as EntryType};

/// `grant-package`: `--out` exports, `--package` verifies (exactly one, closed by the verb table).
pub fn grant_package(a: &Args) -> Answer {
    crate::seam();
    match a.one("package") {
        Some(p) => verify(a, &p),
        None => export(a),
    }
}

/// The chain of `grant` within `items`, from the root: the grant and each hop its `upstream` names, as long as this
/// ledger holds it. A hop it does not hold is refused by name (`E_ENTRY_ABSENT`, the hop): such a chain is exported
/// on the desktop, whose vault holds the hops above.
fn chain_in(items: &[Vec<u8>], grant: &str) -> Result<Vec<Vec<u8>>, Answer> {
    let find = |id: &str| items.iter().find(|b| hexfmt::encode(&book::entry_id(b)).eq_ignore_ascii_case(id)).cloned();
    let absent = |id: &str| out::denied(Reason::EntryAbsent, vec![(Key::Names, Value::Arr(vec![s(id)]))]);
    let mut chain = vec![find(grant).ok_or_else(|| absent(grant))?];
    loop {
        let e = book::check(&chain[0]).map_err(|_| absent(grant))?;
        if e.kind != EntryType::Grant {
            return Err(absent(grant));
        }
        let Some(up) = e.body.member("upstream").and_then(|v| v.as_str()).map(str::to_string) else { break };
        if chain.len() > items.len() {
            return Err(absent(&up));
        }
        chain.insert(0, find(&up).ok_or_else(|| absent(&up))?);
    }
    Ok(chain)
}

fn export(a: &Args) -> Answer {
    let at = a.need("ledger");
    let grant = verbs::entry_id_form(&a.need("grant"));
    let folder = a.need("out");
    let with_original = match a.one("originals").as_deref() {
        None | Some("none") => false,
        Some(w) if w == crate::GRANT_ORIGINALS_ALL => true,
        Some(_) => out::misuse(Reason::Args, out::Subject::flag("originals"), out::Said::PackageOriginalsWord),
    };
    let to = a.one("to").map(|t| match zikaron_seal::identities::address(&t) {
        Some(x) => x,
        None => out::misuse(Reason::Args, out::Subject::flag("to"), out::Said::Not20),
    });
    let now = verbs::now_secs();
    let home = if crate::sealed::is_home(&at) {
        match crate::sealed::read(&at, now) {
            Ok(r) => Some(r),
            Err(t) => return crate::sealed::refused(&t),
        }
    } else {
        None
    };
    // Sealing reads the networks a home names; a plain folder names none.
    if to.is_some() && home.is_none() {
        out::misuse(Reason::Args, out::Subject::flag("to"), out::Said::LedgerNotHome);
    }
    let items = match &home {
        Some(r) => r.items.clone(),
        None => match crate::ledger::open(&at).and_then(|d| crate::ledger::pile(&d)) {
            Ok(x) => x,
            Err(t) => return verbs::ledger_trouble(&t),
        },
    };
    let chain = match chain_in(&items, &grant) {
        Ok(c) => c,
        Err(answer) => return answer,
    };
    let code = match zikaron_kit::v2::doc::badge_encode(&chain) {
        Ok(c) => c,
        Err(r) => return out::denied(Reason::Badge, vec![(Key::Token, s(r.token.as_str()))]),
    };
    // From a home, what the package carries from it is both ends' one assembly (`zikaron_seal::terms::package_parts`:
    // each hop's kept terms document, `anchoredOn`, the last self-audit's anchors, the publish address); the original
    // is the grant's work as this machine's index lists it, taken by the one rule every road takes it by
    // (`zikaron_seal::records::take`). A plain ledger folder carries the chain and the ledger alone.
    let (mut taken, mut left_out) = (Vec::new(), Vec::new());
    let work = book::check(chain.last().map(Vec::as_slice).unwrap_or_default()).ok().and_then(|e| e.body.member("work").and_then(|v| v.as_str()).map(str::to_string)).unwrap_or_default();
    // A plain ledger folder lists no original, so one asked for is left out by name.
    if with_original && home.is_none() {
        left_out = zikaron_glue::grantfile::left_out(&work, false, Vec::new());
    }
    let parts = match &home {
        None => zikaron_glue::grantfile::Parts { root: zikaron_glue::grantfile::first_root(&chain, &items), code, hops: chain.clone(), ledger: items.clone(), ..Default::default() },
        Some(r) => {
            let ground = match r.ground() {
                Ok(g) => g,
                Err(t) => return crate::sealed::refused(&t),
            };
            let last = match r.last_anchored() {
                Ok(l) => l,
                Err(t) => return crate::sealed::refused(&t),
            };
            let mut parts = match zikaron_seal::terms::package_parts(&chain, &items, &items, code, |id| r.terms_of(id), &ground, last.as_ref()) {
                Ok(p) => p,
                Err(t) => return crate::sealed::refused(&t),
            };
            if with_original {
                let rows = match r.records() {
                    Ok(x) => x,
                    Err(t) => return crate::sealed::refused(&t),
                };
                let t = zikaron_seal::records::take(&rows, &items, &work);
                left_out = zikaron_glue::grantfile::left_out(&work, t.original.is_some(), t.left_out);
                parts.original = t.original;
                taken = t.taken;
            }
            parts
        }
    };
    let (bytes, landed) = match zikaron_glue::grantfile::lay(parts) {
        Ok(x) => x,
        Err(zikaron_glue::grantfile::Unbuilt::Name(n)) => return verbs::kit_out_refused(&crate::kitout::Trouble::BadPath(n)),
        Err(zikaron_glue::grantfile::Unbuilt::Kit(t)) => return verbs::kit_out_refused(&t),
        Err(zikaron_glue::grantfile::Unbuilt::Package(token, subject)) => return verbs::grant_file_refused(zikaron_glue::grantfile::Refused::Package(token, subject)),
    };
    // From a home: the exit gate the desktop's exports pass, as the last step before the package lands.
    if let Some(r) = &home {
        if let Err(answer) = crate::sealedsend::export_gate(r) {
            return answer;
        }
    }
    let dir = std::path::PathBuf::from(&folder);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return verbs::kit_out_refused(&crate::kitout::Trouble::Io(folder.clone(), e.to_string()));
    }
    let head: String = grant.trim_start_matches("0x").chars().take(10).collect();
    let path = dir.join(format!("grant-{head}.{}", zikaron_glue::container::EXT));
    let landed_at = match (to, &home) {
        (Some(root), Some(r)) => {
            let key = match key_of(&root, r) {
                Ok(k) => k,
                Err(answer) => return answer,
            };
            use zikaron_seal::addressed::Sealing;
            match zikaron_seal::addressed::seal_out(&key, &path, |plain| zikaron_glue::landing::land_bytes(plain, &bytes)) {
                Ok(_) => Ok(()),
                Err(Sealing::Lay(t)) | Err(Sealing::Land(t)) => Err(t),
                Err(Sealing::Refused(r)) => return out::denied(Reason::Ledger, vec![(Key::Detail, s(r.tail())), (Key::Path, s(&path.display().to_string()))]),
            }
        }
        _ => zikaron_glue::landing::land_bytes(&path, &bytes),
    };
    if let Err(t) = landed_at {
        return verbs::kit_out_refused(&crate::kitout::Trouble::from(t));
    }
    let written = package_written(&path.display().to_string(), &landed.kit_id, landed.files as u64, &taken, &left_out, to.is_some());
    verbs::listed_plain(written, home.as_ref(), to.is_some(), zikaron_seal::exports::Kind::GrantPackage, &path)
}

/// `grant-package`'s affirmative answer for an export, built here only (the command line's own and the desktop's under
/// `--home` both answer by it).
pub(crate) fn package_written(path: &str, kit_id: &str, files: u64, originals: &[String], left_out: &[String], sealed: bool) -> Answer {
    out::affirmed(vec![
        (Key::Files, Value::Int(files)),
        (Key::KitId, s(kit_id)),
        (Key::LeftOut, Value::Arr(left_out.iter().map(|x| s(x)).collect())),
        (Key::Originals, Value::Arr(originals.iter().map(|x| s(x)).collect())),
        (Key::Path, s(path)),
        (Key::Sealed, Value::Bool(sealed)),
    ])
}

/// The key a package sealed to `root` goes to, as `kit-export --to` finds it (`verbs::key_by`, both ends' one judgement
/// `zikaron_send::recipient::key_for_root`): its key in office as a ledger of that root held here says it, else as the
/// succession book says it on the home's network or a read-only one, else the root, then found on chain. This
/// machine's proxy for the command line is taken.
fn key_of(root: &[u8; 20], r: &crate::sealed::Reading) -> Result<[u8; 33], Answer> {
    verbs::key_by(verbs::Seek::Home, root, Some(r), false)
}

/// Verify a grant package: opened from its seal first when it is addressed to one key (as `kit-verify` opens), read
/// out, judged as a package (§5.2) and its grant checked over what it carries (§7.5, the chain not read: a check that
/// needs the chain stays unknown); its originals taken out with `--originals-to`. The answer is the two law results,
/// `package` (§5.3) and `check` (§7.5), exit by the check's verdict.
fn verify(a: &Args, at: &str) -> Answer {
    let given = std::path::Path::new(at);
    let opened = match verbs::open_addressed(a, given) {
        Ok(o) => o,
        Err(answer) => return answer,
    };
    let p = opened.as_ref().map(|o| o.file.as_path()).unwrap_or(given);
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) => return out::denied(Reason::Unreadable, vec![(Key::Detail, s(&e.to_string()))]),
    };
    let pairs = match zikaron_glue::container::decode(&bytes) {
        Ok(x) => x,
        Err(b) => return verbs::grant_file_refused(zikaron_glue::grantfile::Refused::Shape(b)),
    };
    let o = match zikaron_glue::grantfile::open_pairs(&pairs) {
        Ok(o) => o,
        Err(r) => return verbs::grant_file_refused(r),
    };
    let en: zikaron_kit::v2::kit::Enumeration = pairs.iter().cloned().collect();
    let package = zikaron_kit::v2::kit::verify_grant_package(&en);
    let fragment = book::empty_fragment();
    let hops: Vec<(Vec<u8>, Option<Value>)> = o
        .hops
        .iter()
        .map(|h| {
            let input = book::check(h).ok().and_then(|e| book::ledger_of(&o.ledger, &e.id_hex(), &e.author)).and_then(|pile| book::root_of(&pile).ok().and_then(|root| book::input_of(&root, &pile, &fragment).ok()));
            (h.clone(), input)
        })
        .collect();
    let check = book::chain_check(&hops, a.now());
    let mut members = vec![("check".to_string(), check.clone()), ("package".to_string(), package)];
    if let Some(to) = a.one("originals-to") {
        match zikaron_glue::extract::take(p, std::path::Path::new(&to)) {
            Ok((_, landed)) => {
                members.push((Key::Path.as_str().to_string(), s(&to)));
                members.push((Key::Taken.as_str().to_string(), Value::Arr(landed.names.iter().map(|n| s(n)).collect())));
            }
            Err(r) => return verbs::extract_refused(r),
        }
    }
    drop(opened);
    members.sort_by(|x, y| x.0.cmp(&y.0));
    out::verbatim(verbs::verdict_exit(&check), Value::Obj(members))
}

/// `clean`: this machine's plain exports judged (`--yes` absent: the plan) or cleared (`--yes`), through the
/// credential (`--ledger` naming a home, whose machine's lists are read); with `--home` the desktop does it.
pub fn clean(a: &Args) -> Answer {
    crate::seam();
    let at = a.need("ledger");
    if !crate::sealed::is_home(&at) {
        out::misuse(Reason::Args, out::Subject::flag("ledger"), out::Said::LedgerNotHome);
    }
    let yes = yes_given(a);
    let r = match crate::sealed::read(&at, verbs::now_secs()) {
        Ok(r) => r,
        Err(t) => return crate::sealed::refused(&t),
    };
    let room = r.machine().join(zikaron_seal::exports::DIR);
    // An index that does not read is refused by name, never planned over as none (`zikaron_seal::exports::index_at`).
    let index = match zikaron_seal::exports::index_at(r.machine()) {
        Ok(x) => x,
        Err(t) => return crate::sealed::refused(&t),
    };
    let list = match r.exports_list() {
        Ok(x) => x,
        Err(t) => return crate::sealed::refused(&t),
    };
    // Its rows read the same way: an index that is not JSON, or holds no `kits` list, is refused before anything goes.
    let rows = match index.as_deref().map(zikaron_seal::exports::index_rows).transpose() {
        Ok(x) => x.unwrap_or_default(),
        Err(t) => return crate::sealed::refused(&t),
    };
    let plan = zikaron_seal::exports::plan(&rows, &list);
    if !yes {
        return cleaned(false, &rows_of(&plan).0, &rows_of(&plan).1);
    }
    let done = zikaron_seal::exports::remove(plan);
    let gone = done.removed_paths();
    if let Some(next) = index.as_deref().and_then(|b| zikaron_seal::exports::index_without(b, &gone)) {
        if let Err(t) = zikaron_seal::land::put_at(&room, zikaron_seal::exports::INDEX, &next) {
            return crate::sealed::refused(&t);
        }
    }
    let left: Vec<zikaron_seal::exports::Row> = list.into_iter().filter(|x| !gone.contains(&x.path)).collect();
    if let Err(t) = r.write_exports_list(&left) {
        return crate::sealed::refused(&t);
    }
    let (removed, kept) = rows_of(&done);
    cleaned(true, &removed, &kept)
}

/// Whether `--yes` was given: its one value is the word `yes` (every flag carries a value); any other is misuse.
pub(crate) fn yes_given(a: &Args) -> bool {
    match a.one("yes").as_deref() {
        None => false,
        Some(w) if w == crate::CLEAN_YES => true,
        Some(_) => out::misuse(Reason::Args, out::Subject::flag("yes"), out::Said::YesWord),
    }
}

/// A plan's two lists as the door carries them (`zikaron_glue::door::Cleared`).
fn rows_of(p: &zikaron_seal::exports::Plan) -> (Vec<zikaron_glue::door::Cleared>, Vec<zikaron_glue::door::Cleared>) {
    let row = |i: &zikaron_seal::exports::Item, why: Option<&zikaron_seal::exports::Why>| zikaron_glue::door::Cleared { kind: i.kind.word().to_string(), path: i.path.clone(), link: i.link.clone(), why: why.map(|w| w.word().to_string()) };
    (p.remove.iter().map(|i| row(i, None)).collect(), p.keep.iter().map(|(i, w)| row(i, Some(w))).collect())
}

/// `clean`'s answer, built here only (the credential's road and the desktop's under `--home` both answer by it):
/// `removed` (or, judged only, `planned`), each with its kind and place and, for a record package given a publish
/// address, that address (its copy there left untouched); `kept`, each with why; and `unlisted`: exports written
/// before this machine listed them are not in its lists and stay.
pub(crate) fn cleaned(done: bool, removed: &[zikaron_glue::door::Cleared], kept: &[zikaron_glue::door::Cleared]) -> Answer {
    let row = |c: &zikaron_glue::door::Cleared| {
        let mut m = vec![(Key::Kind.as_str().to_string(), s(&c.kind))];
        if let Some(l) = &c.link {
            m.push((Key::Link.as_str().to_string(), s(l)));
        }
        m.push((Key::Path.as_str().to_string(), s(&c.path)));
        if let Some(w) = &c.why {
            m.push((Key::Why.as_str().to_string(), s(w)));
        }
        Value::Obj(m)
    };
    let gone = if done { Key::Removed } else { Key::Planned };
    out::affirmed(vec![
        (Key::Kept, Value::Arr(kept.iter().map(row).collect())),
        (gone, Value::Arr(removed.iter().map(row).collect())),
        (Key::Unlisted, s(crate::CLEAN_UNLISTED)),
    ])
}
