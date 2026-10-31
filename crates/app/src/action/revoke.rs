use super::*;

pub(super) fn revoke(shell: &mut Shell, grant: &str, case: &str) -> Result<(String, Enqueued), crate::fault::Fault> {
    let body = crate::grantx::revocation_body(grant, case)?;
    // The revoked grant must be a grant of this ledger: the writing rule every road asks
    // (`zikaron_glue::retraction::revocation::may_revoke`). The law reads a revocation pointing elsewhere as a valid entry with a
    // dangling reference, never what the person wants, so it is refused by name before anything reaches the chain.
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let queued: Vec<String> = shell.queue.items.iter().map(|q| q.id.clone()).collect();
    let rows = crate::ledgerx::table(home, None, &queued)?.rows;
    zikaron_glue::retraction::revocation::may_revoke(&crate::retractx::lines(&rows), grant).map_err(|why| match why {
        zikaron_glue::retraction::revocation::Invalid::NotInLedger => crate::fault::Fault::known(crate::fault::Known::SubjectMissing, grant.trim().to_string()),
        zikaron_glue::retraction::revocation::Invalid::NotAGrant => crate::fault::Fault::known(crate::fault::Known::SubjectMissing, crate::lang::filln(crate::lang::Key::Tail048, &[&(grant.trim()).to_string()])),
    })?;
    let (head, secret) = ready_to_append(shell)?;
    let sealed = match crate::entryx::seal(
        &secret,
        zikaron_glue::book::Kind::Revocation.as_str(),
        head.0 + 1,
        Some(&head.1),
        body,
    ) {
        Ok(x) => {
            shell.flow.sign = crate::anchorx::Step::Done;
            x
        }
        Err(f) => {
            shell.flow.sign = crate::anchorx::Step::Failed;
            return Err(f);
        }
    };
    let id = land_sealed(shell, sealed)?;
    let n = queue_it(shell, &id);
    // The grant's register row changes too; mark it stale so it is reread.
    shell.stale_grants();
    shell.stale_rows();
    Ok((id, n))
}

pub(super) fn read_story(shell: &mut Shell, grant: &str) -> Result<usize, crate::fault::Fault> {
    let home = shell.home.as_ref().ok_or_else(|| {
        crate::fault::Fault::known(crate::fault::Known::NoHome, String::new())
    })?;
    let s = crate::grantx::story(home, grant)?;
    let n = s.revocations.len();
    shell.story = Some((grant.trim().to_string(), s.grant, s.revocations));
    Ok(n)
}
