//! The anchor queue's model, one for both ends: its rows and steps, its one way in ([`Queue::push`]) and its ways
//! out, and its bytes (canonical JSON) read and written once ([`Queue::parse`], [`Queue::to_bytes`]). Where the
//! file lives, its seal, the in-process lock and the words a refusal is said in are each end's (the desktop's
//! `queue`; the command line's sealed write, which only pushes).
//!
//! ─── No miscounting ───
//!
//! The risk is an entry sent but not removed, or removed without being sent. There is one way in
//! ([`Queue::push`]) and three ways out, each with its reason: a successful chain receipt goes through
//! [`Queue::anchored_out`] (removed and recorded as anchored; [`Queue::included_out`] also records the block),
//! called by the receipt path and by [`Queue::seen_out`] (an entry a self-audit read on chain while it still
//! waited here, another writer having anchored it); a deleted entry goes through [`Queue::drop_ids`] (removed,
//! nothing recorded). Anything that failed to send stays queued for retry because no other removal path
//! exists.
//!
//! ─── Only the receipt path records "anchored" ───
//!
//! The `anchored` list states a chain fact. If one exit recorded "anchored" for every caller, a retraction
//! would mark an entry that never reached the chain as anchored, and re-queueing it would wrongly answer
//! "already on chain". So only the exit that states a chain fact writes `anchored`, reached from the receipt path
//! and from a self-audit's reading.

use crate::trouble::{Code, Trouble};
use zikaron::json::{self, Value};

/// The queue file's name.
pub const FILE: &str = "queue.json";

/// A queued entry's sending state. Entries included in a block are recorded separately ([`Block`]). The
/// status light, entry card, record card, queue page and watch line all derive from this (the desktop's
/// `ledgerx::Lamp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Queued, not sent.
    Queued,
    /// Broadcast, and the node returned the matching transaction hash: waiting for the receipt. Saved to disk,
    /// so after a restart the same transaction is awaited, never resent. `nonce` is the batch's signed nonce,
    /// always written and required when read; it distinguishes a batch no node holds any more from one whose
    /// nonce another transaction used (the desktop's `action::confirm_batch`).
    Submitted { tx: String, chain: u64, nonce: Option<u64> },
    /// Included, but the receipt status is not 1 (law §9.1: not an anchor). Stays queued and can be
    /// resent.
    Reverted { tx: String, chain: u64 },
    /// Refused before broadcast (insufficient balance, node refusal, unreachable): never sent. Stays queued
    /// and can be resent.
    Refused { said: String },
    /// Broadcast, then resent by the user with higher fees at the same nonce. All the batch's transactions
    /// (oldest first) are awaited, and whichever is included counts (one nonce, so at most one can be). Saved
    /// to disk like `Submitted`: after a restart all are awaited, none resent. `nonce` as in `Submitted`.
    Resent { txs: Vec<String>, chain: u64, nonce: Option<u64> },
}

/// The most times one batch is resent with higher fees (its first transaction and at most this many more).
pub const RESENDS_MAX: usize = 3;

impl Step {
    pub fn as_str(&self) -> &'static str {
        match self {
            Step::Queued => state::QUEUED,
            Step::Submitted { .. } => state::SUBMITTED,
            Step::Reverted { .. } => state::REVERTED,
            Step::Refused { .. } => state::REFUSED,
            Step::Resent { .. } => state::RESENT,
        }
    }

    /// Whether this entry's transaction is out and awaited (submitted or resent): such entries are never picked
    /// for another batch, never counted as sendable, and count as published.
    pub fn in_flight(&self) -> bool {
        matches!(self, Step::Submitted { .. } | Step::Resent { .. })
    }

    /// The transactions awaited for this entry (oldest first) and their chain; `None` when none is out.
    pub fn awaited(&self) -> Option<(Vec<String>, u64)> {
        match self {
            Step::Submitted { tx, chain, .. } => Some((vec![tx.clone()], *chain)),
            Step::Resent { txs, chain, .. } => Some((txs.clone(), *chain)),
            _ => None,
        }
    }

    /// The nonce the awaited transactions were signed with, when recorded.
    pub fn nonce(&self) -> Option<u64> {
        match self {
            Step::Submitted { nonce, .. } | Step::Resent { nonce, .. } => *nonce,
            _ => None,
        }
    }
}

/// Values of the `state` member in the queue file.
pub mod state {
    pub const QUEUED: &str = "queued";
    pub const SUBMITTED: &str = "submitted";
    pub const REVERTED: &str = "reverted";
    pub const REFUSED: &str = "refused";
    pub const RESENT: &str = "resent";
}

/// Member names in the queue file (top level, rows and blocks).
pub mod member {
    pub const QUEUED: &str = "queued";
    pub const ANCHORED: &str = "anchored";
    pub const BLOCKS: &str = "blocks";
    pub const ID: &str = "id";
    pub const AT: &str = "at";
    pub const STATE: &str = "state";
    pub const TX: &str = "tx";
    pub const CHAIN: &str = "chain";
    pub const SAID: &str = "said";
    pub const BLOCK: &str = "block";
    pub const TXS: &str = "txs";
    pub const NONCE: &str = "nonce";
    /// The chain a row is to be anchored on, and the chain of an `anchored` record.
    pub const ON: &str = "on";
}

/// Where a queued entry stands in its ledger, as a batch is taken ([`Queue::take_ids`]): its law (`zikaron/1`
/// before `zikaron/2`), its `seq`, and whether it goes on chain alone (`book::Kind::goes_alone`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub law: zikaron_glue::book::Law,
    pub seq: u64,
    pub alone: bool,
}

impl Place {
    /// An entry's place, read off the entry.
    pub fn of(e: &zikaron_glue::book::Entry) -> Place {
        Place { law: e.law, seq: e.seq, alone: e.kind.goes_alone() }
    }

    /// Every entry of a pile, by id (lowercase hex): what [`Queue::take_ids`] is given by an end that holds the pile.
    pub fn of_pile(items: &[Vec<u8>]) -> std::collections::BTreeMap<String, Place> {
        items.iter().filter_map(|b| zikaron_glue::book::check(b).ok()).map(|e| (e.id_hex().to_ascii_lowercase(), Place::of(&e))).collect()
    }
}

/// Every entry of a pile placed in its ledger, by id ([`Place::of_pile`]).
pub fn places_of(items: &[Vec<u8>]) -> std::collections::BTreeMap<String, Place> {
    Place::of_pile(items)
}

/// Whether a batch stands at a boundary the law orders by block time (law §5.7): it holds an entry that goes alone
/// (a succession or a migration, later than every record before it), or the ledger entry right before its first
/// one goes alone (the genesis after the closing succession, what follows a succession). `places` is every entry
/// of the ledger by id. Such a batch is sent only once the chain's head is later in time than the sender's latest
/// record (the sender's fence); a batch inside a run of ordinary entries is not held for it.
pub fn at_boundary(ids: &[String], places: &std::collections::BTreeMap<String, Place>) -> bool {
    let mine: Vec<Place> = ids.iter().filter_map(|id| places.get(&id.to_ascii_lowercase()).copied()).collect();
    if mine.len() < ids.len() || mine.iter().any(|p| p.alone) {
        return true;
    }
    let Some(first) = mine.iter().min_by_key(|p| (p.law, p.seq)) else { return false };
    places.values().filter(|p| (p.law, p.seq) < (first.law, first.seq)).max_by_key(|p| (p.law, p.seq)).is_some_and(|p| p.alone)
}

/// One queued entry, on one chain: an entry is queued once per chain it is to be anchored on (the home's anchoring
/// chain for every ledger entry; every chain of the basis for a succession or a migration, law §5.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    /// Entry id (hex32, law §2.1).
    pub id: String,
    /// When it was queued (only for ordering and display, never for decisions).
    pub at: u64,
    /// Its state.
    pub step: Step,
    /// The chain it is to be anchored on.
    pub chain: u64,
}

/// An included transaction (receipt status 1): entry, transaction, chain and block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: String,
    pub tx: String,
    pub chain: u64,
    pub block: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    /// The home's anchoring chain, given by the end that reads the file (never written): the chain every ledger entry
    /// is anchored on, and the one a row or record written before rows named their chain is read as (the one chain a
    /// home had then). The methods without a chain of their own work on this chain's rows.
    pub chain: u64,
    pub items: Vec<Queued>,
    /// The entries this file records as anchored.
    ///
    /// Without it, "is it on chain" could only be answered by the queue (useless after removal) and the last
    /// self-audit report (absent after a restart). An already anchored entry could then be queued and anchored
    /// again, costing gas twice. Recording it here survives restarts and home copies.
    pub anchored: Vec<(String, u64)>,
    /// Included transactions with chain and block number, recorded by the receipt path.
    pub blocks: Vec<Block>,
}

/// The result of queueing an entry; the caller reports each form with its own message.
/// What a delete does to the queue ([`Queue::retracting`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Retracting {
    /// The record was published: its delete entry goes on chain too.
    pub publish: bool,
    /// The record leaves the queue.
    pub drop: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pushed {
    /// Queued.
    Queued,
    /// Already queued (each entry is queued once).
    InQueue,
    /// Already recorded as anchored in this file (this survives restarts).
    Anchored,
}

impl Pushed {
    pub fn as_str(self) -> &'static str {
        match self {
            Pushed::Queued => "queued",
            Pushed::InQueue => "in-queue",
            Pushed::Anchored => "anchored",
        }
    }

    /// Whether it was actually queued by this call.
    pub fn landed(self) -> bool {
        matches!(self, Pushed::Queued)
    }
}

fn member<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Obj(m) => m.iter().find(|(n, _)| n == k).map(|(_, x)| x),
        _ => None,
    }
}

/// Why queue bytes are not this version's queue. Each end says it with the file's place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shape {
    /// Not canonical JSON (the core's trouble).
    Json(String),
    /// No `queued` table.
    NoQueued,
    /// A row, an anchored id or a block not in its shape.
    BadRow,
    /// A required top-level member missing (its name).
    Missing(&'static str),
}

/// Whether a row or record on `row` stands for chain `c`: chain 0 is a row queued (or a record kept) while the home named
/// no chain yet, which stands for whichever chain it anchors on; asked about chain 0 (the anchoring chain not known
/// here), every chain answers.
fn on(row: u64, c: u64) -> bool {
    row == c || row == 0 || c == 0
}

impl Queue {
    /// Read queue bytes. Every member this version writes is required: bytes missing one (an earlier version's,
    /// or altered) are refused ([`Shape`]), never read with a member guessed.
    pub fn parse(bytes: &[u8], home: u64) -> Result<Queue, Shape> {
        let v = json::parse(bytes).map_err(|t| Shape::Json(format!("{t:?}")))?;
        let Some(Value::Arr(rows)) = member(&v, member::QUEUED) else {
            return Err(Shape::NoQueued);
        };
        let mut items = Vec::new();
        for r in rows {
            let id = match member(r, member::ID) {
                Some(Value::Str(s)) if zikaron::hexfmt::is_hex32(s) => s.clone(),
                _ => {
                    return Err(Shape::BadRow)
                }
            };
            let bad = || Shape::BadRow;
            let at = match member(r, member::AT) {
                Some(Value::Int(n)) => *n,
                _ => return Err(bad()),
            };
            let text = |k: &str| match member(r, k) {
                Some(Value::Str(s)) => Some(s.clone()),
                _ => None,
            };
            let chain = match member(r, member::CHAIN) {
                Some(Value::Int(n)) => Some(*n),
                _ => None,
            };
            // The batch's nonce, required where a batch was signed (submitted, resent).
            let nonce = match member(r, member::NONCE) {
                Some(Value::Int(n)) => Ok(Some(*n)),
                _ => Err(()),
            };
            // `state`: required; unknown or incomplete is a shape error, never guessed.
            let step = match text(member::STATE).as_deref() {
                Some(state::QUEUED) => Step::Queued,
                Some(state::SUBMITTED) => match (text(member::TX), chain, nonce) {
                    (Some(tx), Some(chain), Ok(nonce)) if zikaron::hexfmt::is_hex32(&tx) => Step::Submitted { tx, chain, nonce },
                    _ => return Err(bad()),
                },
                Some(state::REVERTED) => match (text(member::TX), chain) {
                    (Some(tx), Some(chain)) if zikaron::hexfmt::is_hex32(&tx) => Step::Reverted { tx, chain },
                    _ => return Err(bad()),
                },
                Some(state::REFUSED) => Step::Refused { said: text(member::SAID).ok_or_else(bad)? },
                // Resent: 2 to `1 + RESENDS_MAX` transaction hashes; anything else is a shape error.
                Some(state::RESENT) => {
                    let txs: Option<Vec<String>> = match member(r, member::TXS) {
                        Some(Value::Arr(xs)) => xs.iter().map(|x| match x {
                            Value::Str(t) if zikaron::hexfmt::is_hex32(t) => Some(t.clone()),
                            _ => None,
                        }).collect(),
                        _ => None,
                    };
                    match (txs, chain, nonce) {
                        (Some(txs), Some(chain), Ok(nonce)) if (2..=1 + RESENDS_MAX).contains(&txs.len()) => Step::Resent { txs, chain, nonce },
                        _ => return Err(bad()),
                    }
                }
                _ => return Err(bad()),
            };
            // The chain it is to go on; a row written before rows named it is on the home's one chain.
            let on = match member(r, member::ON) {
                None => home,
                // Queued while the home named no chain: the chain it anchors on now.
                Some(Value::Int(0)) => home,
                Some(Value::Int(n)) => *n,
                Some(_) => return Err(bad()),
            };
            items.push(Queued { id, at, step, chain: on });
        }
        // `anchored` and `blocks`: required (empty lists when there are none).
        let missing = Shape::Missing;
        let mut anchored: Vec<(String, u64)> = Vec::new();
        let Some(Value::Arr(rows)) = member(&v, member::ANCHORED) else { return Err(missing(member::ANCHORED)) };
        {
            for r in rows {
                match r {
                    // Written before records named their chain: on the home's one chain.
                    Value::Str(x) if zikaron::hexfmt::is_hex32(x) => anchored.push((x.clone(), home)),
                    Value::Obj(_) => match (member(r, member::ID), member(r, member::ON)) {
                        (Some(Value::Str(x)), Some(Value::Int(c))) if zikaron::hexfmt::is_hex32(x) => anchored.push((x.clone(), if *c == 0 { home } else { *c })),
                        _ => return Err(Shape::BadRow),
                    },
                    _ => {
                        return Err(Shape::BadRow)
                    }
                }
            }
        }
        let mut blocks: Vec<Block> = Vec::new();
        let Some(Value::Arr(rows)) = member(&v, member::BLOCKS) else { return Err(missing(member::BLOCKS)) };
        {
            for r in rows {
                let (Some(Value::Str(id)), Some(Value::Str(tx)), Some(Value::Int(chain)), Some(Value::Int(block))) =
                    (member(r, member::ID), member(r, member::TX), member(r, member::CHAIN), member(r, member::BLOCK))
                else {
                    return Err(Shape::BadRow);
                };
                blocks.push(Block { id: id.clone(), tx: tx.clone(), chain: *chain, block: *block });
            }
        }
        Ok(Queue { chain: home, items, anchored, blocks })
    }

    /// The queue's bytes: canonical JSON, members in order.
    pub fn to_bytes(&self) -> Vec<u8> {
        let rows: Vec<Value> = self
            .items
            .iter()
            .map(|q| {
                let mut m = vec![
                    (member::AT.to_string(), Value::Int(q.at)),
                    (member::ID.to_string(), Value::Str(q.id.clone())),
                    (member::ON.to_string(), Value::Int(q.chain)),
                    (member::STATE.to_string(), Value::Str(q.step.as_str().to_string())),
                ];
                match &q.step {
                    Step::Queued => {}
                    Step::Submitted { tx, chain, .. } | Step::Reverted { tx, chain } => {
                        m.push((member::CHAIN.to_string(), Value::Int(*chain)));
                        m.push((member::TX.to_string(), Value::Str(tx.clone())));
                    }
                    Step::Refused { said } => m.push((member::SAID.to_string(), Value::Str(said.clone()))),
                    Step::Resent { txs, chain, .. } => {
                        m.push((member::CHAIN.to_string(), Value::Int(*chain)));
                        m.push((member::TXS.to_string(), Value::Arr(txs.iter().map(|t| Value::Str(t.clone())).collect())));
                    }
                }
                if let Some(n) = q.step.nonce() {
                    m.push((member::NONCE.to_string(), Value::Int(n)));
                }
                m.sort_by(|a, b| a.0.cmp(&b.0));
                Value::Obj(m)
            })
            .collect();
        let anchored: Vec<Value> =
            self.anchored.iter().map(|(x, c)| Value::Obj(vec![(member::ID.to_string(), Value::Str(x.clone())), (member::ON.to_string(), Value::Int(*c))])).collect();
        let blocks: Vec<Value> = self
            .blocks
            .iter()
            .map(|b| {
                Value::Obj(vec![
                    (member::BLOCK.to_string(), Value::Int(b.block)),
                    (member::CHAIN.to_string(), Value::Int(b.chain)),
                    (member::ID.to_string(), Value::Str(b.id.clone())),
                    (member::TX.to_string(), Value::Str(b.tx.clone())),
                ])
            })
            .collect();
        json::canon_bytes(&Value::Obj(vec![
            (member::ANCHORED.to_string(), Value::Arr(anchored)),
            (member::BLOCKS.to_string(), Value::Arr(blocks)),
            (member::QUEUED.to_string(), Value::Arr(rows)),
        ]))
    }

    /// Queue an entry on the anchoring chain. Each entry is queued once per chain, and an entry recorded as anchored
    /// on a chain can never be queued on it again.
    ///
    /// Every queueing path (automatic after recording, manual from the page) goes through here, so they all
    /// share one record of what is on chain.
    pub fn push(&mut self, id: &str, at: u64) -> Pushed {
        self.push_on(id, self.chain, at)
    }

    /// Queue an entry on `chain` (a succession or a migration goes on every chain of the basis, law §5.7; a chain
    /// newly added to the basis takes the ledger again).
    pub fn push_on(&mut self, id: &str, chain: u64, at: u64) -> Pushed {
        if self.anchored_on(id, chain) {
            return Pushed::Anchored;
        }
        if self.items.iter().any(|q| q.id == id && on(q.chain, chain)) {
            return Pushed::InQueue;
        }
        self.items.push(Queued { id: id.to_string(), at, step: Step::Queued, chain });
        Pushed::Queued
    }

    /// Queue a ledger entry as the law places it (law §5.7): on the anchoring chain, and, for one that goes alone (a
    /// succession or a migration), on every other chain of the basis (`others`) as well. Answers the anchoring chain's
    /// outcome, or `Queued` when only another chain took it.
    pub fn push_entry(&mut self, id: &str, alone: bool, others: &[u64], at: u64) -> Pushed {
        let here = self.push(id, at);
        if !alone {
            return here;
        }
        let mut took = false;
        let here_chain = self.chain;
        for c in others.iter().filter(|c| **c != here_chain) {
            took |= self.push_on(id, *c, at).landed();
        }
        if took && !here.landed() {
            Pushed::Queued
        } else {
            here
        }
    }

    /// What deleting a record (`zikaron_glue::retraction`) does to this queue: the one rule every road that writes a
    /// delete follows. `last` is the ids of the last self-audit's anchored set as the home keeps it on disk
    /// (`crate::lastaudit`; `None` when the home has none), `can_anchor` whether the home anchors at all (a chain and a
    /// node set, [`crate::ground::Ground::can_anchor`]).
    ///
    /// Published (in flight, included, recorded anchored here, or anchored in that set, [`Queue::published`]): the
    /// delete entry is queued so chain readers learn the record no longer counts. Unpublished: the record and its
    /// delete stay on this machine, and a later anchored entry bounds both through `prev`. Whether it was published
    /// cannot be told when the home anchors, has no anchored set and this queue does not know the record (another
    /// machine, a restored backup, a fresh queue): refused (`None`), never guessed unpublished, since a delete kept
    /// local over a record on chain would never reach its readers. The record leaves the queue unless a transaction of
    /// it is in flight (that one is left to finish).
    pub fn retracting(&self, target: &str, last: Option<&[String]>, can_anchor: bool) -> Option<Retracting> {
        let publish = self.published(target, last.unwrap_or_default());
        if can_anchor && !publish && last.is_none() && !self.has(target) {
            return None;
        }
        Some(Retracting { publish, drop: !self.step_of(target).is_some_and(Step::in_flight) })
    }

    /// [`Queue::retracting`] carried out once the delete entry `delete` is written: the record dropped when it is to
    /// be, and the delete taken out again when unpublished, if the road queued it as it queues every entry. Returns
    /// how many of the record's rows were dropped.
    pub fn retracted(&mut self, target: &str, delete: &str, r: Retracting) -> usize {
        let dropped = if r.drop { self.drop_ids(&[target.to_string()]) } else { 0 };
        if !r.publish {
            self.drop_ids(&[delete.to_string()]);
        }
        dropped
    }

    /// Remove entries without recording anything, on every chain. Used when an entry will no longer be anchored for a
    /// reason other than being anchored (currently only deletion), so `anchored` is not touched.
    pub fn drop_ids(&mut self, ids: &[String]) -> usize {
        let before = self.items.len();
        self.items.retain(|q| !ids.iter().any(|x| x == &q.id));
        before - self.items.len()
    }

    /// A chain fact on the anchoring chain: remove and record as anchored ([`Queue::anchored_out_on`]).
    pub fn anchored_out(&mut self, ids: &[String]) -> usize {
        self.anchored_out_on(ids, self.chain)
    }

    /// A chain fact: remove these entries' rows on `chain` and record them anchored there. Reached from the receipt
    /// path (the desktop's `queue::settle`) and from a self-audit's reading ([`Queue::seen_out_on`]).
    ///
    /// Removal and recording happen together; split apart, there would be a moment where the entry was removed
    /// but not recorded and could be queued again. `anchored` is written only here.
    pub fn anchored_out_on(&mut self, ids: &[String], chain: u64) -> usize {
        let before = self.items.len();
        self.items.retain(|q| !(on(q.chain, chain) && ids.iter().any(|x| x == &q.id)));
        for id in ids {
            if !self.anchored_on(id, chain) {
                self.anchored.push((id.clone(), chain));
            }
        }
        before - self.items.len()
    }

    /// Entries a self-audit read on the anchoring chain ([`Queue::seen_out_on`]).
    pub fn seen_out(&mut self, ids: &[String]) -> usize {
        self.seen_out_on(ids, self.chain)
    }

    /// Entries a self-audit read on `chain` (the registry's logs carry them there): those with no transaction of theirs
    /// out on that chain leave through [`Queue::anchored_out_on`], removed and recorded as anchored there (another
    /// writer, the command line, put them on chain); one whose transaction is out is left to its receipt.
    pub fn seen_out_on(&mut self, ids: &[String], chain: u64) -> usize {
        let not_out: Vec<String> = ids.iter().filter(|id| !self.step_on(id, chain).is_some_and(Step::in_flight)).cloned().collect();
        self.anchored_out_on(&not_out, chain)
    }

    /// Set the state of these entries on the anchoring chain ([`Queue::mark_on`]).
    pub fn mark(&mut self, ids: &[String], step: Step) -> usize {
        self.mark_on(ids, self.chain, step)
    }

    /// Set the state of these entries' rows on `chain`, only where no transaction of theirs is out: an entry submitted
    /// or resent (in flight, [`Step::in_flight`]) keeps its step, so no writer overwrites a batch another has out.
    /// Returns how many changed. An entry's in-flight step changes only by [`Queue::moved_by`].
    pub fn mark_on(&mut self, ids: &[String], chain: u64, step: Step) -> usize {
        let mut n = 0;
        for q in self.items.iter_mut() {
            if on(q.chain, chain) && ids.iter().any(|x| x == &q.id) && !q.step.in_flight() {
                q.step = step.clone();
                n += 1;
            }
        }
        n
    }

    /// Move a batch out in flight on to its next step: only these entries whose step awaits exactly `txs` on
    /// `chain` (the batch's own transactions, held by whoever sent them) change; an entry waiting on other
    /// transactions, or none, is left as it is. Returns how many changed. The receipt wait (included with another
    /// status, voided), a resend (its new transaction joining) and a broadcast refused outright come here.
    pub fn moved_by(&mut self, ids: &[String], txs: &[String], chain: u64, step: Step) -> usize {
        let mut n = 0;
        for q in self.items.iter_mut() {
            if on(q.chain, chain) && ids.iter().any(|x| x == &q.id) && q.step.awaited().is_some_and(|(t, c)| t == txs && c == chain) {
                q.step = step.clone();
                n += 1;
            }
        }
        n
    }

    /// Included with receipt status 1 on `chain`: remove, record as anchored there, and record the block. Only the
    /// receipt path (the desktop's `queue::settle`) calls this.
    pub fn included_out(&mut self, ids: &[String], tx: &str, chain: u64, block: u64) -> usize {
        let n = self.anchored_out_on(ids, chain);
        for id in ids {
            self.blocks.retain(|b| !(&b.id == id && b.chain == chain));
            self.blocks.push(Block { id: id.clone(), tx: tx.to_string(), chain, block });
        }
        n
    }

    /// This entry's state on the anchoring chain (`None` when not queued there).
    pub fn step_of(&self, id: &str) -> Option<&Step> {
        self.step_on(id, self.chain)
    }

    /// This entry's state on `chain` (`None` when not queued there).
    pub fn step_on(&self, id: &str, chain: u64) -> Option<&Step> {
        self.items.iter().find(|q| q.id == id && on(q.chain, chain)).map(|q| &q.step)
    }

    /// The block this entry's transaction was included in on the anchoring chain, else on any chain (`None` when not
    /// recorded).
    pub fn block_of(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id && b.chain == self.chain).or_else(|| self.blocks.iter().find(|b| b.id == id))
    }

    /// Batches still waiting for a receipt, used at startup to resume waiting: each batch's transactions (oldest
    /// first), chain and entry ids.
    pub fn submitted(&self) -> Vec<(Vec<String>, u64, Vec<String>)> {
        let mut out: Vec<(Vec<String>, u64, Vec<String>)> = Vec::new();
        for q in &self.items {
            if let Some((txs, chain)) = q.step.awaited() {
                match out.iter_mut().find(|(t, c, _)| *t == txs && *c == chain) {
                    Some((_, _, ids)) => ids.push(q.id.clone()),
                    None => out.push((txs, chain, vec![q.id.clone()])),
                }
            }
        }
        out
    }

    /// Whether this entry was published: in flight, included, recorded as anchored here, or anchored per the
    /// last report, on any chain. Queued, reverted, refused, or out of the queue with neither source saying anchored
    /// count as unpublished. Used by the delete path.
    pub fn published(&self, id: &str, report_anchored: &[String]) -> bool {
        self.items.iter().any(|q| q.id == id && q.step.in_flight())
            || self.blocks.iter().any(|b| b.id == id)
            || self.anchored.iter().any(|(x, _)| x == id)
            || report_anchored.iter().any(|x| x == id)
    }

    /// Whether this file records it as anchored on the anchoring chain.
    pub fn anchored_here(&self, id: &str) -> bool {
        self.anchored_on(id, self.chain)
    }

    /// Whether this file records it as anchored on `chain`.
    pub fn anchored_on(&self, id: &str, chain: u64) -> bool {
        self.anchored.iter().any(|(x, c)| x == id && on(*c, chain))
    }

    /// The ids recorded as anchored on the anchoring chain.
    pub fn anchored_ids(&self) -> Vec<String> {
        self.anchored.iter().filter(|(_, c)| on(*c, self.chain)).map(|(x, _)| x.clone()).collect()
    }

    /// Whether this entry waits here on any chain.
    pub fn has(&self, id: &str) -> bool {
        self.items.iter().any(|q| q.id == id)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The next batch on the anchoring chain ([`Queue::next_batch`] when it falls there; empty otherwise).
    pub fn take_ids(&self, n: usize, place: impl Fn(&str) -> Option<Place>) -> Vec<String> {
        match self.next_batch(n, place) {
            Some((chain, ids)) if chain == self.chain => ids,
            _ => Vec::new(),
        }
    }

    /// The chain and ids of at most `n` sendable entries of the next batch (law §5.7). The queue is taken in ledger
    /// order (`place`: each entry's law, `seq` and whether it goes alone; an entry the ledger does not place comes
    /// last, in queueing order, and goes alone), over every chain: the next batch is the first run still in the queue,
    /// cut before every entry that goes alone and after it, so no batch crosses a succession or a migration, on one
    /// chain. A succession or migration queued on several chains goes on each, one chain at a time, before anything
    /// after it in ledger order goes anywhere: a batch waits until every row of every earlier entry, on every chain,
    /// has left the queue (anchored), and then for its block time (the sender's fence). While any of a batch is in
    /// flight the rest of it may go, and nothing after it. In-flight entries are never taken: sending them again would
    /// anchor the same batch twice. `None`: nothing to send now.
    pub fn next_batch(&self, n: usize, place: impl Fn(&str) -> Option<Place>) -> Option<(u64, Vec<String>)> {
        let key = |q: &Queued, p: &Option<Place>| match p {
            Some(x) => (0u8, x.law, x.seq, 0u64, q.id.clone()),
            None => (1u8, zikaron_glue::book::Law::Two, 0, q.at, q.id.clone()),
        };
        let mut order: Vec<(&Queued, Option<Place>)> = self.items.iter().map(|q| (q, place(&q.id))).collect();
        order.sort_by(|(a, pa), (b, pb)| key(a, pa).cmp(&key(b, pb)).then(((a.chain != self.chain), a.chain).cmp(&((b.chain != self.chain), b.chain))));
        // The first entry still queued anywhere; its rows' chains are where the next batch may go (the anchoring chain
        // first, then the others by id).
        let (first, _) = order.first()?;
        let first_key = key(first, &place(&first.id));
        let lane_of = |q: &Queued| if q.chain == 0 { self.chain } else { q.chain };
        let mut lanes: Vec<u64> = order.iter().filter(|(q, p)| key(q, p) == first_key).map(|(q, _)| lane_of(q)).collect();
        lanes.dedup();
        for lane in lanes {
            let mut run: Vec<&Queued> = Vec::new();
            for (q, p) in order.iter() {
                let alone = p.is_none_or(|p| p.alone);
                if lane_of(q) != lane {
                    // Another chain's row of a later entry: nothing after it goes before it has.
                    if key(q, p) != first_key {
                        break;
                    }
                    continue;
                }
                if alone && !run.is_empty() {
                    break;
                }
                run.push(q);
                if alone {
                    break;
                }
            }
            let ids: Vec<String> = run.into_iter().filter(|q| !q.step.in_flight()).take(n).map(|q| q.id.clone()).collect();
            if !ids.is_empty() {
                return Some((lane, ids));
            }
        }
        None
    }

    /// How many can be sent (in-flight entries do not count).
    pub fn sendable(&self) -> usize {
        self.items.iter().filter(|q| !q.step.in_flight()).count()
    }

    /// Convert a batch of ids into 32-byte hashes for anchoring. Any invalid id fails the whole batch, so a
    /// partial batch is never sent.
    pub fn hashes(ids: &[String]) -> Result<Vec<[u8; 32]>, Trouble> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let b = zikaron::hexfmt::decode(id)
                .ok_or_else(|| Trouble::new(Code::ContentShape, id.clone()))?;
            if b.len() != 32 {
                return Err(Trouble::new(Code::ContentShape, id.clone()));
            }
            let mut h = [0u8; 32];
            h.copy_from_slice(&b);
            out.push(h);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod seen_tests {
    use super::*;

    /// A batch never crosses a succession or a migration (law §5.7): the queue is taken in ledger order whatever
    /// the order it was queued in; the old entries go first, the closing succession alone once they have left the
    /// queue (nothing while they are out), then the genesis and what follows it; an entry the ledger does not place
    /// goes alone, last. Guards: every upgrading user, whose genesis anchored with or before the closing succession
    /// lands in the old segment for good.
    #[test]
    fn a_batch_never_crosses_a_succession() {
        use zikaron_glue::book::Law;
        let ids = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let place = |id: &str| match id {
            "old1" => Some(Place { law: Law::One, seq: 1, alone: false }),
            "old2" => Some(Place { law: Law::One, seq: 2, alone: false }),
            "close" => Some(Place { law: Law::One, seq: 3, alone: true }),
            "gen" => Some(Place { law: Law::Two, seq: 0, alone: false }),
            "note" => Some(Place { law: Law::Two, seq: 1, alone: false }),
            _ => None,
        };
        let mut q = Queue::default();
        for (i, id) in ["gen", "stray", "close", "old2", "note", "old1"].iter().enumerate() {
            let _ = q.push(id, i as u64);
        }
        assert_eq!(q.take_ids(10, place), ids(&["old1", "old2"]));
        assert_eq!(q.take_ids(1, place), ids(&["old1"]));
        q.mark(&ids(&["old1"]), Step::Submitted { tx: "0x01".into(), chain: 1, nonce: Some(0) });
        assert_eq!(q.take_ids(10, place), ids(&["old2"]), "the rest of the batch out may go");
        q.mark(&ids(&["old2"]), Step::Submitted { tx: "0x02".into(), chain: 1, nonce: Some(1) });
        assert!(q.take_ids(10, place).is_empty(), "nothing after a batch still out");
        q.anchored_out(&ids(&["old1", "old2"]));
        assert_eq!(q.take_ids(10, place), ids(&["close"]), "the succession alone");
        q.anchored_out(&ids(&["close"]));
        assert_eq!(q.take_ids(10, place), ids(&["gen", "note"]));
        q.anchored_out(&ids(&["gen", "note"]));
        assert_eq!(q.take_ids(10, place), ids(&["stray"]), "unplaced: alone, last");
        // The boundaries the law orders by block time: the succession's batch and the one right after it; the old
        // entries' batch, and one inside the new segment, are not held.
        let all: std::collections::BTreeMap<String, Place> = ["old1", "old2", "close", "gen", "note"].iter().filter_map(|x| place(x).map(|p| (x.to_string(), p))).collect();
        assert!(!at_boundary(&ids(&["old1", "old2"]), &all));
        assert!(at_boundary(&ids(&["close"]), &all));
        assert!(at_boundary(&ids(&["gen"]), &all));
        assert!(!at_boundary(&ids(&["note"]), &all));
        assert!(at_boundary(&ids(&["stray"]), &all), "not placed: held");
    }

    /// A succession queued on every chain of the basis goes on each chain, one at a time, and nothing after it in
    /// ledger order goes anywhere until every chain has it; entries before it go first on the anchoring chain. A row
    /// anchored on one chain is no record on another: the same entry may still be queued there. The file names each
    /// row's chain and each record's; a file written before it did reads them on the home's one chain. Guards: everyone
    /// whose basis holds two chains (law §5.7: a succession on every chain, later in block time than every record before
    /// it; whoever reads one chain alone reads the seat's retirement there).
    #[test]
    fn a_succession_goes_on_every_chain_before_anything_after_it() {
        use zikaron_glue::book::Law;
        // Entry ids as the file spells them: `e1`, `s` (the succession), `e3`.
        let hex = |x: &str| match x {
            "e1" => format!("0x{}", "e1".repeat(32)),
            "s" => format!("0x{}", "5a".repeat(32)),
            _ => format!("0x{}", "e3".repeat(32)),
        };
        let ids = |xs: &[&str]| xs.iter().map(|x| hex(x)).collect::<Vec<_>>();
        let place = |id: &str| match id {
            x if x == hex("e1") => Some(Place { law: Law::Two, seq: 1, alone: false }),
            x if x == hex("s") => Some(Place { law: Law::Two, seq: 2, alone: true }),
            x if x == hex("e3") => Some(Place { law: Law::Two, seq: 3, alone: false }),
            _ => None,
        };
        let (a, b) = (11u64, 22u64);
        let mut q = Queue { chain: b, ..Queue::default() };
        let _ = q.push(&hex("e3"), 3);
        let _ = q.push(&hex("s"), 2);
        let _ = q.push_on(&hex("s"), a, 2);
        let _ = q.push(&hex("e1"), 1);
        assert_eq!(q.next_batch(10, place), Some((b, ids(&["e1"]))));
        q.included_out(&ids(&["e1"]), "0x01", b, 5);
        assert_eq!(q.next_batch(10, place), Some((b, ids(&["s"]))), "the anchoring chain first");
        q.mark_on(&ids(&["s"]), b, Step::Submitted { tx: "0x02".into(), chain: b, nonce: Some(1) });
        assert_eq!(q.next_batch(10, place), Some((a, ids(&["s"]))), "the other chain's row of the same entry");
        q.included_out(&ids(&["s"]), "0x02", b, 6);
        assert_eq!(q.next_batch(10, place), Some((a, ids(&["s"]))), "e3 waits for every chain");
        q.included_out(&ids(&["s"]), "0x03", a, 9);
        assert_eq!(q.next_batch(10, place), Some((b, ids(&["e3"]))));
        assert!(q.anchored_on(&hex("s"), a) && q.anchored_on(&hex("s"), b) && !q.anchored_on(&hex("e1"), a));
        assert_eq!(q.push_on(&hex("e1"), a, 7), Pushed::Queued, "anchored on one chain is no record on another");
        // Written and read back: every row and record names its chain; an earlier file's read on the home's chain.
        let back = Queue::parse(&q.to_bytes(), b).expect("reads");
        assert_eq!(back.items, q.items);
        assert_eq!(back.anchored, q.anchored);
        let old = br#"{"anchored":["0x1111111111111111111111111111111111111111111111111111111111111111"],"blocks":[],"queued":[{"at":1,"id":"0x2222222222222222222222222222222222222222222222222222222222222222","state":"queued"}]}"#;
        let old = Queue::parse(old, a).expect("an earlier file reads");
        assert_eq!(old.items[0].chain, a);
        assert_eq!(old.anchored[0].1, a);
    }

    /// An entry a self-audit read on chain leaves the queue recorded as anchored, unless its transaction is out
    /// (left to its receipt, recorded then); one not queued is recorded too, so it can never be queued again.
    #[test]
    fn an_entry_seen_on_chain_leaves_unless_its_transaction_is_out() {
        let mut q = Queue::default();
        let _ = q.push("aa", 1);
        let _ = q.push("bb", 2);
        q.mark(&["bb".to_string()], Step::Submitted { tx: "0x01".into(), chain: 1, nonce: Some(0) });
        let gone = q.seen_out(&["aa".to_string(), "bb".to_string(), "cc".to_string()]);
        assert_eq!(gone, 1);
        assert!(!q.has("aa") && q.has("bb"), "{q:?}");
        assert_eq!(q.anchored, vec![("aa".to_string(), 0), ("cc".to_string(), 0)]);
        assert_eq!(q.push("cc", 3), Pushed::Anchored);
    }

    /// `mark` changes only entries with no transaction out; a batch in flight moves only by the transactions it
    /// awaits (`moved_by`). One line per form: queued, refused and reverted are marked; submitted and resent are
    /// not; `moved_by` with the batch's own transactions moves it, with other transactions, another chain or a
    /// queued entry moves nothing.
    #[test]
    fn mark_leaves_a_batch_in_flight_to_the_one_who_sent_it() {
        let ids = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let sub = Step::Submitted { tx: "0x01".into(), chain: 1, nonce: Some(4) };
        let resent = Step::Resent { txs: vec!["0x02".into(), "0x03".into()], chain: 1, nonce: Some(5) };
        let mut q = Queue::default();
        for (i, id) in ["q", "f", "r", "s", "t"].iter().enumerate() {
            let _ = q.push(id, i as u64);
        }
        assert_eq!(q.mark(&ids(&["f"]), Step::Refused { said: "X".into() }), 1);
        assert_eq!(q.mark(&ids(&["r"]), Step::Reverted { tx: "0x09".into(), chain: 1 }), 1);
        assert_eq!(q.mark(&ids(&["s"]), sub.clone()), 1);
        assert_eq!(q.mark(&ids(&["t"]), resent.clone()), 1);
        let refused = Step::Refused { said: "Y".into() };
        assert_eq!(q.mark(&ids(&["q", "f", "r", "s", "t"]), refused.clone()), 3, "queued, refused and reverted change");
        assert_eq!(q.step_of("s"), Some(&sub), "a submitted batch is not overwritten");
        assert_eq!(q.step_of("t"), Some(&resent), "a resent batch is not overwritten");
        assert_eq!(q.moved_by(&ids(&["s"]), &ids(&["0x09"]), 1, Step::Queued), 0, "other transactions move nothing");
        assert_eq!(q.moved_by(&ids(&["s"]), &ids(&["0x01"]), 2, Step::Queued), 0, "another chain moves nothing");
        assert_eq!(q.moved_by(&ids(&["q"]), &ids(&["0x01"]), 1, Step::Queued), 0, "an entry with nothing out is not moved");
        assert_eq!(q.moved_by(&ids(&["s", "t"]), &ids(&["0x01"]), 1, Step::Queued), 1, "its own transactions move it");
        assert_eq!(q.step_of("s"), Some(&Step::Queued));
        assert_eq!(q.moved_by(&ids(&["t"]), &ids(&["0x02", "0x03"]), 1, sub.clone()), 1);
        assert_eq!(q.step_of("t"), Some(&sub));
    }
}

