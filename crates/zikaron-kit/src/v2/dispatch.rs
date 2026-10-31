//! One entrance that reads a client document by its `spec` (the client requirement that the reader never
//! picks a law): a `zikaron.kit/1` record kit, a fingerprint manifest, an acknowledgement, and a grant file
//! of `0.1.x` (a one-file kit carrying a `zikaron.kit/1` manifest) go to the `zikaron.kit/1` core of this
//! crate, read only; everything else goes to the `zikaron.kit/2` core, which names its own refusal. Nothing
//! here signs or issues a document.

use super::kit::{self, Enumeration};
use crate::doc::{self as doc1, Ack, Fpm, Reject};
use crate::kitdir::{self, KitVerdict as KitVerdict1};
use crate::tokens as t1;
use std::path::Path;
use zikaron::json::{self, Value};

/// Which law a document is read under.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Law {
    Kit1,
    Kit2,
}

/// The `spec` member of a canonical object, where it is a string.
fn spec_of(b: &[u8]) -> Option<String> {
    json::accept(b).ok()?.member("spec").and_then(Value::as_str).map(str::to_string)
}

/// The law of a kit by its manifest's bytes: `zikaron.kit/1` by that spec, `zikaron.kit/2` for every other
/// manifest (a missing, unreadable or unknown one included, which that law refuses by name).
pub fn manifest_law(manifest: Option<&[u8]>) -> Law {
    match manifest.and_then(spec_of) {
        Some(sp) if sp == t1::SPEC_KIT => Law::Kit1,
        _ => Law::Kit2,
    }
}

/// A record kit's verdict under the law its manifest names.
#[derive(Clone, Debug)]
pub enum KitReading {
    Kit1(KitVerdict1),
    Kit2(kit::KitVerdict),
}

/// A record kit given as an enumeration (a directory walked, or a one-file kit read).
pub fn read_kit(en: &Enumeration) -> KitReading {
    match manifest_law(en.get(super::tokens::MANIFEST).map(Vec::as_slice)) {
        Law::Kit1 => {
            let pairs: Vec<(String, Vec<u8>)> = en.iter().map(|(p, b)| (p.clone(), b.clone())).collect();
            KitReading::Kit1(kitdir::verify_enumeration(&pairs))
        }
        Law::Kit2 => KitReading::Kit2(kit::verify_kit(en)),
    }
}

/// A one-file kit (a record package, or a grant file of `0.1.x`): its layout is the same under both laws, so it
/// is read first and the manifest it carries names the law.
pub fn read_kit_file(bytes: &[u8]) -> KitReading {
    match kit::parse_one_file(bytes) {
        Ok(en) => read_kit(&en),
        Err(subject) => KitReading::Kit2(kit::KitVerdict::Fail { token: super::tokens::KitToken::Unreadable, subject: Some(subject) }),
    }
}

/// A kit directory: walked once, then read under the law its manifest names.
pub fn read_kit_dir(dir: &Path) -> KitReading {
    match kit::walk(dir) {
        Ok(en) => read_kit(&en),
        Err(subject) => KitReading::Kit2(kit::KitVerdict::Fail { token: super::tokens::KitToken::Unreadable, subject: Some(subject) }),
    }
}

/// A single document of `zikaron.kit/1` that has no `zikaron.kit/2` counterpart, read under that law.
#[derive(Clone, Debug)]
pub enum OldDocument {
    Fpm(Result<Fpm, Reject>),
    Ack(Result<Ack, Reject>),
}

/// A fingerprint manifest or an acknowledgement, by its `spec`; `None` for any other bytes.
pub fn read_old_document(b: &[u8]) -> Option<OldDocument> {
    match spec_of(b)?.as_str() {
        x if x == t1::SPEC_FPM => Some(OldDocument::Fpm(doc1::check_fpm(b))),
        x if x == t1::SPEC_ACK => Some(OldDocument::Ack(doc1::check_ack(b))),
        _ => None,
    }
}
