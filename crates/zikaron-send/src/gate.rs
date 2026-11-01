//! The exit gate: nothing a ledger holds leaves the machine until the chain has been read, now.
//!
//! Writing stays offline: entries are written without asking the chain. Forks are kept off the chain by
//! guarding the ways facts leave the machine, not the ways a key arrives (those stay open: words on a new
//! machine, an old backup restored, a lost mark). The exits form a closed set ([`Exit`]); each one calls
//! [`pass`] as its last step before the effect. [`pass`] reads the anchors of this ledger's lineage from the
//! chain: the set of anchors is fetched afresh every time, while facts about an anchor that several nodes already
//! confirmed alike come from the end's checked-facts record ([`Facts`]); anchors not in it are asked about in
//! full. This home's ledger is checked entry by entry, and every anchor must have an entry here that passes. An
//! anchor without one is refused, and the home gets the end's read-only mark that leads to fetching
//! ([`End::behind`]); a chain that cannot be read is refused with a network code (`NoEndpoint` or `Disagree`).

use crate::node::Endpoint;
use crate::{Code, End, Facts, Trouble, Why};
use std::path::PathBuf;

/// The ways facts of a ledger leave the machine. Closed: every action that lets facts out is classified as one,
/// so a new one is named here before it can pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    /// A batch of anchors sent on chain.
    Send,
    /// A record bundle exported.
    Kit,
    /// A grant file exported.
    GrantFile,
    /// A ledger mirror exported.
    Mirror,
    /// A badge exported.
    Badge,
}

impl Exit {
    pub const ALL: [Exit; 5] = [Exit::Send, Exit::Kit, Exit::GrantFile, Exit::Mirror, Exit::Badge];
}

/// What the gate needs from the home it reads: its ledger, how its end words the gate's two refusals, and its record
/// of checked chain facts. Every end that sends has it ([`End`]); an end that only exports, reading the home without
/// its writer lock, gives these alone.
pub trait Held: Facts {
    type Fail: From<Trouble>;
    /// The home's ledger entries, as stored.
    fn pile(&self) -> Result<Vec<Vec<u8>>, Self::Fail>;
    /// Anchors missing here: place the home's read-only mark and say the refusal ([`End::behind`]).
    fn behind(&self, missing: usize) -> Self::Fail;
    /// The chain not read: the refusal as the end words it ([`End::unread`]).
    fn unread(&self, f: Self::Fail) -> Self::Fail;
}

impl<E: End + Facts> Held for E {
    type Fail = E::Fail;
    fn pile(&self) -> Result<Vec<Vec<u8>>, E::Fail> {
        End::pile(self)
    }
    fn behind(&self, missing: usize) -> E::Fail {
        End::behind(self, missing)
    }
    fn unread(&self, f: E::Fail) -> E::Fail {
        End::unread(self, f)
    }
}

/// What the gate needs, taken where the action starts: the chains of the home's basis with their nodes, the home,
/// and the identity's own address (a ledger with no entries yet still has a key whose anchors count).
#[derive(Clone, Debug)]
pub struct Ask {
    pub root: PathBuf,
    /// The anchoring chain first, then each earlier chain of the basis once ([`ask`]).
    pub lanes: Vec<Lane>,
    pub own: Option<String>,
}

/// One chain the gate reads: its registry and start block as the home reads that chain, and its nodes.
#[derive(Clone, Debug)]
pub struct Lane {
    pub chain: u64,
    pub registry: [u8; 20],
    pub from_block: u64,
    pub eps: Vec<Endpoint>,
}

impl Ask {
    /// The anchoring chain's lane.
    pub fn anchoring(&self) -> &Lane {
        &self.lanes[0]
    }

    /// The start block this home reads `chain` from (a batch on an earlier chain is asked about from that chain's).
    pub fn from_block_of(&self, chain: u64) -> u64 {
        self.lanes.iter().find(|l| l.chain == chain).unwrap_or(self.anchoring()).from_block
    }
}

/// What the gate needs from a home's ground (no chain read here), the one way both ends ask: every chain of the
/// basis with the registry and start block the home reads it with (`Ground::window_of`). The anchoring chain must
/// be set and have a node; a missing setting is refused by name, since an exit cannot pass without reading the
/// chain. An earlier chain is kept with whatever nodes it has: one with none is named unread by [`read`].
pub fn ask(root: PathBuf, ground: &zikaron_seal::ground::Ground, eps: &[Endpoint], own: Option<String>) -> Result<Ask, Trouble> {
    let chain = ground.chain_id.ok_or_else(|| Trouble::text(Code::NoChainId, ""))?;
    let registry = ground.registry.ok_or_else(|| Trouble::text(Code::NoRegistry, ""))?;
    let of = |c: u64| -> Vec<Endpoint> { eps.iter().filter(|e| e.chain == c).cloned().collect() };
    let first = Lane { chain, registry, from_block: ground.from_block, eps: of(chain) };
    if first.eps.is_empty() {
        return Err(Trouble::text(Code::NoEndpoint, chain.to_string()));
    }
    let mut lanes = vec![first];
    for c in ground.other_chains() {
        if let Some((registry, from_block)) = ground.window_of(c) {
            lanes.push(Lane { chain: c, registry, from_block, eps: of(c) });
        }
    }
    Ok(Ask { root, lanes, own })
}

/// What the gate read (kept for tests and for saying why).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// The lineage whose anchors were read (sorted).
    pub senders: Vec<String>,
    /// The anchored entry ids the chain answered (bare lower hex, sorted).
    pub anchored: Vec<String>,
    /// The same, each with the chain it was read on (sorted).
    pub on_chain: Vec<(u64, String)>,
    /// The entry ids of this home's ledger that passed checking (bare lower hex, sorted).
    pub verified: Vec<String>,
    /// Anchors this home lacks ([`missing_of`]).
    pub missing: Vec<String>,
    /// The earlier chains not read, each named with why (the anchoring chain not read refuses the exit instead).
    pub unread: Vec<Why>,
}

fn bare(s: &str) -> String {
    s.trim().trim_start_matches("0x").to_ascii_lowercase()
}

/// Reads the chain now and judges. Every chain of the basis is read in its own window (`zikaron_glue::basis`), as
/// the self-audit reads its basis: the anchoring chain not read refuses (a range not read is never an empty result);
/// an earlier chain not read is named in [`Reading::unread`] and the chains read are judged. The anchors read are
/// the lineage's (every key that wrote an entry in this ledger, plus the identity's own address); which of them
/// this home lacks is [`missing_of`]. Blocking network work: called on the exit's last step.
pub fn read<H: Held>(ask: &Ask, end: &H) -> Result<Reading, H::Fail> {
    let pile = end.pile()?;
    let mut verified: Vec<String> = pile.iter().filter_map(|b| zikaron_glue::book::check(b).ok()).map(|e| bare(&e.id_hex())).collect();
    verified.sort();
    verified.dedup();
    // The keys that wrote in this ledger, plus the identity's own. A successor named only by a handover keeps
    // writing elsewhere, and its anchors there are not this home's to hold.
    let mut senders: Vec<String> = pile.iter().filter_map(|b| zikaron_glue::book::check(b).ok()).map(|e| e.author).collect();
    if let Some(a) = &ask.own {
        senders.push(a.clone());
    }
    // The key the succession book names in this key's place, where this copy does not know it (a backup from before the
    // change, a second machine): the copy is behind, and that key's anchors say so. A successor this copy names keeps
    // writing elsewhere, and its anchors there stay no business of this home's.
    let moved_to = book_office(ask.own.as_deref(), &ask.lanes).filter(|k| zikaron_glue::book::behind_book(&pile, Some(k)));
    senders.extend(moved_to.clone());
    let mut senders: Vec<String> = senders.iter().map(|s| format!("0x{}", bare(s))).collect();
    senders.sort();
    senders.dedup();
    let (mut anchors, mut chains, mut unread) = (Vec::new(), Vec::new(), Vec::new());
    for (i, lane) in ask.lanes.iter().enumerate() {
        match read_lane(lane, &senders, end) {
            Ok(fragment) => {
                for (into, member) in [(&mut anchors, fragment.member("anchors")), (&mut chains, fragment.member("basis").and_then(|b| b.member("chains")))] {
                    if let Some(zikaron::json::Value::Arr(xs)) = member {
                        into.extend(xs.iter().cloned());
                    }
                }
            }
            Err(t) if i == 0 || t.code == Code::AuditInput => return Err(t.into()),
            Err(t) => unread.push(Why::AtChain { chain: lane.chain, why: Box::new(Why::Each(vec![Why::Text(t.code.as_str().to_string()), t.why])) }),
        }
    }
    let fragment = zikaron::json::Value::Obj(vec![
        ("anchors".to_string(), zikaron::json::Value::Arr(anchors)),
        ("basis".to_string(), zikaron::json::Value::Obj(vec![("chains".to_string(), zikaron::json::Value::Arr(chains))])),
    ]);
    let mut on_chain: Vec<(u64, String)> = match fragment.member("anchors") {
        Some(zikaron::json::Value::Arr(a)) => a
            .iter()
            .filter_map(|x| match (x.member("chainId"), x.member("hash").and_then(zikaron::json::Value::as_str)) {
                (Some(zikaron::json::Value::Int(c)), Some(h)) => Some((*c, bare(h))),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    on_chain.sort();
    on_chain.dedup();
    let mut anchored: Vec<String> = on_chain.iter().map(|(_, h)| h.clone()).collect();
    anchored.sort();
    anchored.dedup();
    let mut owners: Vec<&str> = ask.own.as_deref().into_iter().collect();
    owners.extend(moved_to.as_deref());
    let missing = missing_of(&pile, &fragment, &owners, &anchored, &verified);
    Ok(Reading { senders, anchored, on_chain, verified, missing, unread })
}

/// The key the succession book names in `own`'s place on the first chain of the basis whose book reads, when that is
/// another key: `None` where no book reads (no row, other code, no answer: the ledger's own lineage stands).
fn book_office(own: Option<&str>, lanes: &[Lane]) -> Option<String> {
    let own: [u8; 20] = zikaron::hexfmt::decode(&format!("0x{}", bare(own?)))?.try_into().ok()?;
    lanes.iter().find_map(|l| {
        let crate::book::State::At(at) = crate::book::state(&l.eps, l.chain).ok()? else { return None };
        let k = crate::book::address(&l.eps, l.chain, &at, zikaron_anchor::book::Call::Current, &own).ok()?;
        (k != own).then(|| zikaron::hexfmt::encode(&k))
    })
}

/// One chain's window read now: its head as its nodes agree on it, then its anchors, nodes agreeing.
fn read_lane(lane: &Lane, senders: &[String], facts: &dyn Facts) -> Result<zikaron::json::Value, Trouble> {
    if lane.eps.is_empty() {
        return Err(Trouble::text(Code::NoEndpoint, lane.chain.to_string()));
    }
    let (head, _) = crate::node::head_block(&lane.eps, lane.chain)?;
    let registry = zikaron::hexfmt::encode(&lane.registry);
    let window = zikaron_glue::basis::Window { chain: lane.chain, registry: &registry, from_block: lane.from_block, to_block: head.max(lane.from_block), senders };
    let basis = zikaron::json::canon_bytes(&zikaron_glue::basis::basis_of(&window));
    match crate::agree::scan(&lane.eps, &basis, facts)? {
        crate::agree::Scan::Basis(a) => Ok(a.fragment),
        crate::agree::Scan::NoLabel { .. } => Err(Trouble::text(Code::AuditInput, "")),
    }
}

/// The anchors this home lacks: the one ledger reading of this pile under the fragment read
/// (`zikaron_glue::book::read`), its `MISSING` rows and its `UNPROVEN` records whose hash is no byte string of the pile
/// (law §8.6 items 4, 11 and 15). Bytes this home holds are nothing to fetch, whatever the audit lists them as (an old
/// law's entry a second machine anchored after the move, say). A record the lineage trim discards (`DISCARDED`: a retired key's
/// late anchor, a stranger's) is never missing, with one exception: a key of `owners` outside this pile's lineage, the
/// identity's own or the one the book names in its place (its anchors say this ledger has entries elsewhere that name
/// it). A pile the reading cannot read under one
/// root (none yet, or two) keeps the plain rule: every anchor read without a checked entry here.
pub fn missing_of(pile: &[Vec<u8>], fragment: &zikaron::json::Value, owners: &[&str], anchored: &[String], verified: &[String]) -> Vec<String> {
    let Ok(read) = zikaron_glue::book::read(pile, fragment) else {
        return anchored.iter().filter(|h| verified.binary_search(h).is_err()).cloned().collect();
    };
    let hash = |r: &zikaron::json::Value, k: &str| r.member(k).and_then(zikaron::json::Value::as_str).map(bare);
    let in_pile: std::collections::BTreeSet<String> = pile.iter().map(|b| zikaron::hexfmt::encode(&zikaron_glue::book::entry_id(b))).map(|h| bare(&h)).collect();
    let mut out: Vec<String> = read.rows("missing").iter().filter_map(|r| hash(r, "hash").or_else(|| r.as_str().map(bare))).chain(read.rows("unproven").iter().filter_map(|r| hash(r, "hash"))).filter(|h| !in_pile.contains(h)).collect();
    for own in owners.iter().map(|o| bare(o)).filter(|o| !read.lineage.iter().any(|k| bare(k) == *o)) {
        out.extend(read.rows("discarded").iter().filter(|r| hash(r, "sender").as_deref() == Some(own.as_str())).filter_map(|r| hash(r, "hash")));
    }
    out.sort();
    out.dedup();
    out
}

/// A home's tail against the chain, judged by the gate's own [`read`] (same lineage, same node agreement):
/// `Ok((missing, anchors))`. Every check that clears a home's read-only mark or writes "newer entries elsewhere"
/// uses this, so no narrower check can clear a mark the gate placed.
pub fn tail<H: Held>(ask: &Ask, end: &H) -> Result<(usize, usize), H::Fail> {
    let r = read(ask, end)?;
    Ok((r.missing.len(), r.anchored.len()))
}

/// Proof that the gate let an exit through: the reading it made, for the home it read. Only [`pass`]
/// constructs one, and every effect that lets facts leave the machine requires one (a batch's broadcast,
/// `batch::cast`; each end's exports), so none of them can run without the gate.
#[derive(Clone, Debug)]
pub struct Pass {
    reading: Reading,
    root: PathBuf,
}

impl Pass {
    /// What the gate read.
    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    /// The home the gate read.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }
}

/// The gate itself: [`read`], then refuse by name if any anchor is missing here, placing the home's read-only
/// mark (the way to fetching what is missing, [`End::behind`]). The mark is an early warning, not the safeguard:
/// the next exit reads the chain again. On success returns the [`Pass`] the exits require.
pub fn pass<H: Held>(ask: &Ask, end: &H) -> Result<Pass, H::Fail> {
    // Chain not read (no node, none reached, nodes disagree): the exit is refused as such and the home is not
    // marked.
    let r = read(ask, end).map_err(|f| end.unread(f))?;
    if !r.missing.is_empty() {
        // If the mark cannot be written, that failure is the refusal (reported now, with its cause), never a
        // refusal pointing to a fetch path that was not set up.
        return Err(end.behind(r.missing.len()));
    }
    Ok(Pass { reading: r, root: ask.root.clone() })
}

