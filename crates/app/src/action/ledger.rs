use super::*;

pub(super) fn open_entry(shell: &mut Shell, id: &str) -> Result<(String, usize), crate::fault::Fault> {
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let d = crate::ledgerx::detail(home, id)?;
    Ok((d.id, d.bytes.len()))
}

/// Writes an annotation. Published bytes never change; a correction is an annotation.
pub(super) fn annotate(shell: &mut Shell, subject: &str, note_md: &str) -> Result<String, crate::fault::Fault> {
    let subject = subject.trim().to_string();
    let note_md = note_md.trim().to_string();
    if note_md.is_empty() {
        // `note_md` is required; refuse an empty one here so the person sees why before signing.
        return Err(crate::fault::Fault::known(
            crate::fault::Known::EntryRefused,
            crate::lang::t(crate::lang::Key::Tail019).to_string(),
        ));
    }
    let subject = if subject.is_empty() {
        None
    } else {
        // The annotated entry must be an entry of this ledger that may be named: the writing rule every road asks
        // (`zikaron_glue::retraction::annotation::may_name`), so no dangling annotation reaches the chain. A subject of another
        // shape is refused for its shape, never looked up leniently or reported absent.
        let home = shell.home.as_ref().ok_or_else(|| {
            crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
        })?;
        let queued: Vec<String> = shell.queue.items.iter().map(|q| q.id.clone()).collect();
        let rows = crate::ledgerx::table(home, None, &queued)?.rows;
        zikaron_glue::retraction::annotation::may_name(&crate::retractx::lines(&rows), &subject).map_err(|why| match why {
            zikaron_glue::retraction::annotation::Invalid::Shape => crate::fault::Fault::known(crate::fault::Known::ContentShape, subject.clone()),
            zikaron_glue::retraction::annotation::Invalid::NotInLedger => crate::fault::Fault::known(crate::fault::Known::SubjectMissing, subject.clone()),
            zikaron_glue::retraction::annotation::Invalid::NotATarget => crate::fault::Fault::known(crate::fault::Known::NotATarget, subject.clone()),
        })?;
        Some(subject)
    };
    let body = crate::anchorx::annotation_body(subject.as_deref(), &note_md);
    let id = append_entry(shell, zikaron_glue::book::Kind::Annotation, body)?;
    // Queued as every other entry written here is, the same way (`queue_it`).
    queue_it(shell, &id);
    Ok(id)
}

/// Deletes a record (a `retraction`, law §6.8; `retractx`). The ledger is append-only: a new entry is written and
/// the original record stays as it was. The record may be of either segment of a continued ledger.
///
/// Only the valid form is written: pointing at a `history` entry in this ledger that is not already deleted.
/// Invalid forms (other tools might write them) are still read as they are, but cannot be produced here. If
/// the deleted record is still in the anchor queue it is removed (it will no longer be anchored as a record);
/// the delete entry itself is queued as usual.
pub(super) fn retract(shell: &mut Shell, subject: &str, note_md: &str) -> Result<(String, bool, Enqueued, bool), crate::fault::Fault> {
    let subject = subject.trim().to_string();
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let queued: Vec<String> = shell.queue.items.iter().map(|q| q.id.clone()).collect();
    let rows = crate::ledgerx::table(home, None, &queued)?.rows;
    // The rule lives in `zikaron_glue::retraction::may_retract` (also used by the command line's `retract`):
    // the subject is well formed, is a history entry in this ledger, and is not already deleted. Otherwise it
    // is refused by name, so an invalid delete is never written.
    let target = crate::retractx::may_retract(&rows, &subject).map_err(|why| {
        use crate::retractx::Invalid;
        match why {
            // Not shaped like an entry id is a shape error; well formed but not here is absent.
            Invalid::Shape => crate::fault::Fault::known(crate::fault::Known::ContentShape, subject.clone()),
            Invalid::NotInLedger => crate::fault::Fault::known(crate::fault::Known::SubjectMissing, subject.clone()),
            Invalid::NotAWork => crate::fault::Fault::known(crate::fault::Known::EntryRefused, crate::lang::t(crate::lang::Key::Tail229).to_string()),
            Invalid::Repeated => crate::fault::Fault::known(crate::fault::Known::EntryRefused, crate::lang::t(crate::lang::Key::Tail230).to_string()),
        }
    })?;
    // What the delete does to the queue is the one rule every road follows (`zikaron_seal::queue::Queue::retracting`):
    // published or not by the queue and the last self-audit's anchored set this home keeps on disk, refused by name
    // when that cannot be told (the person syncs first), the record out of the queue unless in flight.
    let last: Option<Vec<String>> = shell.remembered.as_ref().map(|a| a.rows.iter().map(|(id, _)| id.clone()).collect());
    let plan = shell
        .queue
        .retracting(&target, last.as_deref(), shell.settings.ground().can_anchor())
        .ok_or_else(|| crate::fault::Fault::known(crate::fault::Known::NotAudited, target.clone()))?;
    let published = plan.publish;
    let body = crate::retractx::body(&target, note_md);
    let id = append_typed(shell, crate::retractx::ENTRY_TYPE, body)?;
    // Record first, then touch the queue, so a failed recording leaves the queue untouched.
    let dropped = match shell.home.as_ref() {
        Some(h) => match crate::queue::amend(h, |q| q.retracted(&target, &id, plan)) {
            Ok((n, q)) => {
                shell.queue = q;
                n > 0
            }
            Err(f) => {
                shell.faults.push(f);
                false
            }
        },
        None => false,
    };
    let n = if published { queue_it(shell, &id) } else { Enqueued { queued: shell.queue.len(), next: Next::Held } };
    Ok((id, dropped, n, !published))
}

/// Appends a new entry: read the head, seal the envelope, record it.
///
/// The invariant "seq follows the head and prev points at the head" is enforced here and only here;
/// annotations and history entries share this code, so they never follow different heads.
pub(super) fn append_entry(
    shell: &mut Shell,
    kind: zikaron_glue::book::Kind,
    body: zikaron::json::Value,
) -> Result<String, crate::fault::Fault> {
    append_typed(shell, kind.as_str(), body)
}

/// Like `append_entry`, with the entry type given as a raw string (the type list is open, so types beyond the
/// seven built-in ones can only be written this way).
pub(super) fn append_typed(
    shell: &mut Shell,
    entry_type: &str,
    body: zikaron::json::Value,
) -> Result<String, crate::fault::Fault> {
    shell.may_write_entries()?;
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let head = crate::ledgerx::head(home)?.ok_or_else(|| {
        crate::fault::Fault::known(
            crate::fault::Known::NoGenesis,
            crate::lang::t(crate::lang::Key::Tail020).to_string(),
        )
    })?;
    let secret = signing_key(shell, crate::sign::Use::Sign(crate::sign::Face::Entry))?;
    shell.flow.sign = crate::anchorx::Step::Waiting;
    shell.flow.land = crate::anchorx::Step::Waiting;
    shell.flow.queue = crate::anchorx::Step::Waiting;
    let sealed = match crate::entryx::seal(&secret, entry_type, head.0 + 1, Some(&head.1), body) {
        Ok(x) => {
            shell.flow.sign = crate::anchorx::Step::Done;
            x
        }
        Err(f) => {
            shell.flow.sign = crate::anchorx::Step::Failed;
            return Err(f);
        }
    };
    land_sealed(shell, sealed)
}

/// The single recording step: annotations, history entries and grants all write ledger bytes through it.
pub(super) fn land_sealed(
    shell: &mut Shell,
    sealed: crate::entryx::Sealed,
) -> Result<String, crate::fault::Fault> {
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let ledger = home.ledger()?;
    // Every writer's one gate (`zikaron_glue::book::new_findings`): a chain finding this entry would give the ledger
    // that it did not have refuses it by name, not one byte written.
    // A pile that does not read whole is left to the ledger's own refusals (the head asked before fails closed on it).
    if let Ok(pile) = ledger.pile() {
        match zikaron_glue::book::new_findings(&pile.items, &sealed.bytes, None) {
            Ok(names) if names.is_empty() => {}
            Ok(names) => return Err(crate::fault::Fault::known(crate::fault::Known::WouldBreak, names.join(" "))),
            Err(_) => return Err(crate::fault::Fault::known(crate::fault::Known::ForkedRoot, home.root().display().to_string())),
        }
    }
    let bare = sealed.id.trim_start_matches("0x");
    let name = zikaron_store::EntryName::parse(bare).ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::Ledger, crate::lang::filln(crate::lang::Key::Tail012, &[&(bare).to_string()]))
    })?;
    match ledger.append(&name, &sealed.bytes) {
        Ok(_) => {
            shell.flow.land = crate::anchorx::Step::Done;
            // What landed, as written: a toast names the entry by this number, never by one guessed beforehand
            // (another writer may have moved the head meanwhile).
            shell.landed = Some((sealed.id.clone(), sealed.seq));
            // The ledger moved on: the last self-audit report describes the ledger before this entry.
            shell.book_changed();
        }
        Err(t) => {
            shell.flow.land = crate::anchorx::Step::Failed;
            return Err(crate::fault::Fault::known(
                crate::fault::Known::Ledger,
                format!("{t:?}"),
            ));
        }
    }
    Ok(sealed.id)
}

/// The three checks before appending: may this instance write, where is the head, is the key present.
pub(super) fn ready_to_append(
    shell: &mut Shell,
) -> Result<((u64, String), crate::key::Secret), crate::fault::Fault> {
    shell.may_write_entries()?;
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let head = crate::ledgerx::head(home)?.ok_or_else(|| {
        crate::fault::Fault::known(
            crate::fault::Known::NoGenesis,
            crate::lang::t(crate::lang::Key::Tail020).to_string(),
        )
    })?;
    let secret = signing_key(shell, crate::sign::Use::Sign(crate::sign::Face::Entry))?;
    shell.flow = crate::anchorx::Flow::default();
    Ok((head, secret))
}

/// Queues right after recording. A failed queueing does not undo the recorded entry (the bytes are already in
/// the ledger); it only marks the queue step failed, and the person can queue again.
///
/// Sets the record flow's queue step; queueing itself is [`enqueue`].
pub(super) fn queue_it(shell: &mut Shell, id: &str) -> Enqueued {
    let (landed, n) = enqueue(shell, id);
    shell.flow.queue = if landed { crate::anchorx::Step::Done } else { crate::anchorx::Step::Failed };
    n
}

/// Queueing itself: write to disk, report each outcome, and decide whether to send or wait. Returns (queued or
/// already queued, what to do next). The record flow's steps are not set here: genesis and the root backfill
/// on home opening also use this path and are not records, so setting them would make the records page say
/// "queued" before any record was signed.
pub(super) fn enqueue(shell: &mut Shell, id: &str) -> (bool, Enqueued) {
    let Some(home) = shell.home.as_ref() else {
        return (false, Enqueued { queued: shell.queue.len(), next: Next::Held });
    };
    // The on-disk table is changed in only one place (`queue::amend`: read, change and write under one lock).
    // Writing back the shell's copy while the background removes entries would let two stale tables overwrite
    // each other, and the just-queued entry could vanish from both disk and shell. The returned table is the
    // on-disk state after writing.
    let at = now_secs();
    // A succession or a migration goes on every chain of the basis (law §5.7); every other entry on the anchoring
    // chain alone. Placed by the ledger on disk, which holds the entry just written.
    let alone = home.ledger().ok().and_then(|l| l.pile().ok()).map(|p| zikaron_seal::queue::places_of(&p.items)).and_then(|m| m.get(&id.to_ascii_lowercase()).copied()).is_some_and(|p| p.alone);
    let others: Vec<u64> = shell.basis_chains().into_iter().skip(1).map(|(c, _, _)| c).collect();
    let landed = match crate::queue::amend(home, |q| q.push_entry(id, alone, &others, at)) {
        Ok((said, q)) => {
            shell.queue = q;
            // Queued and already queued both complete this step. "Recorded as anchored" does not: queueing
            // again would only anchor the same entry twice, so the step fails and says so by name (a boolean
            // from `push` would quietly treat this as success).
            match said {
                crate::queue::Pushed::Queued | crate::queue::Pushed::InQueue => true,
                crate::queue::Pushed::Anchored => {
                    shell.faults.push(crate::fault::Fault::known(crate::fault::Known::AlreadyAnchored, id.to_string()));
                    false
                }
            }
        }
        Err(f) => {
            shell.faults.push(f);
            false
        }
    };
    // Send or wait is decided here by the "auto anchor" setting, since every queueing path goes through this
    // function. The result is a closed enum every path must pass on, so the compiler makes any new anchoring
    // path handle it.
    let next = if !landed {
        Next::Held
    } else if shell.settings.auto_anchor {
        Next::Send
    } else {
        Next::Wait
    };
    (landed, Enqueued { queued: shell.queue.len(), next })
}
