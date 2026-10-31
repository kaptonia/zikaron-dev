//! Entry assembly (used by every page that writes an entry). No byte of form or signature is invented here.
//!
//! Every entry this program writes is a `zikaron/2` entry (law §4): the six members, the preimage, the
//! canonical bytes and the law's entry check come from the one ledger reading (`zikaron_glue::book::seal`); the
//! signature from this crate's `sign::sign_entry` (the domain fixed there by the law, a closed type). A failure is
//! reported with the law's rejection token.
//!
//! This module only lays the parameters out. A mistake is refused at once by the core, so an error here is the
//! law's rejection token, not a message made up by the shell.

use crate::fault::{Fault, Known};
use crate::key::Secret;
use zikaron::json::Value;
use zikaron_glue::book::{self, Law};

/// Name of a body member. Like the envelope names above, body member names are JSON keys, defined here once
/// so other modules use them instead of spelling their own.
///
/// Not to be confused with the kit crate's `Rule::NoteMd`, a rule name in kit law §7 unrelated to this key.
pub const NOTE_MD: &str = "note_md";

/// A grant's optional member naming the history entry it points to (law §6.3). A JSON key name that happens
/// to share its spelling with an entry kind (law §6).
pub const HISTORY: &str = "history";

/// An entry signed and passed through the core's entry check.
pub struct Sealed {
    pub bytes: Vec<u8>,
    pub id: String,
    /// The sequence number written into it.
    pub seq: u64,
}

/// Builds the envelope under `zikaron/2`, signs it and runs the law's entry check. A `prev` of `None` writes
/// `null` (the genesis position, law §4.3 step 8).
pub fn seal(
    secret: &Secret,
    entry_type: &str,
    seq: u64,
    prev: Option<&str>,
    body: Value,
) -> Result<Sealed, Fault> {
    seal_under(Law::Two, secret, entry_type, seq, prev, body)
}

/// [`seal`] under the law named: `zikaron/1` only for the succession that closes a ledger moving to
/// `zikaron/2` (law §12.6).
pub fn seal_under(law: Law, secret: &Secret, entry_type: &str, seq: u64, prev: Option<&str>, body: Value) -> Result<Sealed, Fault> {
    let author = secret
        .address()
        .ok_or_else(|| Fault::known(Known::KeyMalformed, crate::lang::t(crate::lang::Key::Tail013).to_string()))?
        .hex();
    match book::seal(law, &author, entry_type, seq, prev, body, |pre, _| crate::sign::sign_entry(secret, pre, law)) {
        book::Sealed::Done(e) => Ok(Sealed { id: e.id_hex(), bytes: e.bytes, seq }),
        book::Sealed::Refused(t) => Err(Fault::entry_refused(t)),
        book::Sealed::Signer(f) => Err(f),
    }
}

/// Genesis: `seq` 0, `prev` `null`, one line of prose in the body (law §6.1).
pub fn genesis(secret: &Secret, statement_md: &str) -> Result<Sealed, Fault> {
    seal(secret, book::Kind::Genesis.as_str(), 0, None, book::genesis_body(statement_md, None))
}
