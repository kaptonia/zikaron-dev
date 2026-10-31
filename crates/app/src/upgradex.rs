//! Moving a seat's `zikaron/1` ledger to `zikaron/2` (law §12.6, §5.7), one step at a time, each step judged from
//! the ledger and the chain as they stand and never from a note of how far it got: a run cut short anywhere is
//! taken up from the same reading, and nothing is signed or sent twice.
//!
//! 1. Every old ledger entry anchored (queued and sent; the queue takes them in ledger order).
//! 2. The `zikaron/1` succession that closes the ledger, written by the key in office to itself
//!    (`book::next_move`, the reading `migrate` takes too), anchored alone, and read on chain.
//! 3. The `zikaron/2` genesis continuing it, anchored only once the chain's head is later in time than the
//!    closing succession's record (the sender's fence), and read on chain: the ledger reads continued.
//! 4. Continued: every write is `zikaron/2` from then on.
//!
//! A key in office that handed the seat to another key under `zikaron/1`, or that is not the key in office, closes
//! nothing (law §12.6): the upgrade is refused with the way out.

use zikaron::json::Value;
use zikaron_glue::book::{self, Form, Kind, Law};

/// Where a seat's upgrade stands. Closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Nothing to move: a `zikaron/2` ledger from its genesis, or no ledger, or no key here.
    Nothing,
    /// The key here cannot close the ledger: it handed the seat to another key under `zikaron/1` (or is not the
    /// key in office). Refused; the way out is to hand the seat, under `zikaron/1`, to a key that never held it and
    /// move from that key.
    Handed,
    /// Step 1: this many old ledger entries are not anchored yet.
    Anchor { owed: usize },
    /// Step 2: the closing succession is to be written.
    Close,
    /// Step 2: the closing succession (its id) is written and not yet read on chain.
    Closing { id: String },
    /// Step 3: the genesis continuing it is to be written.
    Genesis,
    /// Step 3: the genesis (its id) is written and not yet on chain.
    Continuing { id: String },
    /// Step 4: the ledger reads continued and its genesis is on chain.
    Done,
}

impl Stage {
    /// The step it is at (1 to 4); `None` with nothing to move or refused.
    pub fn step(&self) -> Option<usize> {
        match self {
            Stage::Nothing | Stage::Handed => None,
            Stage::Anchor { .. } => Some(1),
            Stage::Close | Stage::Closing { .. } => Some(2),
            Stage::Genesis | Stage::Continuing { .. } => Some(3),
            Stage::Done => Some(4),
        }
    }

    /// Whether the seat still has an upgrade before it (the wizard comes up for it).
    pub fn pending(&self) -> bool {
        !matches!(self, Stage::Nothing | Stage::Done)
    }

    /// The machine name, as the door hands it on.
    pub fn as_str(&self) -> &'static str {
        match self {
            Stage::Nothing => "nothing",
            Stage::Handed => "handed",
            Stage::Anchor { .. } => "anchor",
            Stage::Close => "close",
            Stage::Closing { .. } => "closing",
            Stage::Genesis => "continue",
            Stage::Continuing { .. } => "continuing",
            Stage::Done => "done",
        }
    }
}

/// Where the upgrade of the ledger `items` stands for `me` (the key in office here), under the chain records of
/// `fragment` (the last self-audit's; none read: no record). An entry counts as anchored only where a counted
/// record of the reading anchors it.
pub fn stage(items: &[Vec<u8>], fragment: Option<&Value>, me: Option<&str>) -> Stage {
    // A ledger with no `zikaron/1` entry has nothing to move: answered without reading it through both laws.
    if !items.iter().any(|b| book::check(b).is_ok_and(|e| e.law == Law::One)) {
        return Stage::Nothing;
    }
    let empty = book::empty_fragment();
    let Ok(read) = book::read(items, fragment.unwrap_or(&empty)) else { return Stage::Nothing };
    match read.form {
        Form::New => return Stage::Nothing,
        // Continued once the closing succession is on chain; done once the genesis is too (its record, later than
        // the cut, is the new segment's).
        Form::Continued => {
            let anchored = read.anchored_ids();
            let genesis = read.entries[read.old_len..].iter().find(|e| e.seq == 0 && e.kind == Kind::Genesis).map(|e| e.id_hex());
            return match genesis {
                Some(id) if !anchored.contains(&id.to_ascii_lowercase()) => Stage::Continuing { id },
                _ => Stage::Done,
            };
        }
        Form::Old | Form::Pending => {}
    }
    let Some(me) = me else { return Stage::Nothing };
    let in_office = read.entries[..read.old_len].is_empty() || office_of_old(&read).is_some_and(|o| o.eq_ignore_ascii_case(me));
    if read.handed_off_old(me) || !in_office {
        return Stage::Handed;
    }
    let anchored = read.anchored_ids();
    let on_chain = |id: &str| anchored.contains(&id.to_ascii_lowercase());
    let closing = read.closing_by(me).map(|e| e.id_hex());
    let owed = read.entries[..read.old_len].iter().filter(|e| Some(e.id_hex()) != closing && !on_chain(&e.id_hex())).count();
    if owed > 0 {
        return Stage::Anchor { owed };
    }
    let Some(closing) = closing else { return Stage::Close };
    if !on_chain(&closing) {
        return Stage::Closing { id: closing };
    }
    match genesis_of(items, &read.root, &closing) {
        None => Stage::Genesis,
        Some(id) => Stage::Continuing { id },
    }
}

/// The key in office over the old segment: the `zikaron/1` lineage's last `to`, its root without a succession.
fn office_of_old(read: &book::Ledger) -> Option<String> {
    let old = &read.entries[..read.old_len];
    let mut at = old.iter().find(|e| e.seq == 0 && e.kind == Kind::Genesis)?.author.clone();
    let mut successions: Vec<&book::Entry> = old.iter().filter(|e| e.kind == Kind::Succession).collect();
    successions.sort_by_key(|e| e.seq);
    for s in successions {
        if s.author.eq_ignore_ascii_case(&at) {
            if let Some(to) = s.to() {
                at = to.to_string();
            }
        }
    }
    Some(at)
}

/// The id of the `zikaron/2` genesis in `items` that continues `root` from `closing`, when one is there.
pub fn genesis_of(items: &[Vec<u8>], root: &str, closing: &str) -> Option<String> {
    items
        .iter()
        .filter_map(|b| book::check(b).ok())
        .filter(|e| e.law == Law::Two && e.seq == 0 && e.kind == Kind::Genesis)
        .find(|e| e.continues().is_some_and(|(r, c)| r.eq_ignore_ascii_case(root) && c.eq_ignore_ascii_case(closing)))
        .map(|e| e.id_hex())
}

/// The ids of the old ledger entries not anchored yet (step 1's queue), the closing succession apart.
pub fn owed(items: &[Vec<u8>], fragment: Option<&Value>, me: &str) -> Vec<String> {
    let empty = book::empty_fragment();
    let Ok(read) = book::read(items, fragment.unwrap_or(&empty)) else { return Vec::new() };
    let anchored = read.anchored_ids();
    let closing = read.closing_by(me).map(|e| e.id_hex());
    read.entries[..read.old_len]
        .iter()
        .map(|e| e.id_hex())
        .filter(|id| Some(id) != closing.as_ref() && !anchored.contains(&id.to_ascii_lowercase()))
        .collect()
}

/// The kinds of work the confirmed upgrade starts by itself (`Win::upgrade_walk`): an estimate, a send, a read of the
/// chain. A refusal of any of them stops the walk, a fence not yet passed alone excepted.
pub const WALKED: [crate::task::Kind; 3] = [crate::task::Kind::Gas, crate::task::Kind::Anchor, crate::task::Kind::Audit];
