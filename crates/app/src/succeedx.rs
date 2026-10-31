//! Succession desk. The semantics of transferring rights are in the core; this layer only lays out
//! parameters and raises alarms.
//!
//! One key, one ledger (law §7.5): succession only goes to a new key, so `to` should never be a key that has
//! opened its own ledger. This desk checks the part it can see: it scans that address on the declared basis,
//! and any anchor it has sent turns red.
//!
//! Whether `to` has a genesis entry is invisible here: genesis is bytes, and the chain holds only anchor
//! hashes. So this layer guards the half of the rule visible on chain and says so in the UI. Finding nothing
//! does not prove the key is new; the UI then says "zero found", not "it is a new key".
//!
//! Once the succession entry is anchored, this desk has handed over: [`handed_over`] reads the ledger and
//! answers whose ledger this is from now on, and `Shell::writable` asks it. So the old machine becoming
//! read-only is not a separate hookup but part of the same writer predicate.

use crate::fault::{Fault, Known};
use crate::key::Address;
use zikaron::json::Value;

/// The two preset kinds (law §6.7: any token is a legal value; these two are ready-made choices for the UI).
pub const KIND_HANDOVER: &str = "handover";
pub const KIND_ROTATION: &str = "keyrotation";

/// The kinds offered in the UI: the screen shows plain words, and the entry holds the token. Ordered as in
/// the dropdown.
pub const KINDS: [&str; 2] = [KIND_ROTATION, KIND_HANDOVER];

/// Fill the two fields this desk completes for the person: an empty effective time means the moment of
/// signing (`now`, from the shell's clock); an empty note means the kind's plain words (other tokens have
/// none, so the note stays empty and [`succession_body`] refuses the missing field). Values the person gave
/// are used as given. Returns (effective time, note).
pub fn fill(kind: &str, effective: &str, statement_md: &str, now: u64) -> (String, String) {
    let effective = if effective.trim().is_empty() { now.to_string() } else { effective.to_string() };
    let statement = if statement_md.trim().is_empty() { kind_words(kind).unwrap_or("").to_string() } else { statement_md.to_string() };
    (effective, statement)
}

/// A kind's plain words (shown in the dropdown, and written into the entry when "note" is empty). Tokens
/// beyond the two have none.
pub fn kind_words(kind: &str) -> Option<&'static str> {
    use crate::lang::{t, Key};
    match kind.trim() {
        KIND_ROTATION => Some(t(Key::SucceedKindRotation)),
        KIND_HANDOVER => Some(t(Key::SucceedKindHandover)),
        _ => None,
    }
}

/// The body of `succession` (law §6.7: `to` hex20, `kind` token, `effective` int, `statement_md` prose, all
/// four required).
pub fn succession_body(
    to: &str,
    kind: &str,
    effective: &str,
    statement_md: &str,
) -> Result<Value, Fault> {
    // Public functions emit their trace mark, so direct calls that bypass `apply` (tests, the CLI) are traced
    // too.
    crate::trace::mark(crate::feature::Feature::W11);
    let need = |s: &str, what: &str| -> Result<String, Fault> {
        let t = s.trim();
        if t.is_empty() {
            return Err(Fault::known(Known::FieldMissing, what.to_string()));
        }
        Ok(t.to_string())
    };
    let eff: u64 = crate::fault::whole_within_ceiling(effective, crate::lang::Key::Tail217)?;
    Ok(Value::Obj(vec![
        ("effective".to_string(), Value::Int(eff)),
        ("kind".to_string(), Value::Str(need(kind, "kind")?)),
        ("statement_md".to_string(), Value::Str(need(statement_md, "statement_md")?)),
        ("to".to_string(), Value::Str(need(to, "to")?)),
    ]))
}

/// The reading of one scan for `to`.
pub struct Sighting {
    pub to: Address,
    /// How many anchors this address sent on the declared basis. Zero does not prove the key is new.
    pub anchors: usize,
    /// How many endpoints were asked.
    pub asked: usize,
}

impl Sighting {
    /// Red when the address has sent any anchor.
    pub fn red(&self) -> bool {
        self.anchors > 0
    }
}

/// Run one basis scan for `to`. The basis is built here from that address (the sender this pass scans); the
/// scan is still the anchoring crate's, and judging "is this a basis" is still the core's.
pub fn look_at(
    eps: &[crate::chainx::Endpoint],
    ground: &crate::auditx::Ground,
    to: &Address,
) -> Result<Sighting, Fault> {
    if eps.is_empty() {
        return Err(Fault::known(Known::NoEndpoint, crate::lang::t(crate::lang::Key::Tail218).to_string()));
    }
    let mut g = ground.clone();
    g.senders = vec![to.hex()];
    let scanned = crate::auditx::scan_once(eps, &g)?;
    Ok(Sighting { to: *to, anchors: scanned.anchors, asked: scanned.asked })
}

/// Whether `to` holds a seat of an identity on this machine (its root, its key in office, a key that held it before,
/// or one made ready next): such a key holds office in a ledger this machine keeps, and a seat is handed only to a key
/// that holds none (law §7.5). Refused by name.
pub fn seated_here(reg: &crate::identity::Registry, to: &Address) -> Result<(), Fault> {
    for row in &reg.rows {
        for seat in crate::roles::Role::ALL {
            let Some(o) = row.office(seat) else { continue };
            let held = row.address(seat) == Some(*to) || o.current == to.0 || o.former.contains(&to.0) || o.next == Some(to.0);
            if held {
                return Err(Fault::known(Known::AlreadyRooted, to.hex()));
            }
        }
    }
    Ok(())
}

/// Whether the family's succession book on `chain` has seated `to` (where the book reads: its row, its code equal to
/// the lock): its root is another key, or it has entered the book (declared or taken a record up). Such a key holds
/// office elsewhere (law §7.5). Refused by name; a chain with no book, or a book of other code, says nothing.
pub fn seated_in_book(eps: &[crate::chainx::Endpoint], chain: u64, to: &Address) -> Result<(), Fault> {
    let crate::chainx::book::State::At(at) = crate::chainx::book::state(eps, chain)? else { return Ok(()) };
    let root = crate::chainx::book::address(eps, chain, &at, zikaron_anchor::book::Call::Root, &to.0)?;
    if root != to.0 || crate::chainx::book::entered(eps, chain, &at, &to.0)? {
        return Err(Fault::known(Known::AlreadyRooted, to.hex()));
    }
    Ok(())
}

/// Who writes this ledger from now on, read through the one ledger reading (`zikaron_glue::book`, both
/// segments): the key in office at the ledger's last position (law §7.3, the walk over the lineage of §7.4).
///
/// `Some(new key address)` means this desk has handed over: this key signed a succession of the ledger that
/// moves the seat to another key, and the key in office is not this one. `None` means this key may still
/// write, or never held the seat here. Without a local key it returns `None`: ownership cannot be asked yet,
/// and writing has two other gates, the lock and the pen.
///
/// Anyone can copy entries into a ledger directory; the reading walks only ledger entries (the lineage of
/// law §7.4 drops successions signed outside it), so a succession another key signed never makes this key read
/// as "handed over", and a seat handed back to this key is this key's again. The ledger page banner and the
/// write gates (`identity::delete`'s first check, the entry-writing gate) all ask here.
pub fn handed_over(items: &[Vec<u8>], mine: Option<Address>) -> Option<String> {
    let me = mine?.hex();
    // An unrecognizable root (no genesis, forked root) means the lineage cannot be computed, and this ledger
    // was handed to no one.
    let read = zikaron_glue::book::read(items, &zikaron_glue::book::empty_fragment()).ok()?;
    let wrote = read.successions().any(|e| e.author.eq_ignore_ascii_case(&me) && e.to().is_some_and(|to| !to.eq_ignore_ascii_case(&me)));
    if !wrote {
        return None;
    }
    read.office.filter(|o| !o.eq_ignore_ascii_case(&me))
}
