//! The reading predicates of `zikaron.kit/2`: reachability and anchoring as read (§6), the grant check (§7.1 to
//! §7.3), the ledger link (§7.4) and the chain check (§7.5). The `zikaron/2` audit is taken from the embedded
//! core ([`zikaron::v2::audit`]): the report, the ledger of both segments, the lineages and the trimmed anchor
//! records all come out of it and are never re-decided here.

use super::doc::{self, Accepted};
use super::tokens::{self as t2, Key};
use crate::tokens::{ChainToken, Check, CheckVerdict, FailKind, Reason, State};
use std::collections::{BTreeSet, HashMap, HashSet};
use zikaron::json::Value;
use zikaron::tokens::{FindingName, Verdict};
use zikaron::trace;
use zikaron::v2::audit::{self as a2, AnchorRec};
use zikaron::v2::tokens::{EntryType as V2Type, Label};

fn obj(members: Vec<(Key, Value)>) -> Value {
    Value::Obj(members.into_iter().map(|(k, v)| (k.as_str().to_string(), v)).collect())
}

fn s(x: &str) -> Value {
    Value::Str(x.to_string())
}

/// One ledger entry of either segment, with what the reading predicates read of it (§1 `audit(I)`).
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub seq: u64,
    pub prev: Option<String>,
    pub entry_type: String,
    pub body: Value,
}

/// `audit(I)` of §1: the `zikaron/2` report with the ledger of both segments, the counted and `UNPROVEN`
/// records of each segment under its own trim (§6.2), both lineages, the findings that name each entry, and
/// the bounds and `UNPROVEN` reach of §6.
pub struct View {
    pub root: String,
    pub basis: Value,
    pub label: Label,
    pub ledger: Vec<Row>,
    by_id: HashMap<String, usize>,
    pub lineage: BTreeSet<String>,
    findings: HashMap<String, BTreeSet<String>>,
    retired: HashSet<String>,
    pub continued: bool,
    bounds: HashMap<String, u64>,
    unproven_reach: HashSet<String>,
    /// The counted records of both segments under each segment's own trim (§6.2), for the readers that name
    /// the record behind a bound ([`View::first_anchor`]).
    counted: Vec<AnchorRec>,
    /// The new segment's geneses that carry the continuation's edge (§6.1).
    cont: HashSet<String>,
}

/// §6.1: the ids reachable from ledger entry `from` along `prev` through ledger entries, and from every ledger
/// entry at `seq` 0 of the new segment whose `continues.entry_id` is the one the report carries (`cont`)
/// through that id.
fn reach(from: usize, ledger: &[Row], by_id: &HashMap<String, usize>, cont: &HashSet<String>) -> HashSet<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut stack = vec![from];
    while let Some(i) = stack.pop() {
        let cur = &ledger[i];
        if !seen.insert(cur.id.clone()) {
            continue;
        }
        if let Some(n) = cur.prev.as_ref().and_then(|p| by_id.get(p)) {
            stack.push(*n);
        }
        if cont.contains(&cur.id) {
            if let Some(n) = cur.body.member("continues").and_then(|c| c.member("entry_id")).and_then(Value::as_str).and_then(|x| by_id.get(x)) {
                stack.push(*n);
            }
        }
    }
    seen
}

fn finding_ids(report: &Value, out: &mut HashMap<String, BTreeSet<String>>) {
    for f in report.member("findings").and_then(Value::as_arr).into_iter().flatten() {
        if let (Some(id), Some(name)) = (f.member("entry_id").and_then(Value::as_str), f.member("name").and_then(Value::as_str)) {
            out.entry(id.to_string()).or_default().insert(name.to_string());
        }
    }
}

/// The ids of a `zikaron/1` report's ledger entries: its `anchored` rows and its `unanchored` list.
fn v1_ledger_ids(report: &Value) -> HashSet<String> {
    let mut ids: HashSet<String> = HashSet::new();
    for r in report.member("anchored").and_then(Value::as_arr).into_iter().flatten() {
        if let Some(id) = r.member("entry_id").and_then(Value::as_str) {
            ids.insert(id.to_string());
        }
    }
    for x in report.member("unanchored").and_then(Value::as_arr).into_iter().flatten() {
        if let Some(id) = x.as_str() {
            ids.insert(id.to_string());
        }
    }
    ids
}

/// §1 `audit(I')`: `input` is a value the HARNESS2 reader read, `extra` the byte string §7.1 adds to its pile.
/// `None` is an invalid input (the core's `NO_LABEL`, or no pile to add to).
pub fn load_view(input: &Value, extra: Option<&[u8]>) -> Option<View> {
    let mut input = input.clone();
    if let Some(g) = extra {
        let Value::Obj(ms) = &mut input else { return None };
        let pile = ms.iter_mut().find(|(k, _)| k == "pile").map(|(_, v)| v)?;
        let Value::Arr(items) = pile else { return None };
        items.push(Value::Str(zikaron::hexfmt::encode(g)));
    }
    let res = a2::audit_full(&input)?;
    Some(view_of(&res))
}

/// The view of §1 `audit(I)` over an audit the caller already ran (the same reading [`load_view`] makes after
/// its own audit).
pub fn view_of(res: &a2::Outcome) -> View {
    let mut ledger: Vec<Row> = res
        .new
        .ledger
        .iter()
        .map(|e| Row { id: e.id_hex.clone(), seq: e.seq, prev: e.prev.clone(), entry_type: e.entry_type.clone(), body: e.body.clone() })
        .collect();
    let mut counted: Vec<&AnchorRec> = res.new.kept.iter().filter(|a| a.verdict == Verdict::Counted).collect();
    let mut unproven: Vec<&AnchorRec> = res.new.kept.iter().filter(|a| a.verdict == Verdict::Unproven).collect();
    let mut lineage = res.new.lineage.clone();
    let mut findings: HashMap<String, BTreeSet<String>> = HashMap::new();
    finding_ids(&res.report, &mut findings);
    let mut cont: HashSet<String> = HashSet::new();
    if let Some(c) = &res.continuation {
        let old_ids = v1_ledger_ids(&c.old.report);
        ledger.extend(c.old.entries.iter().filter(|e| old_ids.contains(&e.id_hex())).map(|e| Row {
            id: e.id_hex(),
            seq: e.seq,
            prev: e.prev.clone(),
            entry_type: e.entry_type.clone(),
            body: e.body.clone(),
        }));
        for a in &c.old.records {
            if c.old.lineage.contains(&a.sender) {
                match a.verdict {
                    Verdict::Counted => counted.push(a),
                    Verdict::Unproven => unproven.push(a),
                    Verdict::Void => {}
                }
            }
        }
        lineage.extend(c.old.lineage.iter().cloned());
        finding_ids(&c.old.report, &mut findings);
        let sid = c.succession.id_hex();
        cont = res
            .new
            .ledger
            .iter()
            .filter(|e| {
                e.seq == 0
                    && e.kind == V2Type::Genesis
                    && e.body.member("continues").filter(|x| x.is_obj()).and_then(|x| x.member("entry_id")).and_then(Value::as_str)
                        == Some(sid.as_str())
            })
            .map(|e| e.id_hex.clone())
            .collect();
    }
    let by_id: HashMap<String, usize> = ledger.iter().enumerate().map(|(i, r)| (r.id.clone(), i)).collect();
    let retired: HashSet<String> = res
        .report
        .member("retired")
        .and_then(Value::as_arr)
        .into_iter()
        .flatten()
        .filter_map(|r| r.member("entry_id").and_then(Value::as_str).map(str::to_string))
        .collect();

    // §6.2: the bound of each entry, the smallest time of a counted record of an entry it is reachable from.
    let mut bounds: HashMap<String, u64> = HashMap::new();
    let mut cache: HashMap<&str, HashSet<String>> = HashMap::new();
    for a in &counted {
        let Some(&f) = by_id.get(&a.hash) else { continue };
        let r = cache.entry(a.hash.as_str()).or_insert_with(|| reach(f, &ledger, &by_id, &cont));
        for id in r.iter() {
            let b = bounds.entry(id.clone()).or_insert(a.block_timestamp);
            *b = (*b).min(a.block_timestamp);
        }
    }
    let mut unproven_reach: HashSet<String> = HashSet::new();
    for a in &unproven {
        if let Some(&f) = by_id.get(&a.hash) {
            unproven_reach.extend(reach(f, &ledger, &by_id, &cont));
        }
    }
    let counted = counted.into_iter().cloned().collect();
    View {
        root: res.root.clone(),
        basis: res.basis.clone(),
        label: res.label,
        ledger,
        by_id,
        lineage,
        findings,
        retired,
        continued: res.continuation.is_some(),
        bounds,
        unproven_reach,
        counted,
        cont,
    }
}

impl View {
    /// §6.2: the bound of a ledger entry of either segment (the smallest time of a counted record of an entry it
    /// is reachable from); `None` where no counted record reaches it.
    pub fn bound(&self, id: &str) -> Option<u64> {
        self.bounds.get(id).copied()
    }

    /// The counted record that gives an entry its bound: among the records at that time of an entry it is
    /// reachable from, the one with the smallest `(chainId, blockNumber, tx)`.
    pub fn first_anchor(&self, id: &str) -> Option<&AnchorRec> {
        let t = self.bound(id)?;
        self.counted
            .iter()
            .filter(|a| a.block_timestamp == t)
            .filter(|a| {
                self.by_id
                    .get(&a.hash)
                    .is_some_and(|&f| reach(f, &self.ledger, &self.by_id, &self.cont).contains(id))
            })
            .min_by(|x, y| (x.chain_id, x.block_number, x.tx.as_bytes()).cmp(&(y.chain_id, y.block_number, y.tx.as_bytes())))
    }


    fn has(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    fn soft_authority(&self, id: &str) -> bool {
        self.findings.get(id).is_some_and(|n| n.contains(FindingName::AuthorityMismatch.as_str()))
    }

    /// Check 4's covering basis: `chains` non-empty, each with registries and `senders` holding every key of
    /// both lineages.
    fn covering(&self) -> bool {
        let Some(chains) = self.basis.member("chains").and_then(Value::as_arr) else { return false };
        !chains.is_empty()
            && chains.iter().all(|c| {
                let regs = c.member("registries").and_then(Value::as_arr);
                let senders: HashSet<&str> =
                    c.member("senders").and_then(Value::as_arr).into_iter().flatten().filter_map(Value::as_str).collect();
                regs.is_some_and(|r| !r.is_empty()) && self.lineage.iter().all(|k| senders.contains(k.as_str()))
            })
    }
}

/// The result of §7.2 with the entry check 1 accepted.
pub struct Checked {
    pub result: Value,
    pub entry: Option<Accepted>,
}

/// §7.2: the six checks over `g`, the issuer's `audit(I')` (or `None` for a `null` or invalid input), and
/// `now`; the §7.3 result.
pub fn grant_check(g: &[u8], view: Option<&View>, now: Option<u64>) -> Checked {
    trace::mark(t2::K4);
    let mut states = [State::Unknown; 6];
    let mut reasons: [Option<String>; 6] = Default::default();
    let mut entry: Option<Accepted> = None;
    match doc::accept(g) {
        Err(tok) => {
            states[0] = State::Fail;
            reasons[0] = Some(tok.as_str().to_string());
        }
        Ok(e) if !e.is_grant() => {
            states[0] = State::Fail;
            reasons[0] = Some(Reason::NotAGrant.as_str().to_string());
        }
        Ok(e) => {
            states[0] = State::Pass;
            entry = Some(e);
        }
    }
    if let Some(e) = &entry {
        let id = e.id_hex();
        states[1] = match view {
            None => State::Unknown,
            Some(v) if v.label == Label::BrokenChain => State::Fail,
            Some(_) => State::Pass,
        };
        let c2_fail = states[1] == State::Fail;
        let mut gate46 = false;
        states[2] = match view {
            None => State::Unknown,
            Some(_) if c2_fail => State::Unknown,
            Some(v) if e.is_v1() && !v.continued => {
                gate46 = true;
                State::Unknown
            }
            Some(v) if !v.has(&id) => {
                gate46 = true;
                if v.retired.contains(&id) && v.label != Label::Complete { State::Unknown } else { State::Fail }
            }
            Some(v) if v.soft_authority(&id) => State::Unknown,
            Some(_) => State::Pass,
        };
        states[3] = match view {
            None => State::Unknown,
            Some(_) if c2_fail || gate46 => State::Unknown,
            Some(v) if v.bounds.contains_key(&id) => State::Pass,
            Some(v) if !v.covering() => State::Unknown,
            Some(v) if v.unproven_reach.contains(&id) => State::Unknown,
            Some(v) if v.label == Label::Complete => State::Fail,
            Some(_) => State::Unknown,
        };
        states[4] = match e.body().member("window") {
            None => State::Pass,
            Some(_) if now.is_none() => State::Unknown,
            Some(w) => {
                let n = now.unwrap_or_default();
                let from = w.member("from").and_then(Value::as_int).unwrap_or_default();
                let to = w.member("to").and_then(Value::as_int).unwrap_or_default();
                if n < from || n > to { State::Fail } else { State::Pass }
            }
        };
        states[5] = match view {
            None => State::Unknown,
            Some(_) if c2_fail || gate46 => State::Unknown,
            Some(v) => {
                let revoked = v.ledger.iter().any(|x| {
                    x.entry_type == "revocation"
                        && x.body.member("grant").and_then(Value::as_str) == Some(id.as_str())
                        && !v.soft_authority(&x.id)
                });
                if revoked {
                    State::Fail
                } else if v.label == Label::Complete {
                    State::Pass
                } else {
                    State::Unknown
                }
            }
        };
    }
    let verdict = if states.iter().all(|x| *x == State::Pass) {
        CheckVerdict::Green
    } else if states.contains(&State::Fail) {
        CheckVerdict::Fail
    } else {
        CheckVerdict::Partial
    };
    let checks: Vec<Value> = Check::ALL
        .iter()
        .enumerate()
        .map(|(i, c)| {
            obj(vec![
                (Key::N, Value::Int(i as u64 + 1)),
                (Key::Token, s(c.as_str())),
                (Key::State, s(states[i].as_str())),
                (Key::Reason, reasons[i].as_deref().map(s).unwrap_or(Value::Null)),
            ])
        })
        .collect();
    let failed: Vec<Value> = Check::ALL.iter().enumerate().filter(|(i, _)| states[*i] == State::Fail).map(|(_, c)| s(c.as_str())).collect();
    let result = obj(vec![
        (Key::Verdict, s(verdict.as_str())),
        (Key::Basis, view.map(|v| v.basis.clone()).unwrap_or(Value::Null)),
        (Key::Checks, Value::Arr(checks)),
        (Key::Failed, Value::Arr(failed)),
    ]);
    Checked { result, entry }
}

/// §7.4: the ledger link between upstream `u` and downstream `d` read under `d`'s `audit(I_d)`; `None` is
/// unknown.
pub fn ledger_link(u: &Accepted, d: &Accepted, view_d: Option<&View>) -> Option<bool> {
    if !doc::byte_link(u, d) {
        return Some(false);
    }
    let v = view_d?;
    Some(u.body().member("grantee").and_then(Value::as_str) == Some(v.root.as_str()))
}

/// §7.5: the chain check over hops `(g_k, audit(I_k))` from the original author's grant on.
pub fn chain_check(hops: &[(Vec<u8>, Option<View>)], now: Option<u64>) -> Value {
    trace::mark(t2::K4);
    let failing_value = |kind: FailKind, index: usize| obj(vec![(Key::Kind, s(kind.as_str())), (Key::Index, Value::Int(index as u64))]);
    if hops.is_empty() {
        return obj(vec![
            (Key::Verdict, s(CheckVerdict::Fail.as_str())),
            (Key::Hops, Value::Arr(vec![])),
            (Key::Links, Value::Arr(vec![])),
            (Key::Token, s(ChainToken::Empty.as_str())),
            (Key::Failing, failing_value(FailKind::Empty, 0)),
        ]);
    }
    let checked: Vec<Checked> = hops.iter().map(|(g, v)| grant_check(g, v.as_ref(), now)).collect();
    let links: Vec<Option<bool>> = (1..hops.len())
        .map(|k| match (&checked[k - 1].entry, &checked[k].entry) {
            (Some(u), Some(d)) => ledger_link(u, d, hops[k].1.as_ref()),
            _ => None,
        })
        .collect();
    let verdict_of = |c: &Checked| c.result.member("verdict").and_then(Value::as_str).map(str::to_string);
    let mut failing: Option<(FailKind, usize, Option<ChainToken>)> = None;
    if checked[0].entry.as_ref().is_some_and(|e| e.body().member("upstream").is_some()) {
        failing = Some((FailKind::Incomplete, 0, Some(ChainToken::Incomplete)));
    } else if let Some(k) = links.iter().position(|l| *l == Some(false)) {
        failing = Some((FailKind::Link, k + 1, Some(ChainToken::Link)));
    } else if let Some(k) = checked.iter().position(|c| verdict_of(c).as_deref() == Some(CheckVerdict::Fail.as_str())) {
        failing = Some((FailKind::Hop, k, None));
    }
    let verdict = if failing.is_some() {
        CheckVerdict::Fail
    } else if checked.iter().all(|c| verdict_of(c).as_deref() == Some(CheckVerdict::Green.as_str())) && links.iter().all(|l| *l == Some(true)) {
        CheckVerdict::Green
    } else {
        CheckVerdict::Partial
    };
    obj(vec![
        (Key::Verdict, s(verdict.as_str())),
        (Key::Hops, Value::Arr(checked.iter().map(|c| c.result.clone()).collect())),
        (Key::Links, Value::Arr(links.iter().map(|l| l.map(Value::Bool).unwrap_or(Value::Null)).collect())),
        (Key::Token, failing.and_then(|f| f.2).map(|t| s(t.as_str())).unwrap_or(Value::Null)),
        (Key::Failing, failing.map(|f| failing_value(f.0, f.1)).unwrap_or(Value::Null)),
    ])
}
