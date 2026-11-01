//! Changing a seat's key in office, keeping its root (law §6.5, §7.3–§7.4, §5.7): the seat's ledger writes
//! `succession{kind: keyrotation, to}` naming a key this identity makes for itself, and from then on that key signs
//! and anchors while the root stays the address the seat is known by. Each seat of an identity changes its key on its
//! own, with its own generation.
//!
//! Where the next key comes from:
//! - the same recovery words, the seat's key of the next generation's group (`family::path_at`): never used, by
//!   construction, and recovered with the words;
//! - new recovery words, made and copied here: their seat key of group 0; the identity's seed (and, for the primary
//!   identity, the recovery seal) becomes the new words once the succession is written;
//! - for an identity of one existing key: a key drawn from the system's entropy.
//!
//! The order, every step judged from the register, the ledger, the last self-audit and the chain as they stand (a run
//! cut short anywhere is taken up from the same reading, and nothing is signed or sent twice):
//! 1. every entry the key in office signed is on chain, or the change does not start ([`Stage::Owed`]); the
//!    succession book reads on every chain of the basis (its row, its code equal to the lock), or the change does not
//!    start, and the chains it does not read on are named ([`Stage::Bookless`]);
//! 2. the next key is made and kept in the vault, named in the register as the seat's next ([`Stage::Ready`] →
//!    `next`);
//! 3. on every chain of the basis, the key in office declares the next key in the book ([`Stage::Declare`]);
//! 4. the next key holds enough on every chain of the basis for what it sends next: the succession's anchor and the
//!    book's `accede` ([`Stage::Fund`]; estimated, never a fixed figure);
//! 5. the key in office signs the succession; the register names the next key in office, one generation on
//!    ([`Stage::Write`]); the key it replaces signs and sends nothing more;
//! 6. the succession goes on every chain of the basis, at a later block time than every record before it, sent by the
//!    key now in office (the queue, [`Stage::Anchoring`]);
//! 7. the key now in office takes the record up in the book ([`Stage::Accede`]).
//!
//! The next key may instead be a given address, whose private key is not on this machine ([`stage_given`]): steps 1 and
//! 3 as above; the succession is written with `kind` `handover`, so this seat's register stays as it is and this
//! machine reads the ledger from then on; the key that wrote it puts it on chain ([`stage_handed`]). Step 7 is the given
//! key's own, wherever it holds the ledger: the book's `pending` names it there ([`stage`]).

use crate::key::Address;
use zikaron::json::Value;
use zikaron_glue::book;

/// How much more than the estimate the next key is given (the estimate times this): fees move between the estimate
/// and the send.
pub const GAS_MARGIN: u128 = 2;

/// Where the next key comes from. Closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The same recovery words, the next generation's group.
    SameWords,
    /// New recovery words (made and copied first), group 0.
    NewWords,
    /// A key drawn from the system's entropy (an identity of one existing key).
    Drawn,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::SameWords => "same-words",
            Source::NewWords => "new-words",
            Source::Drawn => "drawn",
        }
    }
}

/// The succession book on one chain, as read now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Book {
    /// No book on this chain (no row), or its address holds other code: neither read nor written.
    Off,
    Wrong,
    /// The book read: the key the key in office has declared (zero for none), and the root's current key.
    Read { pending: [u8; 20], current: [u8; 20] },
}

/// Why the succession book does not read on a chain. Closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    /// The chain has no book row.
    NoRow,
    /// The book's address holds other code than the lock's.
    WrongCode,
}

impl Lack {
    pub fn as_str(self) -> &'static str {
        match self {
            Lack::NoRow => "no-row",
            Lack::WrongCode => "wrong-code",
        }
    }
}

/// What the chain says about one chain of the basis for this change, read in the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chain {
    pub chain: u64,
    pub book: Book,
    /// What the next key (or, once written, the key in office) must hold here, and what it holds (wei); `None` before
    /// it was read.
    pub need: Option<u128>,
    pub have: Option<u128>,
}

/// Where a seat's key change stands. Closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The last self-audit is not in step with the ledger (an entry written since, or a chain not read): what is owed
    /// on chain is not known yet; a self-audit first.
    Behind,
    /// No change under way, and none may start: this many entries are not on chain yet.
    Owed { n: usize },
    /// No change may be made: the succession book does not read on these chains of the basis (each with why). Those
    /// who hold this identity's grants learn of a change from the book alone.
    Bookless { chains: Vec<(u64, Lack)> },
    /// No change under way; one may start.
    Ready,
    /// A chain of the basis is not read for this change (its book, what the next key needs and holds): nothing is
    /// written until every chain is read.
    Unread { chain: u64 },
    /// The book on this chain is to be told the next key (sent by the key in office).
    Declare { chain: u64 },
    /// The next key holds too little on this chain: what it needs and what it has (wei).
    Fund { chain: u64, need: u128, have: u128 },
    /// Everything is ready: the succession is to be signed.
    Write,
    /// The succession (its id) is written and not yet on every chain of the basis.
    Anchoring { id: String },
    /// The book on this chain is to be told the key now in office took the record up.
    Accede { chain: u64 },
    /// The last change is complete.
    Done,
}

impl Stage {
    /// The machine name, as the door hands it on.
    pub fn as_str(&self) -> &'static str {
        match self {
            Stage::Behind => "behind",
            Stage::Owed { .. } => "owed",
            Stage::Bookless { .. } => "bookless",
            Stage::Unread { .. } => "unread",
            Stage::Ready => "ready",
            Stage::Declare { .. } => "declare",
            Stage::Fund { .. } => "fund",
            Stage::Write => "write",
            Stage::Anchoring { .. } => "anchoring",
            Stage::Accede { .. } => "accede",
            Stage::Done => "done",
        }
    }

    /// The step it is at, 1 to 4 (key made and book told; gas; succession written; succession on chain and taken
    /// up); `None` before a change starts.
    pub fn step(&self) -> Option<usize> {
        match self {
            Stage::Behind | Stage::Owed { .. } | Stage::Bookless { .. } | Stage::Ready => None,
            Stage::Unread { .. } | Stage::Declare { .. } => Some(1),
            Stage::Fund { .. } => Some(2),
            Stage::Write => Some(3),
            Stage::Anchoring { .. } | Stage::Accede { .. } => Some(4),
            Stage::Done => Some(5),
        }
    }
}

/// The last succession of this ledger that moved the seat to `current` from another key, when there is one: the
/// change the seat made last (`None`: the key in office is the root, never moved).
pub fn last_move(items: &[Vec<u8>], current: &str) -> Option<book::Entry> {
    let empty = book::empty_fragment();
    let read = book::read(items, &empty).ok()?;
    read.successions().filter(|e| e.law == book::Law::Two && e.to().is_some_and(|to| to.eq_ignore_ascii_case(current)) && !e.author.eq_ignore_ascii_case(current)).max_by_key(|e| e.seq).cloned()
}

/// The ledger's key in office as its lineage reads it (law §7.3), how many times the seat moved to reach it from its
/// first key, and whether the last move was a change of key (`keyrotation`, the seat's own) rather than a handing on.
/// `None`: no ledger to read.
pub fn office_of(items: &[Vec<u8>]) -> Option<(String, u64, bool)> {
    let empty = book::empty_fragment();
    let read = book::read(items, &empty).ok()?;
    let office = read.office.clone()?;
    let mut at = read.entries.iter().filter(|e| e.seq == 0 && e.kind == book::Kind::Genesis).max_by_key(|e| e.law)?.author.clone();
    let (mut moves, mut rotation) = (0u64, false);
    let mut successions: Vec<&book::Entry> = read.successions().filter(|e| e.law == book::Law::Two).collect();
    successions.sort_by_key(|e| e.seq);
    for e in successions {
        if let Some(to) = e.to().filter(|to| e.author.eq_ignore_ascii_case(&at) && !to.eq_ignore_ascii_case(&at)) {
            at = to.to_string();
            moves += 1;
            rotation = e.body.member("kind").and_then(|v| v.as_str()) == Some(crate::succeedx::KIND_ROTATION);
        }
    }
    Some((office, moves, rotation))
}

/// How many of this ledger's entries the report finds on no chain, or wait in the queue: what must be on chain before
/// the key changes. A record kept on this machine alone (deleted before it was ever published, `local`) is never to be
/// put on chain and is not counted.
pub fn owed(report: Option<&Value>, queued: usize, local: &std::collections::BTreeSet<String>) -> usize {
    let unanchored = report.map(|r| crate::auditx::entry_ids(r, zikaron::v2::tokens::Key::Unanchored).into_iter().filter(|id| !local.contains(id)).count()).unwrap_or(0);
    unanchored.max(queued)
}

/// Where the change stands for a seat whose key in office is `current` (its next key `next`, when one is made), the
/// succession that last moved the seat to `current` (`moved`, its id; [`last_move`]), the last self-audit's `report`
/// when it is in step with the ledger (`Shell::audit_report_in_step`; `None`: what is owed is not known, and before a
/// change is written that is [`Stage::Behind`]), how many entries wait in the queue, the basis's chains, and what the
/// chain says about each (`chains`, read in the background; an empty list before it was read). Before the next key is
/// made, and again before the succession is written, every chain of the basis must be read ([`Stage::Unread`]: a chain
/// whose reading is missing says nothing, never "nothing to do") and its book must read ([`Stage::Bookless`]).
pub fn stage(current: Address, next: Option<Address>, moved: Option<&str>, report: Option<&Value>, queued: usize, local: &std::collections::BTreeSet<String>, basis: &[u64], chains: &[Chain]) -> Stage {
    if next.is_some() {
        if report.is_none() {
            return Stage::Behind;
        }
        let n = owed(report, queued, local);
        if n > 0 {
            return Stage::Owed { n };
        }
        if let Some(c) = basis.iter().find(|c| !chains.iter().any(|x| x.chain == **c && x.need.is_some() && x.have.is_some())) {
            return Stage::Unread { chain: *c };
        }
        if let Some(b) = bookless(basis, chains) {
            return b;
        }
        let next = next.unwrap_or(current);
        for c in chains {
            if let Book::Read { pending, .. } = c.book {
                if pending != next.0 {
                    return Stage::Declare { chain: c.chain };
                }
            }
        }
        for c in chains {
            if let (Some(need), Some(have)) = (c.need, c.have) {
                if have < need {
                    return Stage::Fund { chain: c.chain, need, have };
                }
            }
        }
        return Stage::Write;
    }
    if let Some(moved) = moved {
        let id = moved.to_ascii_lowercase();
        let on_every = report.is_some_and(|r| basis.iter().all(|c| crate::auditx::anchored_on(r, *c).contains(&id)));
        if !on_every {
            return Stage::Anchoring { id: moved.to_string() };
        }
        for c in chains {
            if let Book::Read { pending, current: now } = c.book {
                // The book's `current` is read under this seat's own root: for a key a ledger was handed to, that is
                // the key itself, and only `pending` says the record waits to be taken up.
                if now != current.0 || pending == current.0 {
                    return Stage::Accede { chain: c.chain };
                }
            }
        }
        return Stage::Done;
    }
    if report.is_none() {
        return Stage::Behind;
    }
    match owed(report, queued, local) {
        0 => {}
        n => return Stage::Owed { n },
    }
    if let Some(c) = basis.iter().find(|c| !chains.iter().any(|x| x.chain == **c)) {
        return Stage::Unread { chain: *c };
    }
    bookless(basis, chains).unwrap_or(Stage::Ready)
}

/// Where a change to a given address stands before its succession is written: [`stage`] with that address next, nothing
/// to hold (this machine pays no gas for a key it does not have).
pub fn stage_given(current: Address, to: Address, report: Option<&Value>, queued: usize, local: &std::collections::BTreeSet<String>, basis: &[u64], chains: &[Chain]) -> Stage {
    let read: Vec<Chain> = chains.iter().map(|c| Chain { need: Some(0), have: Some(0), ..*c }).collect();
    stage(current, Some(to), None, report, queued, local, basis, &read)
}

/// Where a ledger handed on stands, the succession (`id`, signed by `by`) written: on chain on every chain of the basis
/// or not. Taking it up in the book is the given key's.
pub fn stage_handed(id: &str, by: &str, report: Option<&Value>, basis: &[u64]) -> Stage {
    if report.is_some_and(|r| basis.iter().all(|c| crate::auditx::held_on(r, *c, id, by))) {
        Stage::Done
    } else {
        Stage::Anchoring { id: id.to_string() }
    }
}

/// The chains of the basis whose book does not read, each with why; `None` when it reads on every one.
fn bookless(basis: &[u64], chains: &[Chain]) -> Option<Stage> {
    let lacking: Vec<(u64, Lack)> = chains
        .iter()
        .filter(|c| basis.contains(&c.chain))
        .filter_map(|c| match c.book {
            Book::Off => Some((c.chain, Lack::NoRow)),
            Book::Wrong => Some((c.chain, Lack::WrongCode)),
            Book::Read { .. } => None,
        })
        .collect();
    (!lacking.is_empty()).then_some(Stage::Bookless { chains: lacking })
}

/// What the next key must hold on a chain: the gas of what it sends there next (the succession's anchor, and the book's
/// `accede` where the book reads), times the fee cap, times [`GAS_MARGIN`].
pub fn need_of(gas: u64, max_fee: u64) -> u128 {
    (gas as u128).saturating_mul(max_fee as u128).saturating_mul(GAS_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The change's steps read off what stands, one form per line: a key made while entries wait off chain stops at
    /// what is owed; the book is told before anything else, on every chain whose book reads; the next key is given gas
    /// where it holds too little; then the succession is written. Guards: everyone who changes a key (law §5.7: every
    /// entry the key in office signed goes on chain before the succession; a new key with nothing cannot anchor it).
    #[test]
    fn each_step_is_read_off_what_stands() {
        let (k0, k1) = (Address([0x11; 20]), Address([0x22; 20]));
        let read = |pending: [u8; 20]| Book::Read { pending, current: k0.0 };
        let chain = |book: Book, need: u128, have: u128| Chain { chain: 7, book, need: Some(need), have: Some(have) };
        let r = zikaron::json::parse(br#"{"unanchored":[]}"#).ok().expect("json");
        let r = Some(&r);
        assert_eq!(stage(k0, Some(k1), None, None, 0, &Default::default(), &[7], &[chain(read(k1.0), 10, 10)]), Stage::Behind, "no report in step: a self-audit first");
        assert_eq!(stage(k0, Some(k1), None, r, 2, &Default::default(), &[7], &[]), Stage::Owed { n: 2 }, "two entries still queued");
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[]), Stage::Unread { chain: 7 }, "the chain not read: nothing written");
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7, 9], &[chain(read(k1.0), 10, 10)]), Stage::Unread { chain: 9 }, "one chain of two read");
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[chain(read([0; 20]), 10, 0)]), Stage::Declare { chain: 7 });
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[chain(read(k1.0), 10, 3)]), Stage::Fund { chain: 7, need: 10, have: 3 });
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[chain(read(k1.0), 10, 10)]), Stage::Write, "exactly enough");
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[chain(Book::Off, 10, 10)]), Stage::Bookless { chains: vec![(7, Lack::NoRow)] }, "no book: nothing written");
        assert_eq!(stage(k0, Some(k1), None, r, 0, &Default::default(), &[7], &[chain(Book::Wrong, 10, 10)]), Stage::Bookless { chains: vec![(7, Lack::WrongCode)] }, "a book of other code: nothing written");
        let looked = |book: Book, c: u64| Chain { chain: c, book, need: None, have: None };
        assert_eq!(stage(k0, None, None, r, 0, &Default::default(), &[7], &[]), Stage::Unread { chain: 7 }, "no change starts before the book is read");
        assert_eq!(stage(k0, None, None, r, 0, &Default::default(), &[7], &[looked(read([0; 20]), 7)]), Stage::Ready);
        assert_eq!(stage(k0, None, None, r, 0, &Default::default(), &[7, 9], &[looked(read([0; 20]), 7), looked(Book::Off, 9)]), Stage::Bookless { chains: vec![(9, Lack::NoRow)] }, "one chain of two with no book row");
        assert_eq!(stage(k0, None, None, r, 0, &Default::default(), &[7, 9], &[looked(Book::Wrong, 7), looked(Book::Off, 9)]), Stage::Bookless { chains: vec![(7, Lack::WrongCode), (9, Lack::NoRow)] }, "each chain named with why");
        assert_eq!(stage(k0, None, None, None, 0, &Default::default(), &[7], &[]), Stage::Behind);
        assert_eq!(stage(k0, None, None, r, 1, &Default::default(), &[7], &[]), Stage::Owed { n: 1 });
        // Written: on chain on every chain of the basis, then the book taken up.
        let id = "0x".to_string() + &"ab".repeat(32);
        assert_eq!(stage(k1, None, Some(&id), None, 0, &Default::default(), &[7], &[]), Stage::Anchoring { id: id.clone() }, "no report: not yet on chain");
        let report = zikaron::json::parse(format!(r#"{{"anchored":[{{"anchors":[{{"chainId":7}}],"entry_id":"{id}"}}]}}"#).as_bytes()).ok().expect("json");
        assert_eq!(stage(k1, None, Some(&id), Some(&report), 0, &Default::default(), &[7, 9], &[]), Stage::Anchoring { id: id.clone() }, "one chain of two");
        let taken = |current: [u8; 20]| Chain { chain: 7, book: Book::Read { pending: [0; 20], current }, need: None, have: None };
        assert_eq!(stage(k1, None, Some(&id), Some(&report), 0, &Default::default(), &[7], &[taken(k0.0)]), Stage::Accede { chain: 7 });
        assert_eq!(stage(k1, None, Some(&id), Some(&report), 0, &Default::default(), &[7], &[taken(k1.0)]), Stage::Done);
        // A key a ledger was handed to: its own root reads as itself in the book, and `pending` alone says it waits.
        let named = Chain { chain: 7, book: Book::Read { pending: k1.0, current: k1.0 }, need: None, have: None };
        assert_eq!(stage(k1, None, Some(&id), Some(&report), 0, &Default::default(), &[7], &[named]), Stage::Accede { chain: 7 });
        // A given address: nothing to hold; the book told, then the succession; written, on chain and done here.
        let given = |pending: [u8; 20]| Chain { chain: 7, book: Book::Read { pending, current: k0.0 }, need: None, have: None };
        assert_eq!(stage_given(k0, k1, None, 0, &Default::default(), &[7], &[given(k1.0)]), Stage::Behind);
        assert_eq!(stage_given(k0, k1, r, 1, &Default::default(), &[7], &[given(k1.0)]), Stage::Owed { n: 1 });
        assert_eq!(stage_given(k0, k1, r, 0, &Default::default(), &[7], &[]), Stage::Unread { chain: 7 });
        assert_eq!(stage_given(k0, k1, r, 0, &Default::default(), &[7], &[Chain { chain: 7, book: Book::Off, need: None, have: None }]), Stage::Bookless { chains: vec![(7, Lack::NoRow)] });
        assert_eq!(stage_given(k0, k1, r, 0, &Default::default(), &[7], &[given([0; 20])]), Stage::Declare { chain: 7 });
        assert_eq!(stage_given(k0, k1, r, 0, &Default::default(), &[7], &[given(k1.0)]), Stage::Write);
        assert_eq!(stage_handed(&id, &k0.hex(), None, &[7]), Stage::Anchoring { id: id.clone() });
        assert_eq!(stage_handed(&id, &k0.hex(), Some(&report), &[7]), Stage::Done);
        // On the next chain the old key sends after its retirement: set aside, and on chain all the same.
        assert_eq!(stage_handed(&id, &k0.hex(), Some(&report), &[7, 9]), Stage::Anchoring { id: id.clone() });
        let both = zikaron::json::parse(format!(r#"{{"anchored":[{{"anchors":[{{"chainId":7}}],"entry_id":"{id}"}}],"discarded":[{{"chainId":9,"hash":"{id}","sender":"{}"}}]}}"#, k0.hex()).as_bytes()).ok().expect("json");
        assert_eq!(stage_handed(&id, &k0.hex(), Some(&both), &[7, 9]), Stage::Done);
        // A record deleted before it was published is kept here alone and owes nothing.
        let unanchored = zikaron::json::parse(br#"{"unanchored":["0x01","0x02"]}"#).ok().expect("json");
        let local: std::collections::BTreeSet<String> = ["0x02".to_string()].into_iter().collect();
        assert_eq!(owed(Some(&unanchored), 0, &local), 1);
        assert_eq!(owed(Some(&unanchored), 0, &Default::default()), 2);
        assert_eq!(need_of(100, 3), 600);
        assert_eq!(need_of(u64::MAX, u64::MAX), u128::MAX, "saturates");
    }
}
