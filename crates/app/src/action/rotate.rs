use super::*;

/// One step of changing this seat's key in office (`rotatex`). Closed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RotateStep {
    /// Read where the change stands on the chain (background).
    Look,
    /// Ask of a given address what can be seen of it holding office elsewhere (background): this ledger, this machine,
    /// the chain and the book on every chain of the basis (law §7.5). Clean, [`Shell::rot_vetted`] names it.
    Vet { to: String },
    /// Take the address just vetted as the next key: this machine keeps no key for it.
    Hand { to: String },
    /// Make the next key: from the same recovery words, from new ones (the words made by `NewIdentity` and the three
    /// cells copied back), or drawn (an identity of one existing key).
    Begin { source: crate::rotatex::Source, answers: Vec<(usize, crate::secret::Secret)> },
    /// The key in office tells the book on this chain the next key (background).
    Declare { chain: u64 },
    /// The key in office sends the next key what it lacks on this chain (background): a plain transfer.
    Fund { chain: u64 },
    /// Sign the succession; the next key takes office.
    Write,
    /// The key now in office takes the record up in the book on this chain (background).
    Accede { chain: u64 },
    /// Give up a change before its succession is written: the next key is dropped, or the given address let go.
    Cancel,
}

impl RotateStep {
    /// Whether this step writes the ledger (the succession).
    pub fn writes(&self) -> bool {
        matches!(self, RotateStep::Write)
    }

    /// Whether this step sends on chain or signs: each needs this seat's key.
    pub fn uses_key(&self) -> bool {
        !matches!(self, RotateStep::Look | RotateStep::Vet { .. })
    }
}

/// The seat changing its key: the current identity's row and seat, its root, key in office, next key and generation.
struct Seat {
    row: crate::identity::Row,
    seat: crate::roles::Role,
    root: Address,
    current: Address,
    next: Option<Address>,
    generation: u64,
}

fn seat_now() -> Result<Seat, crate::fault::Fault> {
    let (row, seat) = listed_now()?;
    seat_in(row, seat)
}

fn seat_in(row: crate::identity::Row, seat: crate::roles::Role) -> Result<Seat, crate::fault::Fault> {
    let office = row.office(seat).ok_or_else(|| crate::fault::Fault::known(crate::fault::Known::SeatUnseated, row.id.clone()))?;
    let root = row.address(seat).ok_or_else(|| crate::fault::Fault::known(crate::fault::Known::SeatUnseated, row.id.clone()))?;
    Ok(Seat { root, current: Address(office.current), next: office.next.map(Address), generation: office.generation, row, seat })
}

/// The succession that last moved this seat to its key in office, read off the ledger table in hand: its id and the
/// key that signed it (`None`: the key in office was never moved to).
pub fn last_move(shell: &Shell, current: &Address) -> Option<(String, String)> {
    let rows = shell.rows.as_ref().map(|(r, _)| r.as_slice())?;
    rows.iter()
        .filter(|r| r.law == zikaron_glue::book::Law::Two && r.kind.goes_alone() && r.facts.to.as_deref().is_some_and(|to| to.eq_ignore_ascii_case(&current.hex())) && !r.author.eq_ignore_ascii_case(&current.hex()))
        .max_by_key(|r| r.seq)
        .map(|r| (r.id.clone(), r.author.clone()))
}

/// The records kept on this machine alone (deleted before they were ever published): never put on chain.
fn kept_local(shell: &Shell) -> std::collections::BTreeSet<String> {
    shell.rows.as_ref().map(|(r, _)| r.iter().filter(|x| x.lamp.local()).map(|x| x.id.to_ascii_lowercase()).collect()).unwrap_or_default()
}

/// Where this seat's change stands now, from the register, the ledger table, the last self-audit, the queue and what
/// the chain was last read to say (`Shell::rotation`).
pub fn rotation_stage(shell: &Shell) -> Option<crate::rotatex::Stage> {
    let (row, seat) = crate::identity::now_row(shell.identities.as_ref()?)?;
    let s = seat_in(row, seat).ok()?;
    // What is owed on chain is read off a self-audit in step with the ledger alone (`Shell::audit_report_in_step`).
    let report = shell.audit_report_in_step();
    let basis: Vec<u64> = shell.basis_chains().into_iter().map(|(c, _, _)| c).collect();
    let chains = shell.rotation.clone().unwrap_or_default();
    // Handed to a key elsewhere: what is left here is to put the succession on chain.
    if let Some(to) = shell.handed.as_deref().and_then(Address::parse) {
        let (id, by) = last_move(shell, &to).unwrap_or_default();
        return Some(crate::rotatex::stage_handed(&id, &by, report, &basis));
    }
    if let Some(to) = shell.rot_given {
        return Some(crate::rotatex::stage_given(s.current, to, report, shell.queue.len(), &kept_local(shell), &basis, &chains));
    }
    let moved = last_move(shell, &s.current).map(|(id, _)| id);
    Some(crate::rotatex::stage(s.current, s.next, moved.as_deref(), report, shell.queue.len(), &kept_local(shell), &basis, &chains))
}

/// Where a change would stand were none under way, for this seat: what pressing "change key" meets after a change that
/// is done.
pub fn start_stage(shell: &Shell) -> Option<crate::rotatex::Stage> {
    let (row, seat) = crate::identity::now_row(shell.identities.as_ref()?)?;
    seat_in(row, seat).ok().map(|s| may_start(shell, s.current))
}

/// Where a change would stand were none under way (the stage asked with no next key and no last move): what the
/// next key's making waits on.
fn may_start(shell: &Shell, current: Address) -> crate::rotatex::Stage {
    let basis: Vec<u64> = shell.basis_chains().into_iter().map(|(c, _, _)| c).collect();
    let chains = shell.rotation.clone().unwrap_or_default();
    crate::rotatex::stage(current, None, None, shell.audit_report_in_step(), shell.queue.len(), &kept_local(shell), &basis, &chains)
}

/// The refusal for a change the succession book does not let start: each chain it does not read on, with why.
fn bookless(chains: &[(u64, crate::rotatex::Lack)]) -> crate::fault::Fault {
    let named: Vec<String> = chains.iter().map(|(c, why)| format!("{c}:{}", why.as_str())).collect();
    crate::fault::Fault::known(crate::fault::Known::RotateBookless, named.join(" "))
}

/// The refusal for a change with this many entries not on chain.
fn owed_fault(n: usize) -> crate::fault::Fault {
    crate::fault::Fault::known(crate::fault::Known::RotateOwed, n.to_string())
}

/// What each chain of the basis says for this change, read on the task's thread: the book (its row, its code against
/// the lock, then what the key in office declared and the root's current key), and, while a next key waits, what it
/// must hold (the estimate of its succession anchor and of the book's `accede`, times the fee cap and the margin) and
/// what it holds.
fn read_chains(eps: Vec<crate::chainx::Endpoint>, basis: Vec<(u64, Address)>, root: Address, before: Address, next: Option<Address>) -> Result<Vec<crate::rotatex::Chain>, crate::fault::Fault> {
    use crate::rotatex::{Book, Chain};
    crate::chainx::speak();
    let mut out = Vec::new();
    for (chain, registry) in basis {
        let mine: Vec<crate::chainx::Endpoint> = eps.iter().filter(|e| e.chain == chain).cloned().collect();
        let (book, at) = match zikaron_send::book::state(&mine, chain)? {
            zikaron_send::book::State::Off => (Book::Off, None),
            zikaron_send::book::State::Wrong => (Book::Wrong, None),
            zikaron_send::book::State::At(at) => {
                let pending = zikaron_send::book::address(&mine, chain, &at, zikaron_anchor::book::Call::Pending, &before.0)?;
                let current = zikaron_send::book::address(&mine, chain, &at, zikaron_anchor::book::Call::Current, &root.0)?;
                (Book::Read { pending, current }, Some(at))
            }
        };
        let (need, have) = match next {
            Some(n) => {
                let data = zikaron_anchor::send::registry_calldata(&[[0u8; 32]]);
                let call = zikaron_anchor::send::estimate_call(&n.0, &registry.0, &data);
                let e = zikaron_send::batch::estimate(&zikaron_send::batch::GasAsk { chain, call, data, eps: mine.clone() })?;
                let mut gas = e.gas;
                // Once declared, the book's `accede` from the next key is estimated too (before, it would revert).
                if let (Some(at), Book::Read { pending, .. }) = (at, book) {
                    if pending == n.0 {
                        let accede = zikaron_send::one::Call { chain, to: at, value: 0, data: zikaron_anchor::book::Call::Accede.data(&before.0) };
                        gas = gas.saturating_add(zikaron_send::one::estimate(&mine, &n.0, &accede)?.0);
                    }
                }
                let (have, _) = crate::chainx::balance(&mine, chain, &n)?;
                (Some(crate::rotatex::need_of(gas, e.fees.max_fee)), Some(have))
            }
            None => (None, None),
        };
        out.push(Chain { chain, book, need, have });
    }
    Ok(out)
}

/// The words of a transaction that fell (shown on the change's sheet): its hash, and what it used.
fn fell_said(f: &zikaron_send::one::Fell) -> String {
    match f.gas_used {
        Some(g) => format!("{} · gasUsed={g} · status={}", f.tx, f.status),
        None => format!("{} · status={}", f.tx, f.status),
    }
}

/// Take one step of this seat's key change.
pub(super) fn rotate(shell: &mut Shell, step: RotateStep) -> Result<Applied, crate::fault::Fault> {
    use crate::fault::{Fault, Known};
    use crate::rotatex::{Source, Stage};
    // A step that makes a key, sends from one or writes the ledger is this home's writer's alone.
    if step.uses_key() {
        shell.may_write_entries()?;
    }
    let s = seat_now()?;
    let basis: Vec<(u64, Address)> = shell.basis_chains().into_iter().map(|(c, r, _)| (c, r)).collect();
    let eps = shell.endpoints.clone();
    // The key the book was told by, and which the next key takes the record from: the key in office before the
    // succession, the key that signed it after.
    let before = match last_move(shell, &s.current) {
        Some((_, author)) if s.next.is_none() && shell.rot_given.is_none() => Address::parse(&author).unwrap_or(s.current),
        _ => s.current,
    };
    let spawn = |shell: &mut Shell, work: Box<dyn FnOnce() -> Result<Done, Fault> + Send>| -> Applied {
        match shell.tasks.spawn(Kind::Rotate, work) {
            Spawned::Started => Applied::Started(Kind::Rotate),
            Spawned::InFlight => Applied::Refused(Kind::Rotate),
        }
    };
    match step {
        RotateStep::Look => {
            let (root, next) = (s.root, s.next);
            Ok(spawn(shell, Box::new(move || read_chains(eps, basis, root, before, next).map(|chains| Done::Rotation { chains, said: None }))))
        }
        RotateStep::Vet { to } => {
            let who = Address::parse(&to).ok_or_else(|| Fault::known(Known::AddressShape, to.trim().to_string()))?;
            shell.rot_vetted = None;
            let items = shell.home.as_ref().map(|h| h.ledger()?.pile().map(|p| p.items)).transpose()?.unwrap_or_default();
            let reg = crate::register::view()?;
            let ground = ground(shell)?;
            let lanes = shell.basis_chains();
            Ok(spawn(
                shell,
                Box::new(move || {
                    crate::chainx::speak();
                    fit_here(&items, &reg, &who)?;
                    for (chain, registry, from) in lanes {
                        let mine: Vec<crate::chainx::Endpoint> = eps.iter().filter(|e| e.chain == chain).cloned().collect();
                        // What the address sent up to the chain's head (the ground as it stands reaches no further than its
                        // start block).
                        let (head, _) = crate::chainx::head_block(&mine, chain)?;
                        let g = crate::auditx::Ground { chain, registry, from_block: from, to_block: head.max(from), earlier: Vec::new(), ..ground.clone() };
                        let seen = crate::succeedx::look_at(&mine, &g, &who)?;
                        if seen.anchors > 0 {
                            return Err(Fault::known(Known::AlreadyRooted, who.hex()));
                        }
                        crate::succeedx::seated_in_book(&mine, chain, &who)?;
                    }
                    Ok(Done::RotateVetted { to: who })
                }),
            ))
        }
        RotateStep::Hand { to } => {
            let who = Address::parse(&to).ok_or_else(|| Fault::known(Known::AddressShape, to.trim().to_string()))?;
            if shell.rot_vetted != Some(who) {
                return Err(Fault::known(Known::NotAudited, who.hex()));
            }
            match may_start(shell, s.current) {
                Stage::Ready if s.next.is_none() => {}
                Stage::Bookless { chains } => return Err(bookless(&chains)),
                Stage::Owed { n } => return Err(owed_fault(n)),
                other => return Err(Fault::known(Known::RotateOwed, other.as_str().to_string())),
            }
            shell.rot_vetted = None;
            shell.rot_given = Some(who);
            Ok(Applied::Rotated { stage: rotation_stage(shell).map(|x| x.as_str()).unwrap_or_default().to_string() })
        }
        RotateStep::Begin { source, answers } => {
            if s.next.is_some() {
                return Ok(Applied::Rotated { stage: rotation_stage(shell).map(|x| x.as_str()).unwrap_or_default().to_string() });
            }
            // Whether a change may start is the stage's to say, asked with no change under way: every entry the key in
            // office signed on chain first (law §5.7, read off a self-audit in step with the ledger; one behind it is
            // asked again first, by name), every chain of the basis read, and the succession book reading on each.
            match may_start(shell, s.current) {
                Stage::Ready => {}
                Stage::Behind => {
                    let _ = start_audit(shell);
                    return Err(Fault::known(Known::AuditBehind, String::new()));
                }
                Stage::Owed { n } => return Err(Fault::known(Known::RotateOwed, n.to_string())),
                Stage::Bookless { chains } => return Err(bookless(&chains)),
                // A chain not read yet: read now, and nothing made.
                other => {
                    let (root, before) = (s.root, s.current);
                    let _ = spawn(shell, Box::new(move || read_chains(eps, basis, root, before, None).map(|chains| Done::Rotation { chains, said: None })));
                    return Ok(Applied::Rotated { stage: other.as_str().to_string() });
                }
            }
            let malformed = || Fault::known(Known::KeyMalformed, crate::lang::t(crate::lang::Key::Tail013).to_string());
            let group = |g: u64| u32::try_from(g).ok().filter(|g| *g < crate::family::HARDENED).ok_or_else(malformed);
            let key = match (source, s.row.kind()) {
                (Source::SameWords, crate::identity::Kind::Words) => {
                    let seed = crate::keybox::get(&crate::places::seed_slot(&s.row.id))?.ok_or_else(|| Fault::known(Known::KeychainMissing, crate::places::seed_slot(&s.row.id)))?;
                    let mut e = <[u8; crate::family::ENTROPY_BYTES]>::try_from(seed.as_slice()).map_err(|_| malformed())?;
                    let k = crate::key::derived_at(&e, s.seat, group(s.generation + 1)?);
                    zikaron_os::wipe(&mut e);
                    k.ok_or_else(malformed)?
                }
                (Source::NewWords, crate::identity::Kind::Words) => {
                    // New words change the whole identity: every seat moves to them, each writing its own succession;
                    // a change another seat began is taken up with the same words.
                    let pending = crate::keybox::get(&crate::places::seed_next_slot(&s.row.id))?;
                    match pending {
                        Some(e) => {
                            let mut e = <[u8; crate::family::ENTROPY_BYTES]>::try_from(e.as_slice()).map_err(|_| malformed())?;
                            let k = crate::key::derived_at(&e, s.seat, crate::family::GROUP);
                            zikaron_os::wipe(&mut e);
                            k.ok_or_else(malformed)?
                        }
                        None => {
                            new_words_may_start(&s.row)?;
                            let f = shell.new_words.as_ref().ok_or_else(|| Fault::known(Known::PhraseConfirm, String::new()))?;
                            crate::identity::confirm(f, &answers)?;
                            let k = crate::key::derived_at(f.entropy(), s.seat, crate::family::GROUP).ok_or_else(malformed)?;
                            crate::keybox::put(&crate::places::seed_next_slot(&s.row.id), f.entropy())?;
                            k
                        }
                    }
                }
                (Source::Drawn, crate::identity::Kind::Existing) => crate::key::generate()?,
                _ => return Err(Fault::known(Known::IdentitiesShape, source.as_str().to_string())),
            };
            let next = key.address().ok_or_else(malformed)?;
            crate::key::install_at(&crate::places::key_slot(&next), &key)?;
            let id = s.row.id.clone();
            let seat = s.seat;
            let reg = crate::register::change(|reg| {
                crate::identity::set_next(reg, &id, seat, Some(next))?;
                Ok(reg.clone())
            })?;
            shell.seat_identities(Some(reg));
            shell.new_words = None;
            shell.rotation = None;
            Ok(Applied::Rotated { stage: rotation_stage(shell).map(|x| x.as_str()).unwrap_or_default().to_string() })
        }
        RotateStep::Declare { chain } | RotateStep::Fund { chain } | RotateStep::Accede { chain } => {
            let secret = signing_key(shell, crate::sign::Use::Anchor)?;
            let ask = crate::exitgate::ask_of(shell)?;
            let urls: Vec<crate::chainx::NodeAddr> = eps.iter().filter(|e| e.chain == chain).map(|e| e.url.clone()).collect();
            let book = zikaron_anchor::book::at(chain);
            let call = match (&step, s.next.or(shell.rot_given), book) {
                (RotateStep::Declare { .. }, Some(next), Some(at)) => zikaron_send::one::Call { chain, to: at, value: 0, data: zikaron_anchor::book::Call::Declare.data(&next.0) },
                (RotateStep::Accede { .. }, None, Some(at)) => zikaron_send::one::Call { chain, to: at, value: 0, data: zikaron_anchor::book::Call::Accede.data(&before.0) },
                (RotateStep::Fund { .. }, Some(next), _) => {
                    let c = shell.rotation.as_ref().and_then(|cs| cs.iter().find(|c| c.chain == chain).copied());
                    let lack = c.and_then(|c| Some(c.need?.saturating_sub(c.have?))).unwrap_or(0);
                    let value = u64::try_from(lack).map_err(|_| Fault::known(Known::InsufficientFunds, lack.to_string()))?;
                    zikaron_send::one::Call::transfer(chain, next.0, value)
                }
                _ => return Err(Fault::known(Known::BookCode, chain.to_string())),
            };
            let (root, next) = (s.root, s.next);
            let wait = std::time::Duration::from_secs(60);
            Ok(spawn(
                shell,
                Box::new(move || {
                    crate::chainx::speak();
                    let mine: Vec<crate::chainx::Endpoint> = eps.iter().filter(|e| e.chain == chain).cloned().collect();
                    // A book call goes only to a book whose code reads back as the lock, now.
                    if !call.data.is_empty() && zikaron_send::book::state(&mine, chain)? != zikaron_send::book::State::At(call.to) {
                        return Err(Fault::known(Known::BookCode, chain.to_string()));
                    }
                    let from = zikaron_send::one::PlainSigner::from(&secret).ok_or_else(|| Fault::known(Known::KeyMalformed, String::new()))?;
                    let (_, fees) = zikaron_send::one::estimate(&mine, &from, &call)?;
                    let pass = crate::exitgate::pass(&ask)?;
                    let fell = zikaron_send::one::send(&pass, &urls, &call, &secret, fees, wait)?;
                    let chains = read_chains(eps, basis, root, before, next)?;
                    Ok(Done::Rotation { chains, said: Some(fell_said(&fell)) })
                }),
            ))
        }
        RotateStep::Write => {
            let given = shell.rot_given;
            let next = s.next.or(given).ok_or_else(|| Fault::known(Known::NoIdentity, format!("{} next", s.row.id)))?;
            match rotation_stage(shell) {
                Some(Stage::Write) => {}
                Some(Stage::Behind) => {
                    let _ = start_audit(shell);
                    return Err(Fault::known(Known::AuditBehind, String::new()));
                }
                Some(Stage::Bookless { chains }) => return Err(bookless(&chains)),
                other => return Err(Fault::known(Known::RotateOwed, other.map(|x| x.as_str()).unwrap_or_default().to_string())),
            }
            // A given address: `handover`, which `follow_office` leaves as handed (`keyrotation` would have this machine
            // look for that key among its own, and refuse every write for want of it).
            let kind = if given.is_some() { crate::succeedx::KIND_HANDOVER } else { crate::succeedx::KIND_ROTATION };
            if given.is_some() {
                let items = shell.home.as_ref().map(|h| h.ledger()?.pile().map(|p| p.items)).transpose()?.unwrap_or_default();
                fit_here(&items, &crate::register::view()?, &next)?;
            }
            let (head, secret) = ready_to_append(shell)?;
            let (effective, statement) = crate::succeedx::fill(kind, "", "", (shell.clock)());
            let body = crate::succeedx::succession_body(&next.hex(), kind, &effective, &statement)?;
            let sealed = crate::entryx::seal(&secret, zikaron_glue::book::Kind::Succession.as_str(), head.0 + 1, Some(&head.1), body)?;
            drop(secret);
            let id = land_sealed(shell, sealed)?;
            if given.is_some() {
                // This machine holds the old key alone: it puts on chain what it signed, and writes nothing more.
                shell.rot_given = None;
                shell.rotation = None;
                let n = queue_it(shell, &id);
                shell.handed = Some(next.hex());
                shell.stale_rows();
                return Ok(Applied::Queued { id, queued: n.queued, next: n.next });
            }
            // The next key takes office: one generation on, the key it replaces kept to open what was sealed to it.
            let (rid, seat) = (s.row.id.clone(), s.seat);
            let reg = crate::register::change(|reg| {
                crate::identity::take_office(reg, &rid, seat)?;
                Ok(reg.clone())
            })?;
            // New words take the identity's seed (and, for the primary identity, its recovery seal) once every seat
            // is on them: the last succession written (`words_complete`); until then the old words still hold a seat.
            let reg = match words_complete(&reg, &rid)? {
                Some(reg) => reg,
                None => reg,
            };
            shell.seat_identities(Some(reg));
            shell.anchor = Some(next);
            shell.rotation = None;
            let n = queue_it(shell, &id);
            shell.stale_rows();
            Ok(Applied::Queued { id, queued: n.queued, next: n.next })
        }
        RotateStep::Cancel => {
            if shell.rot_given.take().is_some() {
                return Ok(Applied::Rotated { stage: rotation_stage(shell).map(|x| x.as_str()).unwrap_or_default().to_string() });
            }
            let Some(next) = s.next else { return Ok(Applied::Rotated { stage: String::new() }) };
            let (rid, seat) = (s.row.id.clone(), s.seat);
            let reg = crate::register::change(|reg| {
                crate::identity::set_next(reg, &rid, seat, None)?;
                Ok(reg.clone())
            })?;
            crate::keybox::drop_item(&crate::places::key_slot(&next))?;
            // New words another seat already moved to stay pending for this one: only words no seat holds yet go.
            if !words_held(&reg, &rid)? {
                crate::keybox::drop_item(&crate::places::seed_next_slot(&rid))?;
            }
            shell.seat_identities(Some(reg));
            shell.rotation = None;
            Ok(Applied::Rotated { stage: rotation_stage(shell).map(|x| x.as_str()).unwrap_or_default().to_string() })
        }
    }
}

/// What this ledger and this machine tell of a key to hand a seat to (law §7.5): it is not this ledger's root nor a key of
/// its lineage (`zikaron_glue::book::Ledger::may_succeed`, as every road asks it), and holds no seat here.
fn fit_here(items: &[Vec<u8>], reg: &crate::identity::Registry, to: &Address) -> Result<(), crate::fault::Fault> {
    if let Ok(read) = zikaron_glue::book::read(items, &zikaron_glue::book::empty_fragment()) {
        if !read.may_succeed(&to.hex()) {
            return Err(crate::fault::Fault::known(crate::fault::Known::AlreadyRooted, to.hex()));
        }
    }
    crate::succeedx::seated_here(reg, to)
}

/// Whether new recovery words may start changing this identity: a seat that holds no ledger has no succession to
/// write, so its root itself moves to the new words; that is refused, by name, for an author seat (the identity is
/// named by its author seat's root) and for a seat some grant on this machine names as its grantee (that grant would
/// lose its holder). The way out, said with the refusal: open a ledger for that seat first, then change the words.
fn new_words_may_start(row: &crate::identity::Row) -> Result<(), crate::fault::Fault> {
    use crate::roles::Role;
    for seat in row.seats() {
        if crate::identity::holds_ledger(row, seat) {
            continue;
        }
        let root = row.address(seat).map(|a| a.hex()).unwrap_or_default();
        if seat == Role::Author || grants_name(&root) {
            return Err(crate::fault::Fault::known(crate::fault::Known::SeatUnhomed, root));
        }
    }
    Ok(())
}

/// Whether a grant in a ledger this machine keeps (each identity's each seat's home) names `root` as its grantee.
fn grants_name(root: &str) -> bool {
    let Ok(reg) = crate::register::view() else { return false };
    reg.rows.iter().flat_map(|r| r.seats().into_iter().filter_map(move |s| r.home(s))).any(|h| {
        crate::home::Home::open(&h).ok().and_then(|home| crate::grantx::table(&home).ok()).is_some_and(|rows| rows.iter().any(|g| g.grantee.eq_ignore_ascii_case(root)))
    })
}

/// Whether a change to new recovery words is complete for identity `id`: every seat with a ledger has the new words'
/// key in office. Complete: the new words take the seed slot (and, for the primary identity, the recovery seal), a
/// seat with no ledger takes the new words' key as its root ([`crate::identity::reroot`]), the pending words are
/// dropped, and the register as written is returned. Not complete (or no change to new words under way): `None`.
fn words_complete(reg: &crate::identity::Registry, id: &str) -> Result<Option<crate::identity::Registry>, crate::fault::Fault> {
    let Some(next) = crate::keybox::get(&crate::places::seed_next_slot(id))? else { return Ok(None) };
    let mut e = <[u8; crate::family::ENTROPY_BYTES]>::try_from(next.as_slice()).map_err(|_| crate::fault::Fault::known(crate::fault::Known::KeyMalformed, String::new()))?;
    let row = reg.rows.iter().find(|r| r.id.eq_ignore_ascii_case(id)).cloned().ok_or_else(|| crate::fault::Fault::known(crate::fault::Known::NoIdentity, id.to_string()))?;
    let key_of = |seat| crate::key::derived_at(&e, seat, crate::family::GROUP);
    let done = row.seats().into_iter().filter(|s| crate::identity::holds_ledger(&row, *s)).all(|s| key_of(s).and_then(|k| k.address()) == row.current(s));
    if !done {
        zikaron_os::wipe(&mut e);
        return Ok(None);
    }
    let mut moved: Option<crate::key::Secret> = None;
    for seat in row.seats().into_iter().filter(|s| !crate::identity::holds_ledger(&row, *s)) {
        moved = key_of(seat);
    }
    // The seat with no ledger moves first (its new key kept, the register written), so a refusal there leaves the old
    // words in the seed slot and the change still pending; only then do the new words take the seed.
    let reg = match moved {
        Some(k) => {
            let new = k.address().ok_or_else(|| crate::fault::Fault::known(crate::fault::Known::KeyMalformed, String::new()))?;
            crate::key::install_at(&crate::places::key_slot(&new), &k)?;
            let rid = id.to_string();
            match crate::register::change(move |reg| {
                crate::identity::reroot(reg, &rid, new)?;
                Ok(reg.clone())
            }) {
                Ok(r) => r,
                Err(f) => {
                    zikaron_os::wipe(&mut e);
                    return Err(f);
                }
            }
        }
        None => reg.clone(),
    };
    crate::keybox::drop_item(&crate::places::seed_slot(id))?;
    crate::keybox::put(&crate::places::seed_slot(id), &e)?;
    if crate::keybox::primary()?.is_some_and(|(p, _)| p.eq_ignore_ascii_case(id)) {
        crate::keybox::drop_recovery(id)?;
        crate::keybox::add_recovery(id, crate::keybox::PrimaryKind::Words, &e)?;
    }
    zikaron_os::wipe(&mut e);
    crate::keybox::drop_item(&crate::places::seed_next_slot(id))?;
    Ok(Some(reg))
}

/// Whether some seat of identity `id` already has the pending new words' key in office.
fn words_held(reg: &crate::identity::Registry, id: &str) -> Result<bool, crate::fault::Fault> {
    let Some(next) = crate::keybox::get(&crate::places::seed_next_slot(id))? else { return Ok(false) };
    let Ok(mut e) = <[u8; crate::family::ENTROPY_BYTES]>::try_from(next.as_slice()) else { return Ok(false) };
    let held = reg.rows.iter().find(|r| r.id.eq_ignore_ascii_case(id)).is_some_and(|r| r.seats().into_iter().any(|s| crate::key::derived_at(&e, s, crate::family::GROUP).and_then(|k| k.address()) == r.current(s)));
    zikaron_os::wipe(&mut e);
    Ok(held)
}

/// Whether a change to new recovery words is under way for identity `id` and not complete: its old words still hold
/// a seat, and are to be kept.
pub fn words_pending(id: &str) -> bool {
    crate::keybox::present(&crate::places::seed_next_slot(id)).unwrap_or(false)
}

/// The register's key in office follows the ledger's (`rotatex::office_of`, read with each ledger table): when the
/// ledger's key in office is not this seat's and the seat's last move was a change of key (the identity's own), the key
/// is looked for among this identity's keys (its seed's keys of every group up to `family::GROUPS_SEARCHED` at this
/// seat's index, then the vault), put in the vault and named in office, its generation the ledger's count of moves.
/// Found: true. Not found: every write is refused with `OFFICE_NOT_IN_WORDS` and nothing is written. A seat handed to
/// another key (`handover`) is left as handed.
pub fn follow_office(shell: &mut Shell, office: Option<&(String, u64, bool)>) -> bool {
    use crate::fault::{Fault, Known};
    shell.office_trouble = None;
    let Some((key, moves, rotation)) = office else { return false };
    let Some((row, seat)) = shell.identities.as_ref().and_then(crate::identity::now_row) else { return false };
    let Some(target) = Address::parse(key) else { return false };
    let generation = row.office(seat).map(|o| o.generation).unwrap_or(0);
    if !*rotation || (row.current(seat) == Some(target) && generation == *moves) {
        return false;
    }
    let mut found: Option<crate::key::Secret> = None;
    // The keys of the same words that held the seat between its root and this one: each opens what was sealed to it
    // while it held the seat, and words recover every generation.
    let mut between: Vec<crate::key::Secret> = Vec::new();
    if row.kind() == crate::identity::Kind::Words {
        if let Ok(Some(seed)) = crate::keybox::get(&crate::places::seed_slot(&row.id)) {
            if let Ok(mut e) = <[u8; crate::family::ENTROPY_BYTES]>::try_from(seed.as_slice()) {
                let at = (0..=crate::family::GROUPS_SEARCHED).find(|g| crate::key::derived_at(&e, seat, *g).is_some_and(|k| k.address() == Some(target)));
                if let Some(at) = at {
                    found = crate::key::derived_at(&e, seat, at);
                    between = (1..at).filter_map(|g| crate::key::derived_at(&e, seat, g)).collect();
                }
                zikaron_os::wipe(&mut e);
            }
        }
    }
    if found.is_none() {
        found = crate::key::load_at(&crate::places::key_slot(&target)).ok().flatten();
    }
    let Some(k) = found else {
        shell.office_trouble = Some(Fault::known(Known::OfficeNotInWords, key.clone()));
        return false;
    };
    let slot = crate::places::key_slot(&target);
    if !crate::keybox::present(&slot).unwrap_or(false) {
        if let Err(f) = crate::key::install_at(&slot, &k) {
            shell.faults.push(f);
            return false;
        }
    }
    let mut held: Vec<Address> = Vec::new();
    for k in &between {
        let Some(a) = k.address() else { continue };
        let slot = crate::places::key_slot(&a);
        if crate::keybox::present(&slot).unwrap_or(false) || crate::key::install_at(&slot, k).is_ok() {
            held.push(a);
        }
    }
    let (rid, moves) = (row.id.clone(), *moves);
    match crate::register::change(|reg| {
        crate::identity::put_office(reg, &rid, seat, moves, target)?;
        crate::identity::hold_former(reg, &rid, seat, &held)?;
        Ok(reg.clone())
    }) {
        Ok(reg) => {
            shell.seat_identities(Some(reg));
            shell.anchor = Some(target);
            true
        }
        Err(f) => {
            shell.faults.push(f);
            false
        }
    }
}
