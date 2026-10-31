//! Signing API for the anchor key. Only the entry domains of the two ledger laws are exposed.
//!
//! Law §5.7: the anchor key never holds funds, never delegates and never carries code, and the
//! interface never offers a way to send funds or delegate with it. In code, the dangerous form is a general signing
//! function, `sign(bytes)` or `sign(domain, bytes)`: with it, `personal_sign` and EIP-7702 authorizations are
//! one string away at the caller, and "nobody pass that string" is a convention, not structure.
//!
//! So the design has two layers:
//!
//! 1. The domain type is closed ([`Law`]), not `&str`. It wraps the core's closed type and has no other
//!    constructor, so passing a domain string in cannot even be written, misspelled or not.
//! 2. One function per face, each with its domain fixed in its body. Signing another domain is not merely
//!    forbidden: there is no function to call, and no parameter chooses a domain.
//!
//! [`Face`] names what the key signs: an entry, under the domain of the law the entry is written under
//! (`zikaron/2` for every entry this program writes; `zikaron/1` only for the succession that closes a ledger
//! moving to `zikaron/2`, law §12.6). [`domains`] is computed from this table, so an added domain shows up in the
//! UI and the self-check suite at once.
//!
//! The private key bytes are lent by the `key` layer ([`crate::key::Secret::with_sign_key`]) for exactly the
//! call in [`seal`]: this file does not keep them and cannot get them a second time (see the `key` module
//! header, "five exits").

/// The anchor key layer. The file is still `src/key.rs` (re-exported in `lib.rs`); it is a child module only
/// so that the key-lending exit is visible to this file alone.
#[path = "key.rs"]
pub mod key;

use crate::fault::{Fault, Known};
use crate::key::Secret;
use zikaron::cryptox;
use zikaron::entry as k1;
use zikaron::hexfmt;

/// The closed domain type. It wraps the closed type of the two ledger laws (`zikaron_glue::book::Law`); a free
/// string cannot be expressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Law {
    /// The entry domain of one ledger law (each law's §5).
    Entry(zikaron_glue::book::Law),
}

impl Law {
    /// This domain's literal, taken from the cores' closed types; this layer spells nothing itself.
    pub fn as_str(self) -> &'static str {
        match self {
            Law::Entry(l) => l.domain(),
        }
    }
}

/// What this key signs: entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    /// Entry (law §5: the domain of the law every entry this program writes is under).
    Entry,
}

impl Face {
    pub const ALL: [Face; 1] = [Face::Entry];

    pub fn as_str(self) -> &'static str {
        match self {
            Face::Entry => "entry",
        }
    }

    /// Which domain this face signs. The face-to-domain mapping exists only here.
    pub fn law(self) -> Law {
        match self {
            Face::Entry => Law::Entry(zikaron_glue::book::Law::Two),
        }
    }

    /// The literal of this face's domain.
    pub fn domain(self) -> &'static str {
        self.law().as_str()
    }

    /// Parse a face from its short name. Unknown names give `None`.
    pub fn parse(short: &str) -> Option<Face> {
        Face::ALL.into_iter().find(|f| f.as_str() == short)
    }
}

/// Sign once, returning `0x` plus 130 hex digits (r‖s‖v, `zikaron/1` §5.4).
///
/// The third argument takes [`Law`]: the union of the core's closed domain types, not a string.
fn seal(s: &Secret, preimage: &[u8], domain: Law) -> Result<String, Fault> {
    let digest = digest_under(preimage, domain);
    // Every call to the primitive that actually signs is in this file. The key layer lends the private key
    // bytes for exactly this statement; this file does not keep them and cannot get them twice.
    //
    // The third returned member is already v (27 or 28), not the recovery id: adding 27 again would fail the
    // core's `SigV` check. The CLI's `entry::sign` does the same.
    let (r, sv, v) = s
        .with_sign_key(|k| cryptox::sign_digest(k, &digest))
        .ok_or_else(|| Fault::known(Known::SignFailed, format!("domain {}", domain.as_str())))?;
    let mut out = Vec::with_capacity(65);
    out.extend_from_slice(&r);
    out.extend_from_slice(&sv);
    out.push(v);
    Ok(hexfmt::encode(&out))
}

/// The 32 bytes actually signed after the domain prefix. Computed only here (`zikaron/1` §5.2 to §5.3 is the
/// core's).
///
/// The signing statement (`seal`) and the copy handed to tests for outside verification use this one
/// function; computing the digest in two places would leave "what is verified outside is what was signed
/// inside" unsupported.
fn digest_under(preimage: &[u8], domain: Law) -> [u8; 32] {
    k1::presig_and_digest(preimage, domain.as_str()).1
}

/// As `digest_under`, with the domain taken from the face (a closed table; callers cannot pass a free string).
///
/// Tests hand it to an outside signature verifier (what `cast wallet verify --no-hash` needs), so they need
/// not recompute the core's rules.
pub fn digest_as(preimage: &[u8], face: Face) -> [u8; 32] {
    digest_under(preimage, face.law())
}

/// Entry, under the entry domain of the law named (a closed type; callers cannot pass a string).
pub fn sign_entry(s: &Secret, preimage: &[u8], law: zikaron_glue::book::Law) -> Result<String, Fault> {
    seal(s, preimage, Law::Entry(law))
}

/// The signing port the sender asks through (`zikaron_send::batch::Signer`): the only place an anchoring
/// transaction is signed. The key is lent here alone (`with_tx_key`, visible to this file only), to
/// `send::sign_at` (a registry call to `registry` with the hashes, or the given call data), at the given nonce;
/// asking the nonce, broadcasting and every refusal are the sender's.
impl zikaron_send::batch::Signer for Secret {
    fn from(&self) -> Option<[u8; 20]> {
        self.address().map(|a| a.0)
    }

    fn sign(&self, chain: u64, registry: Option<[u8; 20]>, hashes: &[[u8; 32]], input: Option<Vec<u8>>, fees: zikaron_anchor::send::Fees, nonce: u64) -> Result<(Vec<u8>, [u8; 32]), zikaron_anchor::rpc::Trouble> {
        self.with_tx_key(|k| zikaron_anchor::send::sign_at(k, chain, zikaron_anchor::send::Form::Registry, registry, hashes, input, fees, nonce))
    }
}

/// The signing port for one transaction that is not an anchor (`zikaron_send::one`): a call to the family's
/// succession book (`declare` from the key in office, `accede` from the key taking the seat) or a plain transfer of
/// gas to that key. The key is lent here alone, for exactly that signature (`send::sign_plain`). It signs no domain:
/// nothing here signs a message, an authorization or an entry.
impl zikaron_send::one::PlainSigner for Secret {
    fn from(&self) -> Option<[u8; 20]> {
        self.address().map(|a| a.0)
    }

    fn sign_plain(&self, chain: u64, to: [u8; 20], value: u64, data: &[u8], fees: zikaron_anchor::send::Fees, nonce: u64) -> Result<(Vec<u8>, [u8; 32]), zikaron_anchor::rpc::Trouble> {
        self.with_plain_key(|k| zikaron_anchor::send::sign_plain(k, chain, to, value, data, fees, nonce))
    }
}

/// Sign by face. The window and tests go through here; this is the only face-to-function mapping.
pub fn sign_as(s: &Secret, preimage: &[u8], face: Face) -> Result<String, Fault> {
    match face {
        Face::Entry => sign_entry(s, preimage, zikaron_glue::book::Law::Two),
    }
}

/// Every domain this key signs, computed from the face table. The UI and the self-check suite both use it,
/// so an added domain is visible at once.
pub fn domains() -> Vec<&'static str> {
    Face::ALL.iter().map(|f| f.domain()).collect()
}

// ───────────────────────── Seat × domain ─────────────────────────

/// What the key is used for this time: one variant per signing face, plus sending an anchoring transaction.
///
/// Derived from [`Face`], so an added domain adds a variant here (the self-check suite counts both and
/// compares).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// Sign a face.
    Sign(Face),
    /// Send an anchoring transaction (signed through this key's port to the sender, `zikaron_send::batch::Signer`).
    /// Not a signing domain: it signs a transaction, with the same key.
    Anchor,
}

impl Use {
    /// All uses: one per face, plus anchoring.
    pub fn all() -> Vec<Use> {
        Face::ALL.iter().map(|f| Use::Sign(*f)).chain([Use::Anchor]).collect()
    }

    /// This member's short name (the face's short name, or `anchor`).
    pub fn as_str(self) -> &'static str {
        match self {
            Use::Sign(f) => f.as_str(),
            Use::Anchor => "anchor",
        }
    }
}

/// Whether `seat` may use this key for `u`. Every cell of `Role::ALL` × [`Use::all`] has exactly one answer.
///
/// If fetching the signing key only asked "does the current seat own the open home" and not "which domain is
/// this", the grantee seat could sign co-signatures, and readers of the chain could not tell what each seat
/// signed. A seat check inside each signing function would be forgotten with the next domain. Instead the
/// domain-to-seat mapping lives only here: every key user names its use and passes it in, and this table
/// decides (refusals use `SEAT_DOMAIN`).
///
/// * Entry: both seats. "Its own ledger" is enforced by a separate check at key fetching (the current seat
///   must own the open home, see `action::signing_key`), so relicensing (`zikaron.kit/1` §10.4: the grantee
///   opens their own ledger and signs their own entries) works, and signing into someone else's ledger is
///   impossible.
/// * Anchoring: both seats, each anchoring the queued entries of its own ledger.
pub fn seat_may(seat: crate::roles::Role, u: Use) -> bool {
    use crate::roles::Role;
    match (seat, u) {
        // Entry: each seat signs its own ledger.
        (Role::Author, Use::Sign(Face::Entry)) | (Role::Grantee, Use::Sign(Face::Entry)) => true,
        // Anchoring: each seat anchors its own ledger.
        (Role::Author, Use::Anchor) | (Role::Grantee, Use::Anchor) => true,
    }
}

/// Which seat this use belongs to (the reverse lookup, so a refusal can say which seat to switch to). Uses
/// open to both seats return `None`.
pub fn seat_for(u: Use) -> Option<crate::roles::Role> {
    let allowed: Vec<crate::roles::Role> = crate::roles::Role::ALL.into_iter().filter(|r| seat_may(*r, u)).collect();
    match allowed.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}
