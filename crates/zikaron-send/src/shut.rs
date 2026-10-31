//! The write gates a home keeps, judged from what is on disk, for every road that sends its anchors: the sender
//! asks them the same way for the desktop and for the command line with its credential, before anything is asked
//! of the chain (the desktop's `Shell::may_write_entries` keeps the same three from what it holds).
//!
//! - **The read-only mark** (`zikaron_seal::unfetched`): a restored identity's home not yet fetched, or one whose
//!   chain holds anchors its ledger lacks, sends nothing until its tail is checked.
//! - **A broken ledger**: its own entries give a hard finding (the one ledger reading offline,
//!   `zikaron_glue::book`, the label `BROKEN_CHAIN`); anchoring them would put the break on chain.
//! - **Handed off** (`zikaron_seal::pens`): a ledger this machine handed to another place is not written here
//!   until it comes back.

use crate::{Code, End, Trouble, Why};
use zikaron::json::Value;
use zikaron_seal::unfetched::State;

/// Ask the three for `end`'s home, in the desktop's order: the mark, the ledger, the pen.
pub fn check<E: End>(end: &E) -> Result<(), E::Fail> {
    match end.mark()? {
        Some(State::Unfetched) => return Err(Trouble::text(Code::NotFetched, "").into()),
        Some(State::NewerElsewhere { missing }) => return Err(Trouble::text(Code::NewerElsewhere, missing.to_string()).into()),
        None => {}
    }
    let pile = end.pile()?;
    let names = breaks(&pile);
    if !names.is_empty() {
        return Err(Trouble::new(Code::Broken, Why::Text(names.join(" "))).into());
    }
    // The pen is kept under the earliest genesis's id (a continued ledger's `zikaron/1` genesis).
    let Some(root) = zikaron_glue::book::root_entry(&pile).map(|e| e.id) else { return Ok(()) };
    match zikaron_seal::pens::may_write(&end.machine()?, &root) {
        Err(t) if t.code == zikaron_seal::Code::HandedOff => Err(Trouble::text(Code::HandedOff, t.tail).into()),
        // The list itself not read: the sealed layer's own trouble, as the end words it, not one of the gates.
        Err(t) => Err(t.into()),
        Ok(()) => Ok(()),
    }
}

/// The hard findings the one ledger reading gives this pile offline (sorted, each name once): what makes its
/// label `BROKEN_CHAIN`. A pile with no single root is not read here, and gives none.
pub fn breaks(pile: &[Vec<u8>]) -> Vec<String> {
    let Ok(read) = zikaron_glue::book::read(pile, &zikaron_glue::book::empty_fragment()) else { return Vec::new() };
    let mut names: Vec<String> = read
        .rows("findings")
        .iter()
        .filter(|f| matches!(f.member("hard"), Some(Value::Bool(true))))
        .filter_map(|f| f.member("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    names.sort();
    names.dedup();
    names
}
