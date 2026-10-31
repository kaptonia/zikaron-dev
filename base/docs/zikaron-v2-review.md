# `zikaron/2`: the review record

The record of the second wire law's drafting, its rounds, and its naming.
The law is `docs/zikaron-v2.md`; its base is the frozen `zikaron/1`
(`docs/zikaron-v1.md`, core `0xbecf…32fc`, named 2026-09-05), which this law
leaves untouched and invokes for a continued ledger's old segment (§12.6).

## Revision of 2026-10-27: retirement, migration, continuation, pruning

**Why the law moved.** The judge ruled (2026-10-24, 2026-10-27; the package
`zikaron2-修法包-2026-10-27`) that a key handed off must do no harm anywhere
once an audit holds a record of its handing off; that a ledger moves from
`zikaron/1` to `zikaron/2` in one step under the same key, keeping its root
and its history; that the rules for moving a key, moving law and adding a
chain are one family form, GALEED's 2026-10-23 ledger law being the model;
and that the law keeps only what the client consumes: adoption, the bare
anchor form, the unavailable set and proof-kit rows go, `retraction`, `for`,
`upstream`, `ledger` and the continuation come in. The plan's verification
draft (the 核验稿) found that GALEED's lineage rule, copied as written, would
have broken offline verification of any ledger that ever changed hands,
since ZIKARON's pile is separate from its anchor set; the judge ruled for
timeliness as the one test (ruling 2 of the 纪要), and every clause below
follows from it.

**What changed, section by section.** The preamble names eight entry types,
one anchor form and three audit inputs. §1 says what `blockTimestamp`
decides under §7.4. §5.2, §5.3 and §5.6 keep one domain, `zikaron/2`; §5.7
adds the seat's duties on handing off, adding a chain, moving law, and
anchoring nothing but its own ledger entries. §6 renumbers: `succession` is
§6.5 with `to` naming a fresh key, `migration` is §6.6, `annotation` §6.7,
`retraction` §6.8; `genesis` takes `continues`, `history` takes `for`,
`grant` takes `upstream` and `ledger`. §7.2 says a `RETIRED` entry satisfies
no link; §7.3 closes authority at a migration and reads a continued ledger
under its old root with the continuation's author as its seed; §7.4 defines
retirement, timeliness and the lineage over timely successions; §7.5 and
§7.6 follow. §8 has three inputs; §8.1 lists untimely entries of lineage
keys as `RETIRED` and discards records of retired keys; §8.2 closes the walk
at a migration; §8.4 and §8.5 read "at a record at which it has not
retired"; §8.6 is the report, fifteen contents, `RETIRED` at item 8,
`continues` at item 14, the label `UNPROVEN` in place of `UNAVAILABLE` and
decided over both reports of a continued ledger. §9.1 is one form; §9.2 and
§9.3 drop the evidence record and read retirement; §9.4's basis is `chains`
alone; §9.5 (time) reaches through `continues`; §9.6 (proof kits) is one
form, outside the kit law's documents. §10 drops the attestation relation.
§11 adds retraction, succession books, and the one order §7.4 makes. §12.3
is the continuation clause every successor law states; §12.4 reads
retirement; §12.5 is unnamed; §12.6 says how a `zikaron/1` ledger is
continued: the candidates, the cut, the two segments' inputs, the one
`zikaron/1` core that reads the old segment.

**Where the drafting departed from the judge's plan**, each a place the
plan's text could not be run as written and the judge is asked to confirm:

1. §12.6, the records of the closing succession. The plan divided the anchor
   set by time alone (records at or before the cut to the old segment, the
   rest to the new). A seat that anchors its closing succession on a second
   chain, or on a chain it adds, at a later block time would then put that
   record into the new segment, where the succession's bytes are not in the
   pile and the record is `MISSING` for good: every migration anchored on
   two chains at two times would read `GAPS`. The text now puts every record
   whose `hash` is the closing succession's `entry_id` into the old segment
   whatever its time, and keeps them out of the new. Inverted form: a record
   belongs to the segment whose law reads the bytes it anchors, the time
   rule deciding the rest; harmed without it, every seat with a basis of two
   chains.
2. §12.6, the old segment's byte strings: "every byte string passing
   `zikaron/1` §4.3 reachable along `prev`, through byte strings passing
   `zikaron/1` §4.3, from one of these that passes it" says what the plan's
   "reachable from one of these" left open for an anchored byte string that
   passes neither law.
3. §7.5 says a lineage key names a stranger "by a timely succession (§7.4)"
   where GALEED says "at any record at which it has not retired": in this
   law a succession enters the lineage by timeliness, which any record of
   any sender decides, and the GALEED phrase would have read as a sender
   test.
4. §6's gloss on arrays ("No row of this section names an array") and on the
   one value §12.6 matches in a `zikaron/1` entry; §7.2's `RETIRED` clause;
   §8.1's sentence that a malformed byte string's `entry_id` "answers §8.6
   item 15 as any byte string of the pile does"; §8.6 item 15 restated with
   the continued-ledger rule before the ordered list: wording the plan did
   not supply, rules it implied.
5. §9.6 keeps its mark [X] and says no document of `zikaron.kit/2` carries a
   kit, as the plan asked, in one sentence.
6. HARNESS2.md: the audit input holds `root`, `pile`, `anchors`, `basis`;
   `continues.report` is nested exactly as `zk1 audit` writes it over the
   old segment's inputs, its basis spelled with empty `bareTx` and
   `adoptionChains`; a `zk2 check` applies this law alone and names a
   `zikaron/1` entry `E_SPEC`, the dispatch by `spec` being the kit law's.

### Round 0: the checkpoint

The law was drafted from `zikaron-v1.md` by a script that quotes each base
passage once and replaces it (100 edits, every quoted passage found exactly
once), rewrapped at 76 columns; the forbidden words of the plan's self-check
(`adoption`, `attestation`, `bareTx`, `adoptionChains`, `unavailable`,
`evidence set`, `five inputs`, the old domain) occur nowhere but in §12.6's
naming of `zikaron/1`'s empty inputs and §8.6's reading of its
`UNAVAILABLE`.

The candidate core `zikaron-conformance/impl2-py/` is three files (`zk2.py`,
`zk2entry.py`, `zk2audit.py`) over the `zikaron/1` core's `zkcanon.py` and
`zkcrypto.py`, and over its `zkaudit.py` as a black box for the old segment,
which it feeds as a `HARNESS.md` input and reads back as a report; its
`NOTES.md` lists the readings taken. `criterion-digest2.sh` computes its
digest over the three files and the `zikaron/1` core digest, refusing any
other embedded core. `HARNESS2.md` is the `zk2` contract.

The corpus `zikaron-conformance/corpus2/` is generated by its own `gen.py`,
the `zikaron/1` generator carried over where the texts agree and the
continued segment predicted by that generator's predictor imported as a
tool: at seed 1, 3528 canon cases, 31 sign cases and 553 audit cases (205
`COMPLETE`, 146 `NO_LABEL`, 100 `BROKEN_CHAIN`, 85 `GAPS`, 17 `UNPROVEN`),
every closed vocabulary witnessed, the generator's hand labels and code
agreeing on every case, and the criterion agreeing with every prediction
(label and every count) through `compare2.py`, which takes the manifest as
the corpus and exits 1 on any divergence or disagreement. The new scenarios:
retirement at its own second and one later, on another chain, the smallest
time across chains, set by a stranger's, an `UNPROVEN` or a `VOID` record,
absent without a record; untimely entries of a retired key, anchored by
nobody, by the old key, by the successor; a late succession extending
nothing; a succession with no record of its own, timely through a later
entry's; a fork anchored by a third party before and after the retirement;
migrations at the last position, closing the walk, beside a succession, out
of office, by a stranger, across a gap, retiring their signer; adding a
chain; continuation clean, at the cut's own second, with the old key's
`zikaron/1` entries after the cut, forks anchored before and after the cut,
junk before the cut, the label taken from either segment, two candidates at
two cuts and at one cut in both id orders, a forged candidate anchored
first, a stranger's candidate, the root unchanged and the old root key
outside the new lineage, `continues` with a wrong root, a non-migration
kind, no record, an extra member, the cut across two chains and under one,
and the label rule over bytes of the other segment. Seeds 2 to 6 were
generated and compared the same way, each with zero divergences and zero
disagreements, every closed vocabulary witnessed at each seed. `bcov.py
core2` at seed 1 measures 867 branch arms over 7640 cases, 111 never taken:
fifteen are the `zk2` command line's misuse arms (wrong argument counts, an
unreadable file, a bad key), one is the equivocation scan's guard against a
byte string meeting itself, and 95 lie in the `zikaron/1` core's own files,
the arms of adoption, the bare anchor form, the unavailable set and the
evidence set, which §12.6's empty inputs never reach.

Court `da72da95` holds the checkpoint; the base trees came in at `24004dfc`.

### Round 1: seven seats, one fold

Seven seats read Court `da72da95`: a reader of this law (A), a reader of the
kit law (B), the corpora and comparators (D), the tooling and the digest
path (E), and three independent implementations of both laws from the texts
alone, in Rust, Node and Python. The three implementations measured the
committed seed-1 corpora and seeds 2 to 6 of both with the programs as first
written, zero divergences in every cell, then fuzzed the criterion as a
black box: Rust 20,460 `zikaron/2` invocations over 16,500 inputs and 11,000
kit inputs, Node 12,000 and 10,000, Python 10,500 and 10,500, with zero
disagreements, and Node's hand probes found the one divergence class of the
round, in the kit law (its record). The readers reported 17, 19, 26 and 14
items; the implementers 10, 7 and 8; the seats tagged ten of them
load-bearing, every one a place where the criterion had taken one of two
readings the text allowed and the independent programs had happened to take
the same.

**Folded into this law**, one pass, each sentence now stating the one
reading:

- §12.6, the old segment's byte strings: the first clause reads as the third
  did, "every byte string of the pile passing `zikaron/1` §4.3 that is
  reachable from `s` along `prev` through such byte strings"; a line's
  endpoint passes that law or is not on the line (A1, node 2, D6).
- §12.6, the old segment's records: a record belongs to the segment whose
  law reads the bytes it anchors, and the time rule places the rest. The old
  byte strings are fixed first (the succession's line, the bytes anchored at
  or before the cut, their `zikaron/1` lines); the old records are those at
  or before the cut and every record, whatever its time, whose `hash` is an
  old byte string passing `zikaron/1` §4.3; the new segment's records are
  the rest. The round-0 text applied this to the closing succession alone,
  and a seat that anchored its closed history on a chain it added, the duty
  §5.7 states, would have read `GAPS` for good (rust 6). This is the one
  fold of the round that changes an answer of the criterion core, on inputs
  the committed corpus did not hold; by the standard's §五 之一 7 this round is
  the previous round of the next.
- §7.4 and §12.6: every predicate of the new segment's audit, retirement and
  timeliness included, ranges over the new segment's inputs alone; §7.4 says
  so and §12.6 says it once (A3, rust 2, py 1, node 4, D1). The consequence
  the seats asked the judge to confirm stands written: a `zikaron/2`
  succession or a stranger's record anchored at or before the cut retires
  nobody in the new segment.
- §8.6 item 15 rule 2 now reads the pile of the segment the report reads,
  and the clause that named the whole pile is gone: under the old-records
  rule above, no record of the new segment names bytes the new segment's
  pile lacks while the whole pile holds them, so the clause had no case left
  (A2 asked which segment's records it meant; neither answer has an instance
  now). `UNAVAILABLE` of the old report still reads as `UNPROVEN` in the
  label order.
- §5.7: a seat that adds a chain anchors on it first the closing succession
  of a continued `zikaron/1` ledger, then every succession and migration in
  ledger order, each at a later block time than the last (A4); a seat whose
  ledger continues a `zikaron/1` ledger anchored every `zikaron/1` entry
  before every record of the closing succession and anchors its genesis on
  each chain only after the earliest record there of that succession, and
  whoever first anchors that succession sets the cut (A5); the last sentence
  binds the key that signed the closing succession, by a record at which it
  has not retired, for a `zikaron/1` byte string that is no byte string of
  the old segment (A11, rust 6).
- §7.3, §7.4, §8.2, §8.3: `auth(0)` is the root or, for a continued ledger,
  the key §7.3's last paragraph names; the walk's `auth` starts at
  `auth(0)`, `ROOT_MISMATCH` tests against it, the lineage is seeded with it
  in the root's place, and §8.3's witnesses are ledger entries (A8, A13, py
  3).
- §7.4: the earliest record of a key's first anchored succession or
  migration makes that succession timely, and a second succession of the key
  that no record bounds by that time is not (A10).
- §7.5: an imported ledger doubles `seq` 0 wherever the imported genesis is
  timely (A13).
- §1, §7.4, §7.6, §9.2: §7.4 and §12.6 are the two places the grammar orders
  records by time and sets records of two chains side by side (A9, py 5).
- §8.1: a `RETIRED` entry enters no walk, no `have` and no finding, and a
  counted record of its hash by a lineage key at which that key has not
  retired stands in `MISSING` (A13; the corpus already said so).
- §8.4, §8.5, §8.6 item 8, §12.6: "at or before" wherever a retirement or
  the cut is the bound, as §7.4's "not later than" (A12).
- §9.5: an anchor bounds the continued ledger through a genesis that names
  the closing succession in `continues` and is reachable along `prev` (A14).
- §12.6: the first sentence says what `zikaron/1` permits and what this law
  reads into it (A6, rust 5, py 4); who can be the continuation's `author`
  is stated as a consequence of the selection and not as a bound on
  candidates (A7, py 4); a ledger continues a `zikaron/1` ledger only under
  an anchor set holding a record of its closing succession, and offline it
  is an uncontinued root (A15, stated, the alternative left to the judge);
  the empty adoption evidence set makes `zikaron/1` §9.5 list every element
  of every ledger adoption of the old segment in `ADOPTION_UNPROVEN`,
  informational (rust 9, py 6, node 3).

**Not folded, with the reason**: the alternative A15 names (an offline
continuation through the last in-office key's closing succession) widens the
selection rule and is the judge's to want; D23's whole-report prediction in
the corpus would make the generator a fourth implementation of the report,
and the gate is the three independent ones (the manifest now says what its
predictions are); D3's per-clause witness table remains the seats' mutation
work, the manifest publishing the vocabulary residue and the comparators the
counts.

**The corpus and the tooling.** corpus2 gains fifty audit scenarios the
seats asked for: the old records rule on both sides (a late counted and a
late `VOID` record of an old entry, a late record of an unseen hash), every
conjunct of the candidate definition falsified alone (`to` another key, a
history named, a byte string failing `zikaron/1`, the named succession not
held, a stranger's `UNPROVEN` record making the candidate, the cut from a
`VOID` record), the old root readmitted and opening a genesis
(`ROOT_MISMATCH` against `auth(0)`), a branch entering the old segment
through its anchored successor, a line stopping before junk and before a
`zikaron/1`-spec near-entry, the old segment's `SEQ_GAP`, `ROOT_MISMATCH`,
body failure, unknown type and adoption, `adoption` as an unknown type of
this law, a migration out of office mid-walk, an `UNPROVEN` record over a
retired twin's bytes, a retired key's late `UNPROVEN` and `VOID` records, a
string `blockTimestamp`, a retired twin reached through a stranger's entry
anchored in time and not through a malformed bridge; the `for` object's
three remaining sides in canon; sign cases with no domain argument, a bare
key and an `0X` key; the two-candidate case drawn so that the cut alone
decides at every seed; and eleven harness-misuse cases that both programs
must refuse. The notes carry this law's item numbers; the manifest's
coverage keys are §8.6's and it publishes `unwitnessed` and `undecided`.
`compare2.py` requires the generator's count keys exactly, checks the
manifest's counts against its cases and every named file, compares strictly
typed, passes no domain where the meta has none, runs misuse cases, runs the
criterion with `-B`, and takes its output path from `ZK2_OUT`.
`criterion-digest2.sh` reads the naming as a backticked digest wherever the
line wraps; `criterion-digest-kit2.sh` refuses any `zikaron/2` core the kit
law does not name, so it prints nothing until that naming. HARNESS2.md
states the ASCII condition on a sign domain as its own rule.
BOUNDARY-AUDIT.md gains the `core2` and `kit2` sections. Seed 1: canon 3531,
sign 34, audit 603, misuse eleven; seeds 2 to 6 zero divergences and zero
disagreements; `bcov.py core2` measures 878 arms over 7699 cases, 100 never
taken: fourteen are the command line's misuse and tracing arms, one the
equivocation scan's guard against a byte string meeting itself, and 85 lie
in the `zikaron/1` core's files, classified in BOUNDARY-AUDIT.md
(unreachable by §12.6's empty inputs, decided first by this core, or the
`while True` loops).

The fold is the commit after `da72da95` on the revision branch; the next
round's section names it.

### Round 2: seven seats, one fold

The seven seats read Court `c6c84901`. The three implementations first
measured the round-1 programs unchanged on the round-1 corpora: at every
seed, six corpus2 cases and twelve kit cases diverged, every one on a clause
round 1 folded (the old-records rule; the kit law's unreadable file,
`contents` clauses, `continues` edge and check 3), and nothing else. Brought
to the folded texts from the texts alone, the three programs measured zero
divergences and zero disagreements at seeds 1 to 6 for both laws, then
fuzzed the criterion as a black box, Rust 31,720 invocations, Node 26,538
and Python 25,500, with zero disagreements. The readers reported 16, 10, 13
and 9 items and the implementers 5, 5 and 6; of the sixty-four, A9, the kit
`contents` purpose clause and the kit §6.1 edge change answers and were
folded as such, five were tagged load-bearing by their seats as text that
reads two ways where the programs agreed, and the rest are text, corpus and
tooling.

**Folded into this law**, one pass:

- §12.6, the candidate: a key whose handing off under `zikaron/1` a record
  earlier than the candidate's cut anchors closes nothing (A9). A stolen key
  that handed its `zikaron/1` seat on could otherwise close the ledger first
  and seed the new lineage for good, which is the judge's ruling on
  handed-off keys not reaching the selection rule; a record in the cut's own
  second is not earlier, as §7.4 reads a key's own retirement. The sentence
  on who can be the continuation's `author` follows. This fold changes the
  criterion's answers on inputs the committed corpus did not hold; round 2
  is the previous round of round 3.
- §12.6, the summary sentences restate the definitions: a record at or
  before the cut is an old record, and so is every record of an old byte
  string passing `zikaron/1` §4.3 whatever its time, the time rule placing
  the rest (A4, rust 4, node 2, py 6); an old byte string that fails
  `zikaron/1` §4.3, one passing neither law or passing this law that some
  record at or before the cut anchors, is of both segments, and junk no
  record anchors at or before the cut is of the new segment alone (A3, rust
  2, node 1, py 5); the genesis is anchored on each chain after the earliest
  record there of the closing succession (rust 3).
- §7.3, §9.4: `auth(0)` wherever position 0 or the lineage seed was still
  called the root (A1); §1, §7.4, §11: §7.4 and §12.6 are the two places
  records are ordered by time, §12.6 picking a continuation by its earliest
  record and dividing the inputs at its cut (A5).
- §5.7: the add-chain duty names the continued ledger's successions and
  states what a record of the closing succession by a key outside the
  `zikaron/1` lineage produces (A7); the continued seat anchored every
  `zikaron/1` entry before it first anchored the closing succession, a later
  record of an old byte string being an old record (A6, rust 3); the last
  sentence binds a counted record and an old byte string passing `zikaron/1`
  §4.3 (A8).
- §8.6 item 14 and HARNESS2.md say "old segment" (A10); item 15's rule 2 is
  indented as its siblings (A2).

**Not folded, with the reason**: A's alternative to the offline sentence and
D23 remain as round 1 left them; the whole-report prediction is now partly
met by `predicted_old` (below).

**The corpus and the tooling.** `compare2.py` passed a misuse case's command
word as a directory path, so nine of the eleven round-1 misuse cases
measured an unknown command and nothing else (D1); it now rewrites only a
later token that names an existing corpus path, compares misuse predictions
strictly, requires each category's key set and its note or meta,
cross-checks the sign meta against the manifest, walks the whole corpus tree
for files no case names, compares `predicted_old`, the author's counts for
the nested `zikaron/1` report, and prints the manifest's sha256 it read (D2
to D7); `bcov.py core2` drives the manifest's vectors as the comparator
does, the misuse cases and the metas' domains included (E4). corpus2 gains
the stolen handed-off key closing first with the handover unanchored,
anchored earlier and anchored in the same second; a `zikaron/2` succession
anchored at the cut's second alone, at the cut and later, and by a stranger
at the cut, and a stranger anchoring the new succession before the cut (A11,
D9); a genesis anchored at the cut and later, and junk before and after
(A12, D10); the label pairs old `BROKEN_CHAIN` with new `GAPS`, old `GAPS`
with new `UNPROVEN`, old `UNAVAILABLE` with new `GAPS` (A13); a candidate
failing §4.3, an annotation at seq 1 carrying `continues`, a `zikaron/1`
genesis carrying it, and a stranger's closing succession at seq 1 (A14,
D10); one old-segment byte string per `zikaron/1` §4.3 token of steps 5 to
13 and per body row (E1); a sign case under the empty domain and nine misuse
cases (A16, E4); the notes A15 named. The corpus README names
`zikaron-v1.md` as a source and says what is published toward §12.1's
precondition; BOUNDARY-AUDIT.md's classes read as measured (E2, E3, E8, E9).
Seed 1: canon 3531, sign 35, audit 675, misuse nineteen, manifest sha256
`0xb777d4bc45972a5e33ea04eb0fe35c2a875ade2065293d8d3306af6bc5a0e4f2`; seeds
2 to 6 zero divergences and zero disagreements; `bcov.py core2` measures 891
arms over 7791 cases, 75 never taken: the `__main__` guard and the
equivocation scan's self-meeting guard in `impl2-py`, and 73 in the
`zikaron/1` core's files, classified in BOUNDARY-AUDIT.md.

The fold is the commit after `c6c84901` on the revision branch; the next
round's section names it.

### Round 3: seven seats, one fold

The seven seats read Court `7074486a`. The three implementations first
measured the round-2 programs unchanged: at every seed four corpus2 cases
and eight kit cases (nine at seed 2) diverged, every one on the three
clauses round 2 folded as answer-changing, and nothing else. Brought to the
folded texts, the three measured zero divergences and zero disagreements at
seeds 1 to 6 for both laws and fuzzed the criterion as a black box, Rust
25,240 invocations, Node 25,506 and Python 29,500, with zero disagreements.
The readers reported 13, 7, 11 and 9 items and the implementers 6, 5 and 6,
all tagged text; one of them, A1, changes an answer and was folded as such.

**Folded into this law**, one pass:

- §12.6, the old records: a late record is an old record only where its
  `hash` is an **old ledger entry**, a `zikaron/1` ledger entry of the old
  byte strings, that law's lineage being a function of the byte strings
  alone (A1). Round 2's rule reached every old byte string passing
  `zikaron/1` §4.3, so a key of the `zikaron/1` lineage that had handed off,
  or the continuation's `author` once retired under this law, could
  re-anchor an `EXCLUDED` old byte string at any later time and make the
  ledger read `GAPS` for good, the old law knowing no retirement; every
  other late record now meets this law's §8.1 trim. §8.6 item 15 rule 2
  reads the whole pile again, since a late `UNPROVEN` record of excluded old
  bytes is a new record over bytes the new segment's pile does not hold.
  This fold changes the criterion's answers on inputs the committed corpus
  did not hold; round 3 is the previous round of round 4.
- §12.6 defines a key's **handing off under `zikaron/1`** once, a record on
  any chain whatever its `sender` and `verdict` anchoring a `zikaron/1`
  succession by that key to another key, a succession to itself handing
  nothing off, and uses it in the conjunct, the gloss and the sentence on
  the continuation's `author` (A3, rust 1, py 3, node 2, D2, D3); the "two
  keys" clause states the fault by the old segment's membership (A7); a
  ledger whose seat returned to a key after its handing off was anchored has
  no key that can close it, and hands the seat first to a key that never
  held it (A2, rust 2, py 5, node 3, the inverted form left to the judge).
- §5.7: the add-chain duty names this law's successions and migrations, and
  says what a record of the closing succession by a key outside the
  `zikaron/1` lineage is, a record of the cut all the same (A10, rust 3, py
  4, node 4); the continued seat's duty states the reading it buys and its
  closing key (A11, A2); the seat anchors a ledger entry of either segment's
  audit (A12).
- §7.4: the earliest record makes "that entry" timely, a second succession
  being one from which no record at or before that time reaches it along
  `prev` (A13); §1, §7.4, §7.6, §9.2 and §11 describe §12.6's use of time as
  comparing records with each candidate's cut (A8); §12.6's scope sentence
  names `continues` as the one member the old segment reaches (A9).
- §12.1 names the instrument the boundary list is published as: the
  manifest's residue of the closed vocabularies and the branch-arm classes
  of the boundary audit, under every seed (E4).

**Not folded, with the reason**: A2's inverted form (a handing off counts
only where no later succession on `s`'s line names the key back) changes
answers and is the judge's; D11's predictor reading check 3 by lists is an
equivalence the kit NOTES now state; D5's expected digest is printed and
named here, not yet enforced by the comparator.

**The corpus and the tooling.** corpus2 gains the handed-off root
re-anchoring excluded old bytes, the retired continuation author doing the
same, the key in office's late `UNPROVEN` and counted records of such bytes
(A1); the handback that closes nothing and the same with the handover
unanchored, a succession to itself (A2, A3); the handing off recorded by a
stranger, `UNPROVEN`, `VOID` and on another chain (A5, D3); the
two-candidate cases rebuilt on one key closing twice at one cut in both id
orders and at two cuts, and on two forked successors, the round-2 cases
renamed for the clause they witness (A4, A6, D1, rust 6); the `zikaron/1`
body rows on both sides in the old segment (E1); the token cases' notes
derived from the token each case yields and the recovery case drawn until it
fails recovery (D9); two sign cases, a re-canonicalized spelling and a
top-level `sig`, and three misuse cases (E6). `compare2.py` requires
`predicted_old`'s keys exactly, relates the sign meta's input to the case,
refuses paths that leave the corpus or cross a symbolic link, reports
symbolic links, and prints a digest over every byte it read (D4 to D7);
`compare-kit2.py` does the same with per-category key sets and the argument
vector as the one source (D6, D7). BOUNDARY-AUDIT.md's classes read as
measured at seeds 1 to 6 (E1 to E3). Seed 1: canon 3531, sign 37, audit 739,
misuse 22, manifest sha256
`0x20337f38d5152e07e3a5b57ba639ac3168fb35dd1fe04805e43fd4556891311a`, bytes
read `0xb7fa44082e9a70c5d93679c7b910fd7faa5f39f2d35339a47e516935b4a2e9fb`;
seeds 2 to 6 zero divergences and zero disagreements; `bcov.py core2`
measures 891 arms over 7860 cases, 62 never taken: the `__main__` guard and
the equivocation scan's self-meeting guard in `impl2-py`, and 60 in the
`zikaron/1` core's files, classified in BOUNDARY-AUDIT.md.

The fold is the commit after `7074486a` on the revision branch; the next
round's section names it.

### Round 4: seven seats, one fold

The seven seats read Court `1e5878cc`. The three implementations first
measured the round-3 programs unchanged: at every seed eight corpus2 cases
(`a650` to `a657`) diverged, every one on the clause round 3 folded as
answer-changing, the old ledger entry rule with §8.6 item 15 rule 2 over the
whole pile, and no kit case diverged. Brought to the folded texts, the three
measured zero divergences and zero disagreements at seeds 1 to 6 for both
laws and fuzzed the criterion as a black box, Rust 25,725 invocations, Node
25,511 and Python 30,500, with zero disagreements. The readers reported 9,
7, 12 and 7 items and the implementers 5, 4 and 6; every item of this law is
tagged text, and none changes an answer of this law, so round 5 is this
law's closing measurement with the round-4 programs unchanged. The kit law's
reader reported one load-bearing item, folded in that law's record.

**Folded into this law**, one pass:

- §12.6 defines a candidate's **old ledger** once, the ledger `zikaron/1`
  §8.1 draws under `r` from the candidate's old byte strings, a function of
  those bytes alone; the conjunct and the old-records clause read from it,
  and every other record, being later than the cut, is a record of the new
  segment under this law's §8.1 trim (rust 1, node 1, py 6, py 3). The
  continuation's genesis, failing `zikaron/1` §4.3, is of the old segment as
  well where a record at or before the cut anchors it, and an entry of this
  law so anchored is a byte string of both segments (A6). A late
  re-anchoring counts only as that segment's `zikaron/1` trim keeps it, so a
  seat re-anchors old ledger entries from a key of the `zikaron/1` lineage
  (rust 3). The offline sentence has the verifier scan a basis that reaches
  the record (§9.4) (A7).
- §5.7: the last sentence names the set §12.6 defines, "no old ledger entry"
  (A1, py 1); the continued seat's "so that" clause is stated relative to
  the reader's inputs, the reader's anchor set or a pile reaching the entry
  from the closing succession or from a byte string anchored at or before
  the cut, an entry off that line falling to the new segment as `MALFORMED`
  with its record where §8.1 and §8.5 place it (A2, rust 2, node 2, py 2).
- §7.4's gloss on a second succession quotes the definition (A3); §7.6 and
  §11 point to §12.6 for the cut (A8); §8.5's forward list names the old
  byte strings the nested report lists (A5); §8.6 item 15 rule 2's
  parenthesis adds bytes of the old segment alone (node 4).

**Not folded, with the reason**: A4, rule 2 split across the segments (the
`UNPROVEN` step decided once over both reports' rows, the whole pile and
each segment's counted records), changes answers and is the judge's, as the
seat itself recommends; A2's inverted form of the handback stays the
judge's; D12, rust 4 and node 3 asked that the kit's §6.1 name the selected
genesis, and the kit record says why the fold took the other direction.

**The corpus and the tooling.** corpus2 gains one case per operand of the
old ledger's definition where it alone decides: the old lineage over the old
byte strings alone, an old ledger entry off the closing line re-anchored
late, the old lineage seeded by the root, and an `UNPROVEN` record of an
entry of both segments (D1); two continued inputs whose basis has two
`chains` objects of one `chainId`, adjacent and with a gap (E2); the five
optional `zikaron/1` body rows present and out of form (E1); a sign over
`{}` and seven misuse cases, the key at n + 1, 2^256 − 1 and sixty-five
digits, `sign` alone and a directory for `check`, `sign` and `audit` (E6);
the notes of `a476`/`a477`, `a484` to `a489`, `a511`/`a517`/`a519`/`a521`
and `a575` read as the cases do (A9, D10). `compare2.py` predicts the
selected continuation's `entry_id` and cut (D3), refuses a bytes-read digest
other than `ZK2_EXPECT` where set (D5), recomputes the manifest's coverage
tallies from the criterion's outputs (D6), relates the hand label and the
`disagreement` flag to the prediction (D7). BOUNDARY-AUDIT.md's classes read
as measured (E1 to E3), the corpus2 README's sign line and the kit README's
snippet as the trees are (E4, D9, E7). Seed 1: canon 3531, sign 38, audit
761, misuse 29, manifest sha256
`0x8ef24c5f7dbc96894892336e917affcb9d3bee11bfba5eb0a77fd33d814dce2e`, bytes
read `0x8f753fe309e99aa5922825e5c9a5e4889ae81828d9f6c883f376b9c6ff6d24e0`;
seeds 2 to 6 zero divergences and zero disagreements; `bcov.py core2`
measures 892 arms over 7890 cases, 59 never taken: the `__main__` guard and
the equivocation scan's self-meeting guard in `impl2-py`, and 57 in the
`zikaron/1` core's files, `zkaudit.py` :180 and :182 and `zkentry.py` :74
being taken from this round, the rest classified in BOUNDARY-AUDIT.md.

The bytes-read digests of the corpus2 self-comparisons at seeds 2 to 6, for
`ZK2_EXPECT`:
`0xf7a964cdb649cb0f049853ab4a048583fcf22154fcdd8dabf14594f8047238d4`,
`0x6765c61bee0963e2b3200e97d9c1b74a9e5bb95acbc63b1af58be3d1f1b51a70`,
`0x5578e5228acd61f6ba8c0693d8f6fcb4e9529175fa961ec071db707290bbb3f7`,
`0x5613451a8e5f743389f58bb5e738abc8ab17bb8175ee09a385ee2e3fea6bd23f`,
`0xc7a2ff3455bbc3099229ee6d97b2e6022f8318ad699bdd52392778dac6766e55`.

The fold is the commit after `1e5878cc` on the revision branch; the next
round's section names it.

### Round 5: seven seats, one fold, the closing measurement

The seven seats read Court `8908ab2e`. The three implementations first
measured the round-4 programs unchanged: for this law, zero divergences and
zero disagreements at seeds 1 to 6 from all three, which is this law's
closing measurement under the standard; for the kit law, Rust and Python
zero, and Node two cases at every seed (`c181`, `c182`) on §6.1 as round 4
folded it, zero once brought to the text. The three fuzzed the criterion as
a black box, Rust 27,091 invocations, Node 29,513 and Python 27,807, with
zero disagreements. The readers reported 7, 10, 8 and 7 items and the
implementers 4, 5 and 4, every one tagged text; none changes an answer of
either law. The fold below is text and corpus cases only, so by standard 之一
7 the three round-5 programs, unchanged, were re-measured on the folded
corpora at seeds 1 to 6: zero divergences and zero disagreements for all
three, under both comparators, at every seed (the orchestrator's run over
each seat's `run.sh` command lines, 36 comparisons).

**Folded into this law**, one pass:

- §12.6: the old segment is defined for a candidate, the continuation among
  them, and the gloss on who may be a candidate's `author` names the
  `zikaron/1` lineage of that candidate's old ledger (A3); candidates naming
  one succession share its `author` and its cut, so the choice among them
  reaches no output and the selection decides which closing succession, cut
  and seed the audit reads (node 4); the old-records gloss is a sentence
  with finite verbs: a late record of the closing succession or of an old
  ledger entry anchors it into the old segment, where it counts only as
  `zikaron/1` §8.1 keeps it, so a seat that wants it counted there anchors
  from a key of the `zikaron/1` lineage, while a record of the closing
  succession from any key counts toward the cut (rust 2, A2).
- §5.7: the add-chain duty names this law's successions and migrations, and
  the key an old ledger entry re-anchored on the added chain is sent from
  (A2); the continued seat's clause reads "a record of it not later than the
  cut", reaches along `prev` through byte strings passing `zikaron/1` §4.3
  from the closing succession or from such a byte string anchored at or
  before the cut, and "one that neither reaches" falls to the new segment
  (A1, py 3).
- §8.5's forward list names the nested report's `EXCLUDED` list (rust 3);
  §8.6 item 15 rule 2 reads "bytes only the old segment holds" and "a record
  of the segment this law reads" (A4, D7).

**Not folded, with the reason**: A4's inverted form of rule 2 stays the
judge's, as in round 4; py 2 (kit §6.2: an old record anchoring a ledger
entry of the new segment that a record at or before the cut anchors, where
anchoring by segment would change answers) is the judge's, the text reading
one way.

**The corpus and the tooling.** corpus2 gains the bridge pair, a `zikaron/2`
annotation anchored before the cut on an off-line `zikaron/1` `prev`, beside
its `zikaron/1` twin (A5); the candidate-lineage pair, the root's
`zikaron/1` succession naming the closing key held off the line, unanchored
and anchored before the cut (A6); the `UNPROVEN` step and timeliness over
the new segment's records alone, an old counted record of bytes nobody holds
and an old record of an annotation after a handing on (D1); `canon` with no
argument (E6); the `zikaron/1` row cases' notes name the row (A7).
`compare2.py` folds the manifest's case list into the digest `ZK2_EXPECT`
pins (D3), recomputes every coverage key and derives `unwitnessed` from a
`vocabularies` table the manifest now publishes (D4), and requires
`predicted_continues` to be exactly `entry_id` and `cut` (D5). Round 4's
digest lists in both records had seeds 2, 4 and 5 of the two laws exchanged
and now read as the comparators print them (B9, rust 1, node 1, py 1);
BOUNDARY-AUDIT.md's caption, seed sentence and kit2 paragraph read as
measured (E1, E2); the READMEs name `ZK2_EXPECT`, `predicted_continues` and
the empty-object sign case (E5, D8), and the kit README's snippet is
indented four (E3, D6). Seed 1: canon 3531, sign 38, audit 771, misuse 30,
manifest sha256
`0xe796555343176464f6725b43e8b13bdacc61294b116dfb6efd901a0606e3bdb5`, bytes
read `0x660b2ae04a5b56b5c5481f6feeb6717843e51a99b99209839746bfd3407d6217`;
seeds 2 to 6 zero divergences and zero disagreements, bytes read for
`ZK2_EXPECT` as `compare2.py` prints them, seeds 2 to 6 in order,
`0xf4cd2fa6c8f01324abf4fdace3a9b48c01935f5da3e7017477d97fdcc880d484`,
`0x6d74aeeb4800c211eca74fa354f1c6a770da8b8150f8b64e56ac047136357f09`,
`0x82a9e333da36616b4d5dff5f17ca2f858307c4663234cd904595ce7b30885b25`,
`0xe79f3b514457996bbcf3e1f6930a24de6f85002d44c840eded03a6dd26ae0e36`,
`0x92d15097531694e5613354600c41793f59e687e2ae71ea9774bb350cde14ea07`;
`bcov.py core2` measures 892 arms over 7901 cases, 59 never taken, the
round-4 set unchanged: the `__main__` guard and the equivocation scan's
self-meeting guard in `impl2-py`, and 57 in the `zikaron/1` core's files,
classified in BOUNDARY-AUDIT.md.

The fold is the commit after `8908ab2e` on the revision branch; round 6 names
this law once its reader has re-read the folded sentences (standard 之三 2).

### Round 6: seven seats, the residue, and the re-reading before naming

The seven seats read Court `d1cfb609`. The three implementations first
measured the round-5 programs unchanged: zero divergences and zero
disagreements at seeds 1 to 6 under both comparators from all three, which
confirms this law's closing measurement and is the kit law's. Rust changed
one thing afterwards, outside both laws: its file reader had refused every
path that is not a regular file, where HARNESS2 reads any path that opens
and reads in full (a character device among them); Node and Python changed
nothing. The three fuzzed the criterion as a black box, Rust 35,624
invocations, Node 27,500 and Python 33,000, with zero disagreements beyond
Rust's harness class, zero after its change. The readers reported 8, 6, 3
and 5 items and the implementers 4, 3 and 3, every one tagged text, none
changing an answer of either law. This law's reader re-read every sentence
round 5 folded, found one reading in each, and said the law may be named at
`d1cfb609` as it stands. The fold below is text, corpus and tooling only; by
standard 之一 7 the three round-6 programs, unchanged after it, were
re-measured on the folded corpora at seeds 1 to 6: zero divergences and zero
disagreements for all three under both comparators at every seed (36
comparisons over each seat's `run.sh` command lines).

**Folded into this law**, one pass:

- §5.7, the add-chain duty of a continued seat, states the order a reader of
  that chain alone needs: this law's successions and migrations in ledger
  order, before them the closing succession, and before that, from a key of
  the `zikaron/1` lineage, every old ledger entry off the closing
  succession's line the seat wants that reader to read, since a later record
  of such an entry is, for that reader, a record of the new segment, while
  entries on the closing line are old through the succession's record (A1,
  A5, rust 2, node 3, py 1); the continued seat's clause reads "a
  `zikaron/1` entry for which neither holds" (A4, rust 3).
- §12.6: the old segment is defined "for each candidate" (A2, node 1, py 2);
  the sentence on every other record moves out of the old segment's list
  into the new segment's definition (A3); named without a candidate, the old
  segment, its byte strings, records and ledger entries, and the new segment
  are the continuation's (A2, py 2).

**Not folded, with the reason**: rust 1's `/dev/null` cases, since both
corpora hold files only and the comparators pass corpus paths alone; the
harness sentence now decides the file type (folded below). A4 and py 2 of
round 5 stay the judge's.

**The corpus and the tooling.** corpus2 gains two geneses by one key naming
one closing succession, the choice between them reaching no output (A6); the
notes of the bridge case and the timeliness case name the case they compare
with and the source of their label (A7); the manifest's `vocabularies` table
covers every list of §8.6, `NO_LABEL` and the accept outcome `ok` (A8).
`compare2.py` carries the closed vocabularies itself and refuses a manifest
whose table differs, folds the manifest file whole into the digest
`ZK2_EXPECT` pins, and refuses a non-empty `undecided` (D3). HARNESS2.md
says a path is read whatever its file type where it opens and reads in full
(rust 1). README.md names no commit this repository cannot reach (E1);
BOUNDARY-AUDIT.md's seed sentence carries the measured figures (E2); the
corpus2 README's "Comparing" and "Layout" sentences name `ZK2_EXPECT` and
`predicted_continues` and its long lines are wrapped (E4, E5). Seed 1: canon
3531, sign 38, audit 773, misuse 30, manifest sha256
`0x71fbabf7b41a2e36a8e7e774a9120ec6bdac3de66a6f24af7cfdb1063c27fd82`, bytes
read `0xa16158937d2510c10930ddd2e4460640960bfc4fa28b632d26b6c559e596c1d4`;
seeds 2 to 6 zero divergences and zero disagreements, bytes read for
`ZK2_EXPECT` as `compare2.py` prints them, seeds 2 to 6 in order,
`0xdb5a7bd643bbf61a543dcb71a8afe6e27a39d44a6f3a37c302aa36ba027ddbae`,
`0xef7cce7bf98bd09871696bb3bdd0ed65cbe5797faaf958b1880f43278b666b4c`,
`0x814fdc27aeeea2a548da2c4ca75fd52cb5572202d3400888908a5514e1cbe278`,
`0xf1f5e3673c0446d86856fafc48675afb8ab9ff1780457492970e24beb0aaf3b3`,
`0x5357aa6890dbcef8355cfe512d66c172e5716dd2c32968cc8a9e030aa272fc4f`;
`bcov.py core2` measures 892 arms over 7903 cases, 59 never taken, the
round-4 set unchanged, classified in BOUNDARY-AUDIT.md.

The fold is the commit after `d1cfb609` on the revision branch; the naming
section names it.

### Naming, 2026-10-29

After round 6's fold the two readers re-read every folded sentence once more
(standard 之三 2) and found one reading in each. The release digest of
`zikaron/2` is

    0x42ade567a7697457c807ec30507f3c4b022841dc5cc1feaba63e226602a9350e

computed by `zikaron-conformance/criterion-digest2.sh` over the three files
of `impl2-py/` and the `zikaron/1` core digest §12.6 names; the core's bytes
are those of `1e5878cc` (the round-3 fold), unchanged through rounds 4 to 6,
and the digest is the one the tooling seat measured at every round since.
Named in §12.5 on 2026-10-29 in the commit after `d896854b` on the revision
branch, which is the freeze; the reader's one text item on §5.7's add-chain
parenthetical was folded in the wording the reader gave, so the sentence
named is the one re-read. The text of `docs/zikaron-v2.md` at the naming has
sha256 `8837f3ec90fbba3be0d0b11eb01f1ee0ea2a43dedde943f27d414b82f85f13dd`.
Rounds 1 to 6: three independent implementations (Rust, Node, Python), seeds
1 to 6, the closing measurement zero at round 5 with the round-4 programs
unchanged and confirmed at round 6 with the round-5 programs unchanged, and
more than 320,000 fuzzed invocations over the six rounds with zero
disagreements on any output of the law. No digest is superseded: this is the
first naming of `zikaron/2`. The items left to the judge stand in the Round
1 to Round 6 sections: A4 (rule 2 split across the segments), A2's inverted
form of the handback, A15 (offline continuation), and the kit law's py 2
(anchoring by segment).
