"""zikaron.kit/2 sections 6 and 7: the reading predicates.

Reachability and anchoring as read (s6), the grant check, the ledger link and
the chain check (s7).  The zikaron/2 audit is taken from the embedded core
(../impl2-py): the report, the ledger of both segments, the lineages and the
trimmed anchor records all come out of it and are never re-decided here.
"""

import json

import zk2audit
from zk2audit import NoLabel
from zkcanon import Fault, Obj
from zkk2doc import accept, byte_link

CHECK_TOKENS = ("BAD_SIG", "BROKEN_LEDGER", "NOT_IN_LEDGER", "UNANCHORED",
                "EXPIRED", "REVOKED")


def _plain(v):
    if isinstance(v, Obj):
        return dict((k, _plain(x)) for k, x in v.pairs)
    if isinstance(v, list):
        return [_plain(x) for x in v]
    return v


class View:
    """audit(I): the zikaron/2 report with the ledger of both segments."""
    __slots__ = ("root", "basis", "report", "label", "ledger", "have", "by_eid",
                 "counted", "lineage", "findings", "bounds", "unproven_reach",
                 "retired", "continued", "cont_eids")


def _reach(entry, by_eid, cont_eids):
    """s6.1: the entry_ids reachable from `entry` along prev through ledger
    entries, and from every ledger entry at seq 0 of the new segment whose
    continues.entry_id is the one the report carries (the selected genesis
    and any timely twin naming the same close); a member named continues on
    any other entry, an uncontinued root's genesis included, is data and no
    edge."""
    seen = set()
    stack = [entry]
    while stack:
        cur = stack.pop()
        if cur.eid in seen:
            continue
        seen.add(cur.eid)
        if cur.prev is not None:
            nxt = by_eid.get(cur.prev)
            if nxt is not None:
                stack.append(nxt)
        if cur.eid in cont_eids:
            c = cur.body.dict().get("continues")
            if isinstance(c, Obj):
                ce = c.dict().get("entry_id")
                if isinstance(ce, str):
                    nxt = by_eid.get(ce)
                    if nxt is not None:
                        stack.append(nxt)
    return seen


def load_view(raw, extra_pile=None):
    plain = _plain(zk2audit.load_input(raw))
    if extra_pile is not None:
        if not isinstance(plain, dict) or not isinstance(plain.get("pile"), list):
            raise NoLabel()
        plain = dict(plain)
        plain["pile"] = list(plain["pile"]) + ["0x" + extra_pile.hex()]
    try:
        raw2 = json.dumps(plain, ensure_ascii=True).encode("ascii")
    except (TypeError, ValueError, UnicodeEncodeError):
        raise NoLabel()
    res = zk2audit.audit_full(raw2)
    rd = res.report.dict()

    ledger = list(res.new.ledger)
    counted = list(res.new.counted)
    unproven = [a for a in res.new.anchors if a.verdict == "UNPROVEN"]
    lineage = set(res.new.lineage)
    findings = {}
    for f in rd["findings"]:
        fd = f.dict()
        findings.setdefault(fd["entry_id"], set()).add(fd["name"])
    if res.cont is not None:
        r1 = res.cont.report.dict()
        old_ids = set(row.dict()["entry_id"] for row in r1["anchored"]) | set(r1["unanchored"])
        ledger.extend(e for e in res.old_entries if e.eid in old_ids)
        for a in res.old_anchors:
            if a.sender in res.old_lineage:
                if a.verdict == "counted":
                    counted.append(a)
                elif a.verdict == "UNPROVEN":
                    unproven.append(a)
        lineage |= set(res.old_lineage)
        for f in r1["findings"]:
            fd = f.dict()
            findings.setdefault(fd["entry_id"], set()).add(fd["name"])

    v = View()
    v.root = res.root
    v.basis = res.basis
    v.report = res.report
    v.label = rd["label"]
    v.ledger = ledger
    v.by_eid = dict((e.eid, e) for e in ledger)
    v.have = frozenset(v.by_eid.keys())
    v.counted = counted
    v.lineage = lineage
    v.findings = findings
    v.retired = frozenset(row.dict()["entry_id"] for row in rd["retired"])
    v.continued = res.cont is not None
    if res.cont is not None:
        sid = res.cont.succession.eid
        v.cont_eids = frozenset(e.eid for e in res.new.ledger if e.seq == 0 and e.etype == "genesis"
                                and isinstance(e.body.dict().get("continues"), Obj)
                                and e.body.dict()["continues"].dict().get("entry_id") == sid)
    else:
        v.cont_eids = frozenset()

    bounds = {}
    cache = {}
    for a in counted:
        f = v.by_eid.get(a.hash)
        if f is None:
            continue
        r = cache.get(a.hash)
        if r is None:
            r = _reach(f, v.by_eid, v.cont_eids)
            cache[a.hash] = r
        for eid in r:
            prior = bounds.get(eid)
            if prior is None or a.blockTimestamp < prior:
                bounds[eid] = a.blockTimestamp
    v.bounds = bounds
    ureach = set()
    for a in unproven:
        f = v.by_eid.get(a.hash)
        if f is None:
            continue
        ureach |= _reach(f, v.by_eid, v.cont_eids)
    v.unproven_reach = frozenset(ureach)
    return v


def _covering(view):
    bd = view.basis.dict()
    chains = bd["chains"]
    if not chains:
        return False
    for c in chains:
        cd = c.dict()
        if not cd["registries"]:
            return False
        if not view.lineage <= set(cd["senders"]):
            return False
    return True


def grant_check(g, view, now):
    states = ["UNKNOWN"] * 6
    reasons = [None] * 6
    entry = None
    try:
        e = accept(g)
        if e.etype != "grant":
            states[0] = "FAIL"
            reasons[0] = "NOT_A_GRANT"
        else:
            states[0] = "PASS"
            entry = e
    except Fault as f:
        states[0] = "FAIL"
        reasons[0] = f.token

    if entry is not None:
        if view is None:
            states[1] = "UNKNOWN"
        elif view.label == "BROKEN_CHAIN":
            states[1] = "FAIL"
        else:
            states[1] = "PASS"
        c2_fail = states[1] == "FAIL"

        gate46 = False  # s7.2 check 3 leaving checks 4 and 6 UNKNOWN
        if view is None or c2_fail:
            states[2] = "UNKNOWN"
        elif entry.value.dict()["spec"] == "zikaron/1" and not view.continued:
            states[2] = "UNKNOWN"  # a zikaron/1 grant of a ledger that never moved (s9)
            gate46 = True
        elif entry.eid not in view.have:
            if entry.eid in view.retired:
                states[2] = "FAIL" if view.label == "COMPLETE" else "UNKNOWN"
            else:
                states[2] = "FAIL"  # EXCLUDED, or a zikaron/1 entry outside the old segment
            gate46 = True
        elif "AUTHORITY_MISMATCH" in view.findings.get(entry.eid, ()):
            states[2] = "UNKNOWN"
        else:
            states[2] = "PASS"

        if view is None or c2_fail or gate46:
            states[3] = "UNKNOWN"
        elif entry.eid in view.bounds:
            states[3] = "PASS"
        elif not _covering(view):
            states[3] = "UNKNOWN"
        elif entry.eid in view.unproven_reach:
            states[3] = "UNKNOWN"
        elif view.label == "COMPLETE":
            states[3] = "FAIL"
        else:
            states[3] = "UNKNOWN"

        bd = entry.body.dict()
        if "window" not in bd:
            states[4] = "PASS"
        elif now is None:
            states[4] = "UNKNOWN"
        else:
            wd = bd["window"].dict()
            states[4] = "FAIL" if (now < wd["from"] or now > wd["to"]) else "PASS"

        if view is None or c2_fail or gate46:
            states[5] = "UNKNOWN"
        else:
            revoked = False
            for x in view.ledger:
                if x.etype != "revocation" or x.body.dict().get("grant") != entry.eid:
                    continue
                if "AUTHORITY_MISMATCH" in view.findings.get(x.eid, ()):
                    continue
                revoked = True
                break
            if revoked:
                states[5] = "FAIL"
            elif view.label == "COMPLETE":
                states[5] = "PASS"
            else:
                states[5] = "UNKNOWN"

    if all(s == "PASS" for s in states):
        verdict = "GREEN"
    elif any(s == "FAIL" for s in states):
        verdict = "FAIL"
    else:
        verdict = "PARTIAL"
    checks = [Obj([("n", i + 1), ("token", CHECK_TOKENS[i]), ("state", states[i]), ("reason", reasons[i])])
              for i in range(6)]
    failed = [CHECK_TOKENS[i] for i in range(6) if states[i] == "FAIL"]
    result = Obj([("verdict", verdict), ("basis", view.basis if view is not None else None),
                  ("checks", checks), ("failed", failed)])
    return (result, entry)


def ledger_link(u, d, view_d):
    if not byte_link(u, d):
        return False
    if view_d is None:
        return None
    if view_d.root != u.body.dict()["grantee"]:
        return False
    return True


def chain_check(hops, now):
    if not hops:
        return Obj([("verdict", "FAIL"), ("hops", []), ("links", []), ("token", "CHAIN_EMPTY"),
                    ("failing", Obj([("kind", "empty"), ("index", 0)]))])
    results, entries, views = [], [], []
    for (g, view) in hops:
        r, e = grant_check(g, view, now)
        results.append(r)
        entries.append(e)
        views.append(view)
    links = []
    for k in range(1, len(hops)):
        u, d = entries[k - 1], entries[k]
        links.append(None if (u is None or d is None) else ledger_link(u, d, views[k]))
    failing = None
    token = None
    if entries[0] is not None and "upstream" in entries[0].body.dict():
        failing, token = ("incomplete", 0), "CHAIN_INCOMPLETE"
    else:
        for k in range(1, len(hops)):
            if links[k - 1] is False:
                failing, token = ("link", k), "CHAIN_LINK"
                break
        if failing is None:
            for k in range(len(hops)):
                if results[k].dict()["verdict"] == "FAIL":
                    failing, token = ("hop", k), None
                    break
    if failing is not None:
        verdict = "FAIL"
    elif all(r.dict()["verdict"] == "GREEN" for r in results) and all(x is True for x in links):
        verdict = "GREEN"
    else:
        verdict = "PARTIAL"
    return Obj([("verdict", verdict), ("hops", results), ("links", links), ("token", token),
                ("failing", None if failing is None else Obj([("kind", failing[0]), ("index", failing[1])]))])
