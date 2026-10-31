//! Entry assembly and signing. No byte shape or signature is invented here: the six members, the preimage, the
//! canonical bytes and the entry check of the law named are the one ledger reading's (`zikaron_glue::book::seal`);
//! the digest is the core's `entry::presig_and_digest` under that law's domain, the signature the core's
//! `cryptox::sign_digest` (RFC 6979 low s, law §5.7). Every entry this program writes is `zikaron/2`; the one
//! `zikaron/1` entry it writes is the succession that closes a ledger moving to `zikaron/2` (law §12.6,
//! `migrate`). Before landing, the entry passes its law's thirteen steps, or the verb fails with the law's token.
//!
//! This layer only arranges the arguments into a six-member object; a wrong arrangement is refused by the
//! law.

use crate::codes::Field;
use zikaron::entry as k1;
use zikaron::hexfmt;
use zikaron::json::Value;
use zikaron::tokens::Token;
use zikaron_glue::book::{self, Law};

/// An entry signed and past the thirteen steps, with its canonical bytes.
pub struct Sealed {
    pub bytes: Vec<u8>,
    pub entry: book::Entry,
}

/// Build an object from the field table (bodies and windows both).
pub fn shape(members: Vec<(Field, Value)>) -> Value {
    Value::Obj(
        members
            .into_iter()
            .map(|(k, v)| (k.as_str().to_string(), v))
            .collect(),
    )
}

/// The address of a private key (the §5.5 derivation, from the core).
pub fn address(key: &[u8; 32]) -> Option<String> {
    crate::seam();
    zikaron::cryptox::address_of_privkey(key).map(|a| hexfmt::encode(&a))
}

/// Build the envelope under `zikaron/2`, sign, run the thirteen steps. `prev` of `None` writes `null` (the genesis
/// position of law §4.3 step 8).
pub fn seal(author: &str, entry_type: &str, seq: u64, prev: Option<&str>, body: Value, key: &[u8; 32]) -> Result<Sealed, Token> {
    seal_under(Law::Two, author, entry_type, seq, prev, body, key)
}

/// [`seal`] under the law named (`zikaron/1` only for the closing succession of law §12.6).
pub fn seal_under(law: Law, author: &str, entry_type: &str, seq: u64, prev: Option<&str>, body: Value, key: &[u8; 32]) -> Result<Sealed, Token> {
    crate::seam();
    match book::seal(law, author, entry_type, seq, prev, body, |pre, domain| sign(pre, domain, key)) {
        book::Sealed::Done(e) => Ok(Sealed { bytes: e.bytes.clone(), entry: e }),
        book::Sealed::Refused(t) | book::Sealed::Signer(t) => Err(t),
    }
}

/// Sign a preimage under a domain; returns the hex65 signature. The ledger laws' entry domains come from
/// `zikaron_glue::book::Law::domain`.
///
/// A key that cannot sign is reported as law §5's `E_SIG_RECOVER`: that token says the signature does not
/// recover a signer, which is what such a key produces. Out-of-range keys were already refused as misuse by
/// `args::key`.
pub fn sign(preimage: &[u8], domain: &str, key: &[u8; 32]) -> Result<String, Token> {
    crate::seam();
    let (_, digest) = k1::presig_and_digest(preimage, domain);
    let (r, s, v) = match zikaron::cryptox::sign_digest(key, &digest) {
        Some(x) => x,
        None => return Err(Token::SigRecover),
    };
    let mut raw = Vec::with_capacity(65);
    raw.extend_from_slice(&r);
    raw.extend_from_slice(&s);
    raw.push(v);
    Ok(hexfmt::encode(&raw))
}
