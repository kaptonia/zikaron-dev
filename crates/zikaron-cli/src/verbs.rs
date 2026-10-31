//! The twenty-two verbs. Each but `mcp` does the same three steps: arrange arguments, call the public API below,
//! render the returned state on one line (`mcp` runs the others, `crate::mcp`).
//!
//! The shell only requires the flags it needs itself (where the ledger is, whose key, where to write): each verb's
//! row in [`ACCEPTS`] names them ([`Need`]), and the crate's one `close` refuses a call that leaves one out.
//! Body members the `zikaron/2` law requires are enforced by the core: a `history` without `mode` or a `grant`
//! without `terms` has no such member in its body, and the core's thirteen steps return `E_BODY_FIELD`. A
//! second check here would be a second copy of the spec, and copies drift apart; it also means every
//! entry-writing verb's refusal is the spec's own token. For people, that refusal carries one stderr line
//! naming the missing member (the core's `entry::body_fault`, the same table) and the flags that give it
//! ([`body_flags`]); stdout and the exit code are the core's answer alone.

use crate::args::{self, Args};
use crate::chain;
use crate::codes::{Contract, Exit, Field, Key, Reason, Word};
use crate::entropy;
use crate::entry;
use crate::kitout;
use crate::ledger;
use crate::out::{self, s, Answer};
use crate::sent;
use zikaron::hexfmt;
use zikaron::json::{self, Value};
use zikaron::v2::tokens::Label;
use zikaron_glue::book::{self, Kind as EntryType};
use zikaron_kit::v2::doc as badge;
use zikaron_kit::tokens::{CheckVerdict, BADGE_OK, KIT_OK};
use zikaron_store::ledger::{LedgerDir, Stored};

/// Flags shared by the entry-writing verbs.
const WRITE: [&str; 5] = ["ledger", "key", "root", "seq", "prev"];

/// Join two flag lists (a verb's list is the shared flags plus its own).
fn flags<'a>(base: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    base.iter().chain(more.iter()).copied().collect()
}

/// What a verb's call must give, one cell of a row's last column: a flag (`--key-file` gives `key`,
/// `args::STANDS_FOR`), exactly one of several, or at least one of several. Closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Flag(&'static str),
    OneOf(&'static [&'static str]),
    AnyOf(&'static [&'static str]),
}

impl Need {
    /// The flags that give this cell.
    pub fn flags(self) -> Vec<&'static str> {
        match self {
            Need::Flag(f) => vec![f],
            Need::OneOf(fs) | Need::AnyOf(fs) => fs.to_vec(),
        }
    }
}

/// The verbs and each verb's closed flag list, one row per verb: its name, the shared list it starts from
/// ([`WRITE`] or none), its own flags, and what a call must give ([`Need`], in the order it is asked). This is the
/// one place a verb's flags are spelled: [`run`] closes every verb's arguments by its row before the verb runs
/// (the crate's one `close`), [`VERBS`] is this table's first column, the `contract` verb prints it, and `mcp`
/// reads its tools' `required` off the last column. `--key-file` is taken wherever `key` is (`args::STANDS_FOR`,
/// read by `close`). A flag needed only on some roads (`--key` beside a home the desktop keeps sealed) is no cell:
/// the verb asks for it on that road.
const ACCEPTS: [(&str, &[&str], &[&str], &[Need]); 24] = [
    ("keygen", &[], &[], &[]),
    ("init", &[], &["ledger", "key", "statement", "home"], &[Need::Flag("key"), Need::Flag("ledger")]),
    ("history", &WRITE, &["content", "mark", "toolchain", "note", "file", "home"], &[Need::Flag("ledger")]),
    ("grant", &WRITE, &["grantee", "work", "terms", "history", "window-from", "window-to", "scope", "upstream", "home"], &[Need::Flag("ledger")]),
    ("revoke", &WRITE, &["grant", "case", "home"], &[Need::Flag("ledger")]),
    ("succeed", &WRITE, &["to", "kind", "effective", "statement", "home"], &[Need::Flag("ledger")]),
    ("annotate", &WRITE, &["subject", "note", "home"], &[Need::Flag("ledger")]),
    ("retract", &WRITE, &["subject", "note", "home"], &[Need::Flag("ledger")]),
    ("migrate", &[], &["ledger", "key", "statement", "effective", "home"], &[Need::Flag("ledger")]),
    ("anchor", &[], &["key", "endpoint", "form", "registry", "hash", "calldata", "wait-secs", "proxy", "home", "ledger"], &[]),
    ("scan", &[], &["endpoint", "fixture", "basis", "proxy", "ledger"], &[Need::AnyOf(&["ledger", "fixture", "endpoint"])]),
    ("audit", &[], &["ledger", "root", "input", "fragment", "out"], &[Need::AnyOf(&["ledger", "input"])]),
    ("check-grant", &[], &["ledger", "root", "input", "fragment", "now", "grant", "book"], &[Need::Flag("grant")]),
    ("chain-check", &[], &["ledger", "root", "hop", "now", "input", "fragment", "book"], &[]),
    ("badge", &[], &["encode", "decode"], &[Need::OneOf(&["encode", "decode"])]),
    ("kit-export", &[], &["ledger", "root", "note", "out", "entry", "file", "as", "home", "to", "to-key", "endpoint", "proxy", "originals"], &[Need::Flag("ledger"), Need::Flag("out")]),
    ("kit-verify", &[], &["kit", "fragment", "originals-to", "home", "ledger", "key"], &[Need::Flag("kit")]),
    // A grant package (kit/2 §5): `--out` exports one of a grant in `--ledger` (`--grant`), `--package` verifies one.
    ("grant-package", &[], &["ledger", "home", "grant", "originals", "to", "out", "package", "originals-to", "key"], &[Need::OneOf(&["out", "package"])]),
    // This machine's plain exports, judged or (`--yes`) cleared, its lists opened through a home's credential or by
    // the desktop.
    ("clean", &[], &["home", "ledger", "yes"], &[Need::OneOf(&["home", "ledger"])]),
    ("hand-over", &[], &["ledger", "out"], &[Need::Flag("ledger"), Need::Flag("out")]),
    ("take-over", &[], &["ledger", "handoff"], &[Need::Flag("ledger"), Need::Flag("handoff")]),
    ("show", &[], &["ledger", "entry", "path"], &[Need::OneOf(&["path", "entry"])]),
    ("contract", &[], &[], &[]),
    // The Model Context Protocol on stdin and stdout (`mcp`, CLI-SCHEMA §13): it takes no flag.
    ("mcp", &[], &[], &[]),
];

/// What a call of `verb` must give ([`Need`], its row's last column); with `--home` given and the verb one the
/// desktop does or one done on the desktop by hand ([`BY_HAND`]), none beyond `--home` itself. A name that is not a
/// verb needs nothing.
pub fn required(verb: &str, homed: bool) -> &'static [Need] {
    if homed && (HOME.iter().any(|(name, _)| *name == verb) || BY_HAND.contains(&verb)) {
        return &[];
    }
    ACCEPTS.iter().find(|(name, _, _, _)| *name == verb).map(|(_, _, _, need)| *need).unwrap_or(&[])
}

/// The flags a verb takes more than once (read with `Args::many`), by verb: the readings that need to know
/// whether a flag repeats (`mcp`'s tool parameters) read it here.
pub const REPEATED: [(&str, &str); 10] = [
    ("anchor", "hash"),
    ("check-grant", "book"),
    ("chain-check", "book"),
    ("scan", "fixture"),
    ("scan", "endpoint"),
    ("chain-check", "hop"),
    ("badge", "encode"),
    ("kit-export", "entry"),
    ("kit-export", "file"),
    ("kit-export", "endpoint"),
];

/// The verbs the desktop does when `--home` names its home, and the flags each takes beside `--home` then (the
/// desktop writes with its own identity, into its own ledger: the flags that name a key, a ledger or a link are
/// not taken). Closed: a verb not here is not handed to the desktop (a verb in [`BY_HAND`] takes `--home` and is
/// refused here). `CLI-SCHEMA.md` §11 is the readable form.
pub const HOME: [(&str, &[&str]); 11] = [
    ("init", &["statement"]),
    ("history", &["file", "note"]),
    ("grant", &["grantee", "work", "terms", "history", "window-from", "window-to", "scope", "upstream"]),
    ("revoke", &["grant", "case"]),
    ("annotate", &["subject", "note"]),
    ("retract", &["subject", "note"]),
    ("anchor", &[]),
    ("kit-export", &["entry", "note", "out", "as", "to", "to-key", "originals"]),
    ("kit-verify", &["kit", "originals-to"]),
    ("grant-package", &["grant", "originals", "to", "out"]),
    ("clean", &["yes"]),
];

/// The verbs that take `--home` but are done on the desktop by hand only: a final, rare change of who holds the
/// ledger, and moving it to `zikaron/2` (the desktop's own upgrade). With `--home` they answer `E_ON_DESKTOP`
/// here (exit 1) and nothing is asked of the desktop ([`run`]). Closed; a verb takes `--home` exactly when it is
/// in [`HOME`] or here.
pub const BY_HAND: [&str; 2] = ["succeed", "migrate"];

/// The flag that hands a verb to the desktop.
pub const HOME_FLAG: &str = "home";

/// A verb's closed flag list: with `--home` given (`homed`) and the verb one the desktop does, `home` and its
/// row in [`HOME`]; otherwise its row in [`ACCEPTS`]. A name that is not a verb has none.
pub fn accepts(verb: &str, homed: bool) -> Option<Vec<&'static str>> {
    if let (true, Some((_, own))) = (homed, HOME.iter().find(|(name, _)| *name == verb)) {
        return Some(std::iter::once(HOME_FLAG).chain(own.iter().copied()).collect());
    }
    ACCEPTS.iter().find(|(name, _, _, _)| *name == verb).map(|(_, shared, own, _)| flags(shared, own))
}

/// The closed set of all flag names (each spelled once; verbs pick from here).
const ALL_FLAGS: [&str; 30] = [
    "ledger", "key", "root", "seq", "prev", "statement", "content", "mark", "toolchain", "note",
    "grantee", "work", "terms", "history", "window-from", "window-to", "scope", "upstream",
    "grant", "case", "to", "kind", "effective",
    "subject", "endpoint", "form", "registry", "hash", "calldata", "wait-secs",
];

const MORE_FLAGS: [&str; 24] = [
    "fixture", "basis", "input", "fragment", "now", "hop", "entry",
    "path", "out", "file", "encode", "decode", "proxy",
    "key-file", "home", "as", "kit", "handoff", "originals-to", "to-key", "originals",
    "package", "yes", "book",
];

/// The way out for the verbs that reach nodes: `--proxy system` (or no flag) follows the terminal's proxy
/// variables when any is set, else the system's proxy settings (as programs in a terminal do, on every system);
/// `--proxy none` goes straight, an address (`http://host:port`, `socks5://host:port`) is that proxy; anything
/// else is misuse. Loopback nodes are always reached straight.
fn proxy_from(a: &Args) {
    use zikaron_anchor::rpc::{follow_the_terminal, proxy_of, set_choice, Choice};
    follow_the_terminal();
    let choice = match a.one("proxy").as_deref().map(str::trim) {
        None | Some("system") => Choice::System,
        Some("none") => Choice::Off,
        Some(p) => match proxy_of(p) {
            Ok(p) => Choice::Manual(p),
            Err(_) => out::misuse(Reason::Args, out::Subject::flag("proxy"), out::Said::ProxyShape),
        },
    };
    set_choice(choice);
}

fn known(name: &str) -> bool {
    ALL_FLAGS.contains(&name) || MORE_FLAGS.contains(&name)
}

// Dispatch.

pub fn run(a: &Args) -> Answer {
    crate::seam();
    // Each verb's own flag list is closed here by its row, before the verb runs: a flag outside it is misuse.
    // A name that is not a verb has no row and is refused below.
    if let Some(allowed) = accepts(a.verb(), a.homed()) {
        a.close(&allowed, required(a.verb(), a.homed()));
    }
    // `--home`: the desktop does the verb (`desk`); a verb done on the desktop by hand only ([`BY_HAND`]) is
    // refused here and nothing is asked of it.
    if a.homed() {
        if BY_HAND.contains(&a.verb()) {
            return crate::desk::on_desktop();
        }
        return crate::desk::ask(a);
    }
    match a.verb() {
        "keygen" => keygen(a),
        "init" => init(a),
        "history" => history(a),
        "grant" => grant(a),
        "revoke" => revoke(a),
        "succeed" => succeed(a),
        "annotate" => annotate(a),
        "retract" => retract(a),
        "migrate" => migrate(a),
        "anchor" => anchor(a),
        "scan" => scan(a),
        "audit" => audit_verb(a),
        "check-grant" => check_grant(a),
        "chain-check" => chain_check(a),
        "badge" => badge_verb(a),
        "kit-export" => kit_export(a),
        "kit-verify" => kit_verify(a),
        "grant-package" => crate::grantpack::grant_package(a),
        "clean" => crate::grantpack::clean(a),
        "hand-over" => crate::handoff::hand_over(a),
        "take-over" => crate::handoff::take_over(a),
        "show" => show(a),
        "contract" => contract(a),
        "mcp" => crate::mcp::serve(a, &crate::mcptools::TABLE),
        // A verb not in the table is named by its place and length, never echoed (it may be anything pasted).
        other => out::misuse(Reason::Args, out::Subject::Placed { at: 1, bytes: other.len() }, out::Said::NotAVerb),
    }
}

// Keys and ledger creation.

fn keygen(_a: &Args) -> Answer {
    let key = match entropy::bytes32() {
        Some(k) => k,
        None => return out::unanswered(Reason::Random, vec![]),
    };
    // Random 32 bytes may fall outside the curve range (very unlikely, which is not never). The core judges
    // the range; outside it is said so, never replaced by another number.
    if !zikaron::cryptox::in_range(&key) {
        return out::unanswered(Reason::Random, vec![]);
    }
    match entry::address(&key) {
        Some(addr) => out::affirmed(vec![
            (Key::Address, s(&addr)),
            (Key::Privkey, s(&hexfmt::encode(&key))),
        ]),
        None => out::unanswered(Reason::Random, vec![]),
    }
}

fn init(a: &Args) -> Answer {
    let key = a.key("key");
    let author = match entry::address(&key) {
        Some(x) => x,
        None => return out::denied(Reason::Key, vec![]),
    };
    let dir = match ledger::open_or_create(&a.need("ledger")) {
        Ok(d) => d,
        Err(t) => return ledger_trouble(&t),
    };
    // One ledger, one root. Genesis is the first entry of a ledger, so it is written only when the ledger is
    // empty (the lenient read finds no pile and no skipped items); there is no other way to write it. The
    // refusal is named by what the core says:
    //
    // * exactly one seq 0 entry recognized: `E_ALREADY_ROOTED` (with its author);
    // * several seq 0 entries with different ids: `E_TIP_FORKED` (the ledger is already broken). Ids are
    // counted, not authors or files: two genesis entries signed by one key are two ids and two roots
    // (law §8.4 records EQUIVOCATION); one genesis saved under two file names is one id, merged by the
    // core (§8.1), and one root;
    // * anything else non-empty: `E_NOT_EMPTY` (unreadable or skipped stray files, entry-named bytes the core
    // refuses, entries without a root).
    //
    // Counting only recognized seq 0 entries would miss a malformed genesis file that the store reads into
    // the pile and the core refuses, and a second root would be written beside it. Asking "is it empty"
    // leaves no such case.
    //
    // The store and the core decide (the storage naming rule and lenient read, the core's thirteen steps);
    // the shell counts and reports. A refusal writes no entry file (`open_or_create` only creates the
    // directory itself, before the question).
    let survey = match dir.survey() {
        Ok(x) => x,
        Err(t) => return ledger_trouble(&t),
    };
    if !survey.items.is_empty() || !survey.skipped.is_empty() {
        let found = Value::Int((survey.items.len() + survey.skipped.len()) as u64);
        let skipped: Vec<Value> = survey.skipped.iter().map(|x| s(&x.name)).collect();
        // The seq 0 entries the core recognizes, deduplicated by id (one per id; authors are not
        // deduplicated).
        let mut roots: Vec<(String, String)> = survey
            .items
            .iter()
            .filter_map(|b| book::check(b).ok())
            .filter(|e| e.seq == 0)
            .map(|e| (e.id_hex(), e.author))
            .collect();
        roots.sort();
        roots.dedup_by(|a, b| a.0 == b.0);
        // A `zikaron/1` ledger and the genesis that continues it are one ledger under one root (law §12.6): the one
        // ledger reading says so (`book::read`, forms `Continued` and `Pending`), and its root is the answer.
        if let Ok(l) = book::read(&survey.items, &book::empty_fragment()) {
            if matches!(l.form, book::Form::Continued | book::Form::Pending) {
                return out::denied(Reason::AlreadyRooted, vec![(Key::Author, s(&l.root)), (Key::Count, found)]);
            }
        }
        return match roots.len() {
            1 => out::denied(Reason::AlreadyRooted, vec![(Key::Author, s(&roots[0].1)), (Key::Count, found)]),
            0 => {
                let mut ms = vec![(Key::Count, found)];
                if !skipped.is_empty() {
                    ms.push((Key::Names, Value::Arr(skipped)));
                }
                out::denied(Reason::NotEmpty, ms)
            }
            _ => out::denied(Reason::TipForked, vec![(Key::Count, found)]),
        };
    }
    let mut body: Vec<(Field, Value)> = Vec::new();
    if let Some(x) = a.one("statement") {
        body.push((Field::StatementMd, s(&x)));
    }
    seal_and_append(
        Landing::Dir(&dir),
        &[],
        &author,
        EntryType::Genesis.as_str(),
        0,
        None,
        entry::shape(body),
        &key,
        None,
    )
}

// The entry types this command line writes.

fn history(a: &Args) -> Answer {
    let mut body: Vec<(Field, Value)> = Vec::new();
    // `--file`: the record convention (`zikaron_glue::recording`, the app's own) fills `content` with the
    // file's sha256 and `mode` with the convention's two cells. Only when given; it stands instead of the three
    // flags it fills, never beside them.
    if let Some(path) = a.one("file") {
        if a.one("content").is_some() || a.one("mark").is_some() || a.one("toolchain").is_some() {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["file", "content", "mark", "toolchain"]), out::Said::OneOf);
        }
        use zikaron_glue::recording;
        let bytes = args::slurp(&path);
        body.push((Field::Content, s(&hexfmt::encode(&recording::content_of(&bytes)))));
        body.push((
            Field::Mode,
            entry::shape(vec![(Field::Mark, s(recording::FAMILY)), (Field::Toolchain, s(&hexfmt::encode(&recording::toolchain())))]),
        ));
        if let Some(x) = a.one("note") {
            body.push((Field::NoteMd, s(&x)));
        }
        return write_entry(a, EntryType::History, body);
    }
    if let Some(x) = a.one("content") {
        body.push((Field::Content, s(&x)));
    }
    // `mode` is a member the spec requires. With both flags absent it does not appear, and the core refuses:
    // the requirement lives in the core's body table.
    let mark = a.one("mark");
    let toolchain = a.one("toolchain");
    if mark.is_some() || toolchain.is_some() {
        let mut mode: Vec<(Field, Value)> = Vec::new();
        if let Some(x) = mark {
            mode.push((Field::Mark, s(&x)));
        }
        if let Some(x) = toolchain {
            mode.push((Field::Toolchain, s(&x)));
        }
        body.push((Field::Mode, entry::shape(mode)));
    }
    if let Some(x) = a.one("note") {
        body.push((Field::NoteMd, s(&x)));
    }
    write_entry(a, EntryType::History, body)
}

/// Which flags give a body member the core refused (`entry::body_fault`'s path), per entry type: the words of
/// the stderr line, in both languages (Chinese, English) as the rest of that line is; the line takes the
/// system's (`out::body_line`). A member no flag gives (an unlisted type has no table) says none.
fn body_flags(kind: EntryType, member: &str) -> Option<(&'static str, &'static str)> {
    let one = |f: &'static str| Some((f, f));
    match (kind, member) {
        (EntryType::Genesis, "statement_md") => one("--statement"),
        (EntryType::History, "content") => Some(("--content(或 --file)", "--content (or --file)")),
        (EntryType::History, "mode") => Some(("--mark 与 --toolchain(或 --file)", "--mark and --toolchain (or --file)")),
        (EntryType::History, "mode.mark") => one("--mark"),
        (EntryType::History, "mode.toolchain") => one("--toolchain"),
        (EntryType::History, "note_md") => one("--note"),
        (EntryType::Grant, "grantee") => one("--grantee"),
        (EntryType::Grant, "work") => one("--work"),
        (EntryType::Grant, "terms") => one("--terms"),
        (EntryType::Grant, "history") => one("--history"),
        (EntryType::Grant, "window" | "window.from" | "window.to") => Some(("--window-from 与 --window-to", "--window-from and --window-to")),
        (EntryType::Grant, "scope_md") => one("--scope"),
        (EntryType::Revocation, "grant") => one("--grant"),
        (EntryType::Revocation, "case") => one("--case"),
        (EntryType::Succession, "to") => one("--to"),
        (EntryType::Succession, "kind") => one("--kind"),
        (EntryType::Succession, "effective") => one("--effective"),
        (EntryType::Succession, "statement_md") => one("--statement"),
        (EntryType::Annotation, "subject") => one("--subject"),
        (EntryType::Annotation, "note_md") => one("--note"),
        (EntryType::Retraction, "subject") => one("--subject"),
        (EntryType::Retraction, "note_md") => one("--note"),
        _ => None,
    }
}

fn grant(a: &Args) -> Answer {
    let mut body: Vec<(Field, Value)> = Vec::new();
    for (flag, field) in [
        ("grantee", Field::Grantee),
        ("work", Field::Work),
        ("terms", Field::Terms),
        ("history", Field::History),
        ("scope", Field::ScopeMd),
    ] {
        if let Some(x) = a.one(flag) {
            body.push((field, s(&x)));
        }
    }
    let from = a.within_ceiling("window-from");
    let to = a.within_ceiling("window-to");
    if from.is_some() || to.is_some() {
        let mut w: Vec<(Field, Value)> = Vec::new();
        if let Some(x) = from {
            w.push((Field::From, Value::Int(x)));
        }
        if let Some(x) = to {
            w.push((Field::To, Value::Int(x)));
        }
        body.push((Field::Window, entry::shape(w)));
    }
    // `upstream` names the grant this one is issued under, in another ledger (law §6.3). The shell fills in the
    // caller's bytes; how the per-hop checks read it is the kit core's business.
    if let Some(x) = a.one("upstream") {
        body.push((Field::Upstream, s(&x)));
    }
    write_entry(a, EntryType::Grant, body)
}

fn revoke(a: &Args) -> Answer {
    let mut body: Vec<(Field, Value)> = Vec::new();
    if let Some(x) = a.one("grant") {
        body.push((Field::Grant, s(&x)));
    }
    // `case` is optional: present only when given, never an empty placeholder.
    if let Some(x) = a.one("case") {
        body.push((Field::Case, s(&x)));
    }
    write_entry(a, EntryType::Revocation, body)
}

fn succeed(a: &Args) -> Answer {
    let mut body: Vec<(Field, Value)> = Vec::new();
    if let Some(x) = a.one("to") {
        body.push((Field::To, s(&x)));
    }
    // `kind` is free: any token is accepted; a whitelist here would be a closed table the spec does not have.
    if let Some(x) = a.one("kind") {
        body.push((Field::Kind, s(&x)));
    }
    if let Some(x) = a.within_ceiling("effective") {
        body.push((Field::Effective, Value::Int(x)));
    }
    if let Some(x) = a.one("statement") {
        body.push((Field::StatementMd, s(&x)));
    }
    write_entry(a, EntryType::Succession, body)
}

fn annotate(a: &Args) -> Answer {
    let mut body: Vec<(Field, Value)> = Vec::new();
    if let Some(x) = a.one("subject") {
        body.push((Field::Subject, s(&x)));
    }
    if let Some(x) = a.one("note") {
        body.push((Field::NoteMd, s(&x)));
    }
    write_entry(a, EntryType::Annotation, body)
}

/// Retract a work record (`retraction`, law §6.8; the record may be of either segment of a ledger continued from
/// `zikaron/1`). The type literal, body keys and writing rule live in `zikaron_glue::retraction`, shared with the
/// app: a missing or non-hex32 subject, one not in this ledger, not a `history`, or already withdrawn is refused by
/// its token (`E_RETRACTION` + `token`) and the ledger is unchanged. A passing retraction goes the
/// same way as `annotate`: the core builds, signs and checks it, the storage crate lands it.
fn retract(a: &Args) -> Answer {
    use zikaron_glue::retraction as convention;
    let at = a.need("ledger");
    // A home the desktop keeps sealed is retracted in with the credential, as the other entry-writing verbs
    // write it (`write_entry`); a key given for it is misuse.
    let home = if crate::sealed::is_home(&at) {
        if a.one("key").is_some() || a.one(args::KEY_FILE).is_some() {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["key", args::KEY_FILE]), out::Said::SealedNoKey);
        }
        let now = now_secs();
        match crate::sealed::open(&at, now) {
            Ok(h) => Some((h, now)),
            Err(t) => return crate::sealed::refused(&t),
        }
    } else {
        None
    };
    let (key, author, dir, items) = match &home {
        Some((h, _)) => (h.key, h.author.clone(), None, h.items.clone()),
        None => {
            let key = a.key("key");
            let author = match entry::address(&key) {
                Some(x) => x,
                None => return out::denied(Reason::Key, vec![]),
            };
            let dir = match ledger::open(&at) {
                Ok(d) => d,
                Err(t) => return ledger_trouble(&t),
            };
            let items = match ledger::pile(&dir) {
                Ok(x) => x,
                Err(t) => return ledger_trouble(&t),
            };
            (key, author, Some(dir), items)
        }
    };
    // Ask which entry to follow first: giving only one of `--seq` and `--prev` is misuse, and misuse goes out
    // before any answer (same order as `write_entry`).
    let (seq, prev) = match next_link(a, &items) {
        Ok(x) => x,
        Err(answer) => return answer,
    };
    // A home's write gates, as for every entry written with the credential.
    if let Some(refused) = home.as_ref().and_then(|(h, _)| crate::sealedsend::write_gates(h)) {
        return refused;
    }
    let root = match root_named(a, &items) {
        Ok(x) => x,
        Err(answer) => return answer,
    };
    // The reading reads the ledger the one reading returns, both segments as one list (the same one as the tip
    // question), not stray files in the pile.
    let lines: Vec<convention::Line> = match ledger::entries(&root, &items) {
        Ok(es) => convention::lines_of(&es),
        Err(r) => return out::denied(r, vec![]),
    };
    let target = match convention::may_retract(&lines, &a.one("subject").unwrap_or_default()) {
        Ok(id) => id,
        Err(why) => return out::denied(Reason::Retraction, vec![(Key::Token, s(why.token()))]),
    };
    // A home's queue: what the delete does to it is the desktop's one rule (`Queue::retracting`), told before anything is
    // written; a record whose publishing cannot be told is refused by name (`E_RETRACTION`, `E_RETRACT_NOT_AUDITED`), the person syncs first.
    let then = match &home {
        Some((h, _)) => match h.retracting(&target) {
            Ok(Some(plan)) => Then::Retracted(target.clone(), plan),
            Ok(None) => return out::denied(Reason::Retraction, vec![(Key::Token, s(NOT_AUDITED)), (Key::EntryId, s(&target))]),
            Err(t) => return crate::sealed::refused(&t),
        },
        None => Then::Nothing,
    };
    let landing = match (&home, &dir) {
        (Some((h, now)), _) => Landing::Sealed(h, *now, then),
        (None, Some(d)) => Landing::Dir(d),
        (None, None) => return out::denied(Reason::Ledger, vec![]),
    };
    seal_and_append(
        landing,
        &items,
        &author,
        convention::ENTRY_TYPE,
        seq,
        prev.as_deref(),
        convention::body(&target, &a.one("note").unwrap_or_default()),
        &key,
        a.one("root").as_deref(),
    )
}

/// `retract` into a home whose record's publishing cannot be told (`zikaron_seal::queue::Queue::retracting`).
const NOT_AUDITED: &str = "E_RETRACT_NOT_AUDITED";

/// `migrate`: move a `zikaron/1` ledger to `zikaron/2` (law §12.6). Two entries land in the ledger folder, both
/// signed by the key in office: the `zikaron/1` succession that closes the ledger (`to` that key itself, `kind`
/// `migration`), and the `zikaron/2` genesis that continues it (`continues` naming the root and that succession).
/// Nothing is sent: the answer names the two and stderr says the order they go on chain in (the old entries first,
/// each batch included before the next: the old entries, then the succession, then the genesis), which the person
/// keeps with `anchor`; a genesis anchored with or before the succession does not continue the ledger. A ledger
/// already under `zikaron/2` is `E_ALREADY_MOVED`; a succession already closing it is followed by the genesis
/// alone. A home the desktop keeps moves on the desktop (`E_ON_DESKTOP`).
fn migrate(a: &Args) -> Answer {
    let at = a.need("ledger");
    if crate::sealed::is_home(&at) {
        return crate::desk::on_desktop();
    }
    let key = a.key("key");
    let author = match entry::address(&key) {
        Some(x) => x,
        None => return out::denied(Reason::Key, vec![]),
    };
    let effective = a.within_ceiling("effective").unwrap_or_else(now_secs);
    let dir = match ledger::open(&at) {
        Ok(d) => d,
        Err(t) => return ledger_trouble(&t),
    };
    let items = match ledger::pile(&dir) {
        Ok(x) => x,
        Err(t) => return ledger_trouble(&t),
    };
    if let Some(refused) = adopted_here(&items).or_else(|| handed_here(&items)) {
        return refused;
    }
    let root = match ledger::root_of(&items) {
        Ok(r) => r,
        Err(r) => return out::denied(r, vec![]),
    };
    let read = match ledger::read(&root, &items) {
        Ok(r) => r,
        Err(r) => return out::denied(r, vec![]),
    };
    // What moves it next, the one reading the desktop's upgrade asks too (`book::next_move`): the closing succession
    // after the old tip, then the genesis; a tip that is this key's closing succession already is followed by the
    // genesis alone.
    let statement = a.one("statement");
    let mut items = items;
    let (closing, body) = match book::next_move(&read, &author, effective, statement.as_deref()) {
        Err(book::NoMove::Moved) => return out::denied(Reason::AlreadyMoved, vec![]),
        Err(book::NoMove::TipAbsent) => return out::denied(Reason::TipAbsent, vec![]),
        Err(book::NoMove::TipForked) => return out::denied(Reason::TipForked, vec![]),
        Ok(book::Move::Genesis { closing, body }) => (closing, body),
        Ok(book::Move::Close { seq, prev, body }) => {
            let sealed = match entry::seal_under(book::Law::One, &author, EntryType::Succession.as_str(), seq, Some(&prev), body, &key) {
                Ok(x) => x,
                Err(t) => return out::denied(Reason::Entry, vec![(Key::Token, s(t.as_str()))]),
            };
            if let Some(refused) = breaks(&items, &sealed, &root) {
                return refused;
            }
            if let Err(t) = ledger::append(&dir, &sealed.entry, &sealed.bytes) {
                return ledger_trouble(&t);
            }
            items.push(sealed.bytes.clone());
            let id = sealed.entry.id_hex();
            (id.clone(), book::genesis_for(&read, &id, statement.as_deref()))
        }
    };
    let old = &read.entries;
    let genesis = match entry::seal(&author, EntryType::Genesis.as_str(), 0, None, body, &key) {
        Ok(x) => x,
        Err(t) => return out::denied(Reason::Entry, vec![(Key::Token, s(t.as_str()))]),
    };
    if let Some(refused) = breaks(&items, &genesis, &root) {
        return refused;
    }
    if let Err(t) = ledger::append(&dir, &genesis.entry, &genesis.bytes) {
        return ledger_trouble(&t);
    }
    let n = old.len().to_string();
    let (c, g) = (closing.clone(), genesis.entry.id_hex());
    let order = [
        out::pick(format!("1. 旧账本 {n} 条条目上链"), format!("1. Anchor the {n} old entries")),
        out::pick(format!("2. 链头时刻晚于上一条后,上链继任 {c}"), format!("2. Once the chain's head is later than the last, anchor the succession {c}")),
        out::pick(format!("3. 链头时刻晚于继任后,上链创世 {g}"), format!("3. Once the chain's head is later than the succession, anchor the genesis {g}")),
    ];
    out::affirmed(vec![
        (Key::Closing, s(&c)),
        (Key::Entries, Value::Int(old.len() as u64)),
        (Key::Continuing, s(&g)),
        (Key::Ledger, s(&dir.root().to_string_lossy())),
    ])
    .telling(order.join("\n"))
}

/// What writing `sealed` into `items` would newly break (`ledger::new_findings` under `root`), as a refusal;
/// `None` when nothing.
fn breaks(items: &[Vec<u8>], sealed: &entry::Sealed, root: &str) -> Option<Answer> {
    match ledger::new_findings(items, &sealed.bytes, Some(root)) {
        Ok(names) if names.is_empty() => None,
        Ok(names) => Some(out::denied(
            Reason::WouldBreak,
            vec![(Key::EntryId, s(&sealed.entry.id_hex())), (Key::Names, Value::Arr(names.iter().map(|n| s(n)).collect()))],
        )),
        Err(r) => Some(out::denied(r, vec![])),
    }
}

// Chain.

fn anchor(a: &Args) -> Answer {
    // A home's queue, sent with the credential (`sealedsend`): what it sends and how come from the home's settings
    // and this machine's, so the flags that would name them are misuse, as a key is for any sealed write.
    if let Some(at) = a.one("ledger") {
        if !crate::sealed::is_home(&at) {
            out::misuse(Reason::Args, out::Subject::flag("ledger"), out::Said::AnchorNotAHome);
        }
        if a.one("key").is_some() || a.one(args::KEY_FILE).is_some() {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["key", args::KEY_FILE]), out::Said::SealedNoKey);
        }
        for f in ["endpoint", "form", "registry", "hash", "calldata", "proxy"] {
            if !a.many(f).is_empty() {
                out::misuse(Reason::Args, out::Subject::flag(f), out::Said::HomeSettingsSay);
            }
        }
        return crate::sealedsend::anchor(&at, std::time::Duration::from_secs(a.u64_of("wait-secs").unwrap_or(90)));
    }
    proxy_from(a);
    use zikaron_anchor::send;
    let specs = chain::endpoint_specs(&a.many_at("endpoint"));
    // Anchoring uses exactly one endpoint. Taking the first and silently ignoring the rest would drop the
    // others; there is no failover here, so a second url for the same chain would never be used either.
    // (Reading needs multi-endpoint agreement; that is `scan`.)
    if specs.len() != 1 {
        out::misuse(Reason::Args, out::Subject::flag("endpoint"), out::Said::OneEndpoint);
    }
    let (chain_id, url) = specs[0].clone();
    let mut ep = match zikaron_anchor::rpc::Http::new(&url) {
        Some(h) => h,
        // Read whole by `endpoint_specs` before; named, never echoed, all the same.
        None => out::misuse(Reason::Args, out::Subject::flag("endpoint"), out::address_said(&url)),
    };
    let key = a.key("key");
    let form_raw = a.need("form");
    // Law §9.1 names one form, the registry's.
    let form = if form_raw == Word::Registry.as_str() {
        send::Form::Registry
    } else {
        out::misuse(Reason::Args, out::typed(&form_raw), out::Said::FormWord)
    };
    // The registry goes with the registry form: judged here, before any node is asked.
    let registry = a.one("registry").map(|x| chain::h20(&x));
    if registry.is_none() {
        out::misuse(Reason::Args, out::Subject::flag("registry"), out::Said::Missing);
    }
    let hashes: Vec<[u8; 32]> = a.many("hash").iter().map(|x| chain::h32(x)).collect();
    let calldata = a.one("calldata").map(|x| match hexfmt::decode(&x) {
        Some(b) => b,
        None => out::misuse(Reason::Args, out::Subject::flag("calldata"), out::Said::NotHex),
    });
    if hashes.is_empty() && calldata.is_none() {
        out::misuse(Reason::Args, out::Subject::flag("hash"), out::Said::NeedHashOrCalldata);
    }
    // The caller sets the wait: a fixed number would impose one block time on every chain.
    let wait = std::time::Duration::from_secs(a.u64_of("wait-secs").unwrap_or(90));
    // What this very anchoring sent before is asked about first, by its hashes (`sent`, the record kept in the
    // machine folder; `send::earlier`, the one rule the app's queue judges by too): included, it is answered as
    // included; held by the node, its receipt is awaited; either way nothing new is signed. A record that cannot
    // be placed or read, or a node that cannot say where it stands, signs nothing either: a transaction already
    // out is never sent a second time on a guess.
    let Some(from) = zikaron::cryptox::address_of_privkey(&key) else { out::misuse(Reason::Key, out::Subject::flag("key"), out::Said::KeyOutOfRange) };
    let dir = match send::target(form, registry, &hashes, calldata.clone(), from) {
        Ok((to, data)) => sent::machine().map(|m| sent::place(&m, chain_id, &from, &to, &data)),
        Err(t) => Err(format!("{t:?}")),
    };
    let dir = match dir {
        Ok(d) => d,
        Err(said) => return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&said))]),
    };
    // The record is sealed under a key derived from this sending key (`sent::Seal`): this command reads it again.
    let seal = sent::Seal::of(&key, &dir);
    let before = match sent::read(&dir, &seal) {
        Ok(x) => x,
        Err(said) => return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&said))]),
    };
    // The node is asked which chain it serves before anything else is asked of it, signed or recorded (the record
    // of earlier sends is read first, on this machine alone), and judged by the one judgement the desk's sends take
    // (`scan::serves_another`): a node known to serve another chain than `--endpoint` gives is refused by name
    // (`E_UNREACHABLE`, `token` `E_CHAIN_ID`, as `scan` names it), and nothing is signed, sent or recorded. A node
    // whose answer does not come or does not read is not known to be wrong: what it answers next shows.
    let served = zikaron_anchor::patience::ask(&mut ep, "eth_chainId", &Value::Arr(Vec::new())).ok();
    if zikaron_anchor::scan::serves_another(served.as_ref().and_then(zikaron_anchor::scan::chain_served), chain_id).is_some() {
        let r = zikaron_anchor::scan::Refusal::ChainIdMismatch { declared: chain_id, served: served.as_ref().map(zikaron_anchor::wire::write).unwrap_or_default() };
        return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&r.detail())), (Key::Token, s(r.code()))]);
    }
    // A transaction included with a status other than 1 will never anchor, as one void never will: the answer
    // says so (`E_TX_STATUS`), and the record marks what it holds void, so the next run sends the anchoring
    // afresh rather than answering that failure for ever.
    // The chain's answer stands whether or not the mark lands: a mark that cannot be written leaves the record as
    // it was, and the next run finds the same inclusion and tries the mark again.
    let answered = |tx: &[u8; 32], confirm: &send::Confirm| -> Answer {
        if matches!(confirm, send::Confirm::Included { status, .. } if *status != 1) {
            let _ = sent::read(&dir, &seal).and_then(|held| sent::void(&dir, &seal, &held));
        }
        sent_answer(tx, confirm, wait)
    };
    let mut nonce = None;
    if !before.is_empty() {
        match send::earlier(&mut ep, &from, &before) {
            send::Earlier::Included { tx, status, block_number } => return answered(&tx, &send::Confirm::Included { status, block_number }),
            send::Earlier::Held { tx } => {
                let c = send::confirm(&mut ep, &tx, wait);
                return answered(&tx, &c);
            }
            send::Earlier::Unread { tx, said } => return tx_unheard(&hexfmt::encode(&tx), &said),
            // No node holds them and their nonce is unused: signed again at that very nonce, so at most one of
            // them can ever be included.
            send::Earlier::Unused { nonce: n } => nonce = Some(n),
            // Void (their nonce used by another transaction, none included): said as void, nothing sent now, as
            // the desktop says it; the record marks them void, so the next run sends the anchoring afresh.
            send::Earlier::Void => {
                if let Err(said) = sent::void(&dir, &seal, &before) {
                    return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&said))]);
                }
                let last = before.last().map(|(_, h)| hexfmt::encode(h)).unwrap_or_default();
                return tx_void(&last);
            }
        }
    }
    // Anchored already, by whichever side: the registry's logs from this key, for these hashes, from the
    // registry's deployment block (`deploy::start_of`; block 0 for a registry no row names) to the head
    // (`send::on_chain`). Any hash the chain holds already: nothing is sent, each named. A chain that does not say
    // is no answer, and nothing is sent on a guess. Raw calldata names no registry log to ask by.
    // The same log question gives this key's latest anchor there: the transaction goes only once the head is
    // strictly later in time than that anchor's block (law §5.7; `zikaron_send::batch::await_fence`, the rule the
    // queue's batches take), waited for within bounds, so two anchors sent back to back never share a block time.
    let mut latest = None;
    if let (send::Form::Registry, Some(reg), None) = (form, registry, calldata.as_ref()) {
        match send::held(&mut ep, chain_id, &reg, &from, &hashes, zikaron_anchor::deploy::start_of(chain_id, &reg)) {
            Ok(h) if !h.found.is_empty() => {
                let first = h.found[0];
                let names: Vec<String> = h.found.iter().map(|f| hexfmt::encode(&f.hash)).collect();
                return on_chain(&names, &hexfmt::encode(&first.tx), first.block);
            }
            Ok(h) => latest = h.latest,
            Err(not) => return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&not.evidence()))]),
        }
    }
    if let Some(block) = latest {
        let after = match send::block_time(&mut ep, block) {
            Ok(t) => t,
            Err(t) => return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&format!("eth_getBlockByNumber {t:?}")))]),
        };
        let head = || send::head_of(&mut ep).and_then(|h| send::block_time(&mut ep, h));
        match zikaron_send::batch::await_fence(&[(chain_id, after)], head) {
            Ok(()) => {}
            Err(zikaron_send::batch::Fenced::Unread(t)) => return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&format!("{t:?}")))]),
            Err(zikaron_send::batch::Fenced::TooEarly { head_time, after }) => return too_early(&fence_detail(chain_id, head_time, after)),
        }
    }
    // The transaction is estimated before it is sent, by the rule the app takes (`send::estimate_gas`), and
    // carries the limit that estimate gives (`send::limit_for`). A call the endpoint refuses to estimate would
    // revert, and one estimated above the ceiling would run out of gas, either with the fee paid: neither is
    // broadcast. Its hash is landed in the record once it is signed and before it is broadcast: a hash that
    // cannot be landed sends nothing.
    let mut land = |n: u64, tx: &[u8; 32]| sent::land(&dir, &seal, n, tx);
    match send::anchor_landed(&mut ep, &key, chain_id, form, registry, &hashes, calldata, wait, nonce, &mut land) {
        Ok((sent, _limit)) => answered(&sent.tx, &sent.confirm),
        Err(send::NotSent::Gas(no)) => match no {
            send::NoGas::Refused(t) => {
                // A revert says what the contract said, read from the error's data (the reason stays the same).
                let why = match &t {
                    zikaron_anchor::rpc::Trouble::Node(e) if zikaron_anchor::said::refusal_of(e) == zikaron_anchor::said::Refusal::Reverted => {
                        zikaron_anchor::said::reverted(e).map(|r| format!(" \u{b7} {}", r.evidence())).unwrap_or_default()
                    }
                    _ => String::new(),
                };
                out::denied(Reason::GasRefused, vec![(Key::Detail, s(&format!("{t:?}{why}")))])
            }
            send::NoGas::OverCap(n) => out::denied(Reason::GasRefused, vec![(Key::Detail, s(&format!("{n} > {}", send::GAS_LIMIT)))]),
            // The endpoint never answered the question, refused it for its own reasons (the one table:
            // rate limited, no such method, credentials, wrong chain, an error without a numeric `code`, a
            // page at an HTTP status), or answered it in another shape: no answer about the call. The detail
            // names which, by that table.
            send::NoGas::Network(t) => {
                let said = match zikaron_anchor::said::refusal(&t) {
                    Some(r) => format!("{r:?}"),
                    None => format!("{t:?}"),
                };
                out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&said))])
            }
            send::NoGas::NotText(v) => out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&String::from_utf8_lossy(&zikaron::json::canon_bytes(&v))))]),
            send::NoGas::Unreadable(hex) => out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&hex))]),
        },
        Err(send::NotSent::Send(e)) => out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&format!("{e:?}")))]),
        // The node's answer to the nonce question, as it came, named by the question.
        Err(send::NotSent::Nonce(v)) => {
            let said = v.map(|v| String::from_utf8_lossy(&zikaron::json::canon_bytes(&v)).into_owned()).unwrap_or_default();
            out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&format!("eth_getTransactionCount: {said}")))])
        }
        // The hash could not be landed: nothing was broadcast.
        Err(send::NotSent::Land(said)) => out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&said))]),
        // The broadcast failed after the hash was landed: the bytes may be in a pool, so the answer carries the
        // hash, and a rerun asks about it before anything new is signed.
        Err(send::NotSent::Broadcast(tx, e)) => tx_unheard(&hexfmt::encode(&tx), &format!("{e:?}")),
    }
}

/// `anchor`'s answer for a transaction that went out, by where it stands: only "included with status 1" is
/// anchored (`zikaron/1` §9.1); the other three states are named, and the transaction hash is always present
/// because the bytes were broadcast.
fn sent_answer(tx: &[u8; 32], confirm: &zikaron_anchor::send::Confirm, wait: std::time::Duration) -> Answer {
    use zikaron_anchor::send::Confirm;
    let tx = hexfmt::encode(tx);
    match confirm {
        Confirm::Included { status: 1, block_number } => anchored(&tx, Some(*block_number)),
        // Included with a status other than 1: the chain answered "this failed". A negative answer.
        Confirm::Included { status, .. } => tx_failed(&tx, *status),
        // Not included by the deadline, or out of sight: the chain did not answer. (One endpoint is asked here,
        // so a split never comes; were it to, it is "not yet".)
        Confirm::NotYet | Confirm::Split { .. } => tx_not_yet(&tx, wait.as_secs()),
        Confirm::Unreachable(why) => tx_unheard(&tx, why),
    }
}

/// `anchor`'s answer when the chain already holds anchors of hashes it was to send, from this key through this
/// registry (`names`, the earliest in `tx` at `block`): nothing was sent. Built here only: the direct `anchor`, the
/// desktop's under `--home` and the credential's with `--ledger` all answer by it.
pub(crate) fn on_chain(names: &[String], tx: &str, block: u64) -> Answer {
    out::denied(Reason::OnChain, vec![(Key::BlockNumber, Value::Int(block)), (Key::Names, Value::Arr(names.iter().map(|n| s(n)).collect())), (Key::Tx, s(tx))])
        .telling(out::Said::OnChain.text().to_string())
}

/// `anchor`'s answer when the chain's head is not yet later in time than this key's latest anchor there, after the
/// bounded wait (law §5.7, `zikaron_send::batch::await_fence`): nothing was sent (exit 4: run again after the next
/// block). `detail` is the fence in machine form, `chainId=<n> headTime=<s> after=<s>`. Built here only: the direct
/// `anchor`, the desktop's under `--home` and the credential's with `--ledger` all answer by it.
pub(crate) fn too_early(detail: &str) -> Answer {
    out::unanswered(Reason::TooEarly, vec![(Key::Detail, s(detail))]).telling(out::pick(
        "链头时刻还没过这把钥上一笔锚的块时刻,这一次没有发;过一块再发".to_string(),
        "The chain has not yet passed the block time of this key's last anchor; nothing was sent. Send again after the next block".to_string(),
    ))
}

/// The fence's evidence in machine form, as [`too_early`] carries it in `detail`.
pub(crate) fn fence_detail(chain: u64, head_time: u64, after: u64) -> String {
    format!("chainId={chain} headTime={head_time} after={after}")
}

/// `anchor`'s answer when the switch leaves sending to the person on the desktop: nothing was sent, `count`
/// entries wait in the queue (exit 3). The desktop's under `--home` and the credential's with `--ledger` answer by
/// it.
pub(crate) fn queued(count: u64) -> Answer {
    out::partial(Reason::Queued, vec![(Key::Count, Value::Int(count))]).telling(out::Said::Queued.text().to_string())
}

/// `anchor`'s answers once the transaction went out, built here only (the command line's own sending, the
/// desktop's under `--home` and the credential's with `--ledger` all answer by these): included with status 1, at
/// that block.
pub(crate) fn anchored(tx: &str, block: Option<u64>) -> Answer {
    out::affirmed(vec![(Key::BlockNumber, block.map(Value::Int).unwrap_or(Value::Null)), (Key::Tx, s(tx))])
}

/// Included with another status: the chain said the call failed (a negative answer).
pub(crate) fn tx_failed(tx: &str, status: u64) -> Answer {
    out::denied(Reason::TxStatus, vec![(Key::Tx, s(tx)), (Key::State, Value::Int(status))])
}

/// Not in a block after `waited` seconds: no answer yet.
pub(crate) fn tx_not_yet(tx: &str, waited: u64) -> Answer {
    out::unanswered(Reason::TxNotYet, vec![(Key::Tx, s(tx)), (Key::Count, Value::Int(waited))])
}

/// Void: no node holds what was sent and its nonce was used by another transaction; it will never be included
/// (a negative answer about that transaction; nothing new was sent by this answer).
pub(crate) fn tx_void(tx: &str) -> Answer {
    out::denied(Reason::TxVoid, vec![(Key::Tx, s(tx))])
}

/// No node answered the receipt question within the wait: what was heard.
pub(crate) fn tx_unheard(tx: &str, detail: &str) -> Answer {
    out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(detail)), (Key::Tx, s(tx))])
}

fn scan(a: &Args) -> Answer {
    proxy_from(a);
    let fixtures = a.many("fixture");
    let endpoints_given = a.many("endpoint");
    // A home's own nodes: `--ledger` names a home the desktop keeps and neither `--endpoint` nor `--fixture` is
    // given; the nodes come from its settings (`scan_home`).
    let at_home = match a.one("ledger") {
        Some(at) if fixtures.is_empty() && crate::sealed::is_home(&at) => Some(at),
        _ => None,
    };
    if at_home.is_none() && fixtures.is_empty() == endpoints_given.is_empty() {
        out::misuse(Reason::Args, out::Subject::Flags(vec!["fixture", "endpoint"]), out::Said::OneOf);
    }
    if let Some(at) = &at_home {
        if a.one("basis").is_some() {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["basis", "ledger"]), out::Said::OneOf);
        }
        // The nodes `--endpoint` gives, else the home's own, with this machine's proxy unless `--proxy` was given.
        let given = if endpoints_given.is_empty() { Vec::new() } else { chain::endpoint_specs(&a.many_at("endpoint")) };
        return scan_home(at, given.is_empty() && a.one("proxy").is_none(), &given);
    }
    // A run over recordings reads no basis and no network: any of them given (once or more) is
    // misuse, never silently left unread.
    if !fixtures.is_empty() {
        for f in ["basis", "proxy", "ledger"] {
            if !a.many(f).is_empty() {
                out::misuse(Reason::Args, out::Subject::flag(f), out::Said::NotWithFixture);
            }
        }
    }
    let mut runs: Vec<(String, Value)> = Vec::new();
    let thin: Vec<u64>;
    let mut live: Option<(Vec<u8>, Vec<(u64, String)>)> = None;
    if !fixtures.is_empty() {
        // The offline endpoint rule: a recording is everything one endpoint said; the same recording twice is
        // one source.
        let mut distinct: Vec<String> = fixtures
            .iter()
            .map(|p| {
                std::fs::canonicalize(p)
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| p.clone())
            })
            .collect();
        distinct.sort();
        distinct.dedup();
        let mut chains: Vec<u64> = distinct.iter().flat_map(|p| chains_in(p)).collect();
        chains.sort_unstable();
        chains.dedup();
        thin = chains
            .into_iter()
            .filter(|c| distinct.iter().filter(|p| chains_in(p).contains(c)).count() < 2)
            .collect();
        for p in &fixtures {
            match chain::replay_fragment(p) {
                Ok(v) => runs.push((p.clone(), v)),
                Err(r) => return refused(r),
            }
        }
    } else {
        let specs = chain::endpoint_specs(&a.many_at("endpoint"));
        thin = chain::thin_chains(&specs);
        // The basis: the file `--basis` names.
        let basis = match (a.one("basis"), a.one("ledger")) {
            (Some(p), None) => chain::basis_bytes(&p),
            // A ledger folder that is no home's has no settings to declare a basis from.
            (None, Some(_)) => out::misuse(Reason::Args, out::Subject::flag("ledger"), out::Said::NotAHome),
            _ => out::misuse(Reason::Args, out::Subject::Flags(vec!["basis", "ledger"]), out::Said::OneOf),
        };
        for k in 0..chain::rounds(&specs) {
            match chain::live_fragment(&basis, &specs, k) {
                Ok((who, v)) => runs.push((who, v)),
                Err(r) => return refused(r),
            }
        }
        live = Some((basis, specs));
    }
    // When the core says "this is not a basis", the verb must not exit green.
    //
    // The scan first asks the core about the basis; a malformed basis gets no label, which is not a fragment
    // (no `anchors` / `basis`). Wrapping it as a fragment and exiting 0 would make a misspelled
    // basis look like a successful scan until assembly failed downstream with a different subject. So the
    // core's value goes out as a negative answer at once.
    for (_, v) in &runs {
        if v.member("basis").is_none() {
            return out::verbatim(Exit::Denied, v.clone());
        }
    }
    // The succession book, read on the chains of a live scan's basis with its nodes; a recording reaches no node.
    let book = match &live {
        Some((basis, specs)) => {
            let eps: Vec<zikaron_send::node::Endpoint> = specs.iter().map(|(c, u)| zikaron_send::node::Endpoint::at(*c, zikaron_send::node::NodeAddr::new(u.as_str()))).collect();
            book_read(&json::parse(basis).unwrap_or(Value::Null), &eps)
        }
        None => vec![(Key::Book, Value::Arr(Vec::new())), (Key::BookUnread, Value::Arr(runs.iter().map(|(p, _)| s(&format!("{p} NOT_ASKED"))).collect()))],
    };
    match zikaron_anchor::endpoints::agree_over(runs, thin) {
        Ok(reading) => out::affirmed(vec![
            (Key::Fragment, reading.fragment.clone()),
            (
                Key::SingleSource,
                Value::Bool(reading.single_source),
            ),
            (
                Key::SingleSourceChains,
                Value::Arr(
                    reading
                        .single_source_chains
                        .iter()
                        .map(|c| Value::Int(*c))
                        .collect(),
                ),
            ),
            (
                Key::Sources,
                Value::Arr(reading.sources.iter().map(|x| s(x)).collect()),
            ),
        ]
        .into_iter()
        .chain(book)
        .collect()),
        Err(d) => out::unanswered(
            Reason::EndpointsDisagree,
            vec![
                (
                    Key::Detail,
                    s(&format!("{} 份读数不一致", d.fragments.len())),
                ),
                (
                    Key::Sources,
                    Value::Arr(d.sources.iter().map(|x| s(x)).collect()),
                ),
            ],
        ),
    }
}

/// `scan --ledger` of a home the desktop keeps, as the desktop's self-audit reads it: the home's settings and nodes
/// read with the credential (`sealed::read`), or the nodes `--endpoint` gives (`given`), and, for the home's own nodes
/// when `--proxy` was not given (`their_proxy`), this machine's proxy for the command line as a send takes it. Every chain of the basis is read to its head as its nodes agree on it
/// (`zikaron_send::node::head_block`: a node too far behind the others is no head), the senders of its ledger
/// declared (`zikaron_glue::basis`), and the basis scanned by the agreed scan the desktop's self-audit and exit gate
/// run (`zikaron_send::agree::scan`): a round no node answered is named in `unanswered`, the rest compared. An
/// earlier chain whose head is not read is left out of the basis and named there too (a range not read is no empty
/// result, law §9.4); the anchoring chain not read is no answer. No chain or registry set is `E_SCAN E_NO_BASIS`; a
/// ledger folder that is not a home's has no settings to read (misuse, `--ledger`).
fn scan_home(at: &str, their_proxy: bool, given: &[(u64, String)]) -> Answer {
    use zikaron_send::node::Endpoint;
    if !crate::sealed::is_home(at) {
        out::misuse(Reason::Args, out::Subject::flag("ledger"), out::Said::NotAHome);
    }
    let r = match crate::sealed::read(at, now_secs()) {
        Ok(r) => r,
        Err(t) => return crate::sealed::refused(&t),
    };
    let ground = match r.ground() {
        Ok(g) => g,
        Err(t) => return crate::sealed::refused(&t),
    };
    let (Some(chain), Some(registry)) = (ground.chain_id, ground.registry) else {
        return out::unanswered(Reason::Scan, vec![(Key::Token, s("E_NO_BASIS")), (Key::Detail, s(at))]);
    };
    if their_proxy {
        match r.machine_settings() {
            Ok(cli) => zikaron_send::node::take_machine_route(cli.proxy.as_deref()),
            Err(t) => return crate::sealed::refused(&t),
        }
    }
    let senders = zikaron_glue::basis::senders_of(&r.items);
    let mut lanes: Vec<(u64, [u8; 20], u64)> = vec![(chain, registry, ground.from_block)];
    lanes.extend(ground.other_chains().into_iter().filter_map(|c| ground.window_of(c).map(|(reg, from)| (c, reg, from))));
    let (mut windows, mut eps, mut unanswered): (Vec<(u64, String, u64, u64)>, Vec<Endpoint>, Vec<Value>) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (c, reg, from)) in lanes.into_iter().enumerate() {
        let mine: Vec<Endpoint> = if given.is_empty() { crate::sealedsend::nodes_of(&ground, c) } else { given.iter().filter(|(x, _)| *x == c).map(|(x, u)| Endpoint::at(*x, zikaron_send::node::NodeAddr::new(u.as_str()))).collect() };
        // No node set for the anchoring chain is no answer, the nodes never said.
        if mine.is_empty() && i == 0 {
            return out::unanswered(Reason::Unreachable, vec![(Key::Detail, s(&format!("NO_ENDPOINT {c}")))]);
        }
        let head = if mine.is_empty() { Err(zikaron_send::Trouble::text(zikaron_send::Code::NoEndpoint, c.to_string())) } else { zikaron_send::node::head_block(&mine, c) };
        match head {
            Ok((h, _)) => {
                windows.push((c, hexfmt::encode(&reg), from, h.max(from)));
                eps.extend(mine);
            }
            Err(t) if i == 0 => return crate::sealedsend::chain_refused(&t, at),
            Err(t) => unanswered.push(s(&format!("chainId={c} {} {}", t.code.as_str(), crate::sealedsend::said(&t.why)))),
        }
    }
    let ws: Vec<zikaron_glue::basis::Window> = windows.iter().map(|(c, reg, f, t)| zikaron_glue::basis::Window { chain: *c, registry: reg, from_block: *f, to_block: *t, senders: &senders }).collect();
    let basis = json::canon_bytes(&zikaron_glue::basis::basis_of_all(&ws));
    match zikaron_send::agree::scan(&eps, &basis, &zikaron_send::Bare) {
        Ok(zikaron_send::agree::Scan::Basis(got)) => {
            unanswered.extend(got.unanswered.iter().map(|w| s(&crate::sealedsend::said(w))));
            let specs: Vec<(u64, String)> = eps.iter().map(|e| (e.chain, e.url.for_transport().to_string())).collect();
            let thin = chain::thin_chains(&specs);
            out::affirmed(vec![
                (Key::Fragment, got.fragment),
                (Key::SingleSource, Value::Bool(got.single_source)),
                (Key::SingleSourceChains, Value::Arr(thin.iter().map(|c| Value::Int(*c)).collect())),
                (Key::Sources, Value::Arr(eps.iter().map(|e| s(&format!("{}={}", e.chain, e.url.said()))).collect())),
                (Key::Unanswered, Value::Arr(unanswered)),
            ]
            .into_iter()
            .chain(book_read(&json::parse(&basis).unwrap_or(Value::Null), &eps))
            .collect())
        }
        Ok(zikaron_send::agree::Scan::NoLabel { report, .. }) => out::verbatim(Exit::Denied, report),
        Err(t) => crate::sealedsend::chain_refused(&t, at),
    }
}

/// The succession book read for a scan's basis (`zikaron_send::recipient::book_current`, the one reading a package's
/// recipient key and the desktop's grant check take): for each sender the basis declares, the key in office the book
/// names on a chain of the basis that has a book row, when it is another key (`book`: `root`, `key`); the chains whose
/// book was not read, each named (`bookUnread`). A grant check given this reading judges a copy of an issuer's ledger
/// that lacks that key as behind the book (`zikaron_glue::book::under_book`).
fn book_read(basis: &Value, eps: &[zikaron_send::node::Endpoint]) -> Vec<(Key, Value)> {
    use zikaron_send::recipient::Net;
    let chains = basis.member("chains").and_then(Value::as_arr).cloned().unwrap_or_default();
    let mut nets: Vec<Net> = Vec::new();
    let mut senders: Vec<String> = Vec::new();
    for c in &chains {
        let (Some(Value::Int(chain)), Some(reg)) = (c.member("chainId"), c.member("registries").and_then(Value::as_arr).and_then(|r| r.first()).and_then(Value::as_str).and_then(zikaron_seal::identities::address)) else { continue };
        let from_block = match c.member("fromBlock") {
            Some(Value::Int(n)) => *n,
            _ => 0,
        };
        nets.push(Net { chain: *chain, registry: reg, from_block, nodes: eps.iter().filter(|e| e.chain == *chain).map(|e| e.url.clone()).collect() });
        senders.extend(c.member("senders").and_then(Value::as_arr).cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(str::to_ascii_lowercase)));
    }
    senders.sort();
    senders.dedup();
    let (mut rows, mut unread): (Vec<Value>, Vec<String>) = (Vec::new(), Vec::new());
    for root in &senders {
        let Some(r) = zikaron_seal::identities::address(root) else { continue };
        let (key, missed) = zikaron_send::recipient::book_current(&r, &nets);
        if let Some(k) = key {
            rows.push(Value::Obj(vec![(Key::InOffice.as_str().to_string(), s(&hexfmt::encode(&k))), (Key::Root.as_str().to_string(), s(&hexfmt::encode(&r)))]));
        }
        unread.extend(missed);
    }
    unread.sort();
    unread.dedup();
    vec![(Key::Book, Value::Arr(rows)), (Key::BookUnread, Value::Arr(unread.iter().map(|x| s(x)).collect()))]
}

fn chains_in(path: &str) -> Vec<u64> {
    use zikaron_anchor::wire::{self, Body};
    let b = args::slurp(path);
    let Some(fx) = wire::parse(&b) else {
        out::misuse(Reason::Unreadable, out::typed(path), out::Said::NotJson)
    };
    let mut out_ids = Vec::new();
    if let Some(w) = fx.member("rpc") {
        if let Body::Obj(chains) = &w.body {
            for (cid, _) in chains {
                if let Ok(id) = cid.parse::<u64>() {
                    out_ids.push(id);
                }
            }
        }
    }
    out_ids
}

// Audit and readings.

/// An audit input: the raw bytes of the caller's file, or assembled from ledger and fragment.
fn audit_input(a: &Args) -> Result<Value, Answer> {
    audit_read(a).map(|r| r.input)
}

/// What an audit reads: its input and, for a ledger read from a place, the root, the byte strings and the fragment
/// it was assembled from.
struct AuditRead {
    input: Value,
    pile: Option<(String, Vec<Vec<u8>>, Value)>,
}

fn audit_read(a: &Args) -> Result<AuditRead, Answer> {
    if let Some(p) = a.one("input") {
        // The raw bytes go to the core unchanged, so it reads exactly what it must refuse; this layer neither
        // rewrites nor recanonicalizes them.
        let bytes = args::slurp(&p);
        return match json::parse_tests_1_3(&bytes) {
            Ok(v) => Ok(AuditRead { input: v, pile: None }),
            Err(_) => Err(out::verbatim(Exit::Denied, zikaron::v2::audit::no_label())),
        };
    }
    let items = match ledger::read_any(&a.need("ledger"), now_secs()) {
        Ok(x) => x,
        Err(r) => return Err(read_refused(r)),
    };
    let root = match a.one("root") {
        Some(x) => x,
        None => match ledger::root_of(&items) {
            Ok(x) => x,
            Err(r) => return Err(out::denied(r, vec![])),
        },
    };
    let fragment = match a.one("fragment") {
        Some(p) => {
            let v = args::slurp_json(&p);
            // A reading wraps the fragment in `fragment`; a bare fragment is accepted too.
            v.member(Key::Fragment.as_str()).cloned().unwrap_or(v)
        }
        None => book::empty_fragment(),
    };
    match zikaron_anchor::input::assemble(&fragment, &root, &ledger::pile_hex(&items)) {
        Some(v) => Ok(AuditRead { input: v, pile: Some((root, items, fragment)) }),
        None => Err(out::denied(Reason::Fragment, vec![])),
    }
}

fn audit_verb(a: &Args) -> Answer {
    let AuditRead { input, pile } = match audit_read(a) {
        Ok(v) => v,
        Err(ans) => return ans,
    };
    // `--out`: the audit input this pass assembled (contract 11, its four members, in canonical bytes; the same
    // shape `zka audit-input` prints) lands at that path before the core reads it, whatever the label, so a
    // cross-ledger `chain-check` can take it as a hop's input. Landing goes the one way files land
    // (`zikaron_glue::landing`): an existing name is refused, nothing is overwritten.
    if let Some(p) = a.one("out") {
        if let Err(t) = zikaron_glue::landing::land_bytes(std::path::Path::new(&p), &json::canon_bytes(&input)) {
            return out::denied(Reason::Ledger, vec![(Key::Detail, said_detail(t.code(), t.said())), (Key::Path, s(t.subject()))]);
        }
    }
    // A `zikaron/1` ledger that has not moved (someone's old archive: a 0.1.x ledger folder or record package) is
    // read under the law it was written in, by the frozen `zikaron/1` core, as the one ledger reading reads it
    // (`book::read_under`, form `Old`): that core's report, its label read in this law's order for the exit code.
    if let Some((root, items, fragment)) = &pile {
        if let Ok(l) = book::read_under(root, items, fragment) {
            if let (book::Form::Old, Some(report)) = (l.form, l.old_report) {
                return out::verbatim(label_exit(l.label), report);
            }
        }
    }
    // Every other ledger: the `zikaron/2` audit (law §8.6), which reads a ledger continued from `zikaron/1` as two
    // segments with the old one's report in `continues`: the report passes through unchanged (its byte shape belongs
    // to the core); the label only sets the exit code.
    match zikaron::v2::audit::audit_full(&input) {
        Some(o) => out::verbatim(label_exit(o.label), o.report),
        None => out::verbatim(Exit::Denied, zikaron::v2::audit::no_label()),
    }
}

/// Label to exit code. GAPS and UNPROVEN are neither green nor red: exit 3.
fn label_exit(l: Label) -> Exit {
    match l {
        Label::Complete => Exit::Affirmed,
        Label::Gaps | Label::Unproven => Exit::Partial,
        Label::BrokenChain => Exit::Denied,
    }
}

/// The issuer's audit input, when a ledger or an input is named (`None` otherwise: the checks that need it are
/// UNKNOWN).
fn input_given(a: &Args) -> Result<Option<Value>, Answer> {
    if a.one("input").is_none() && a.one("ledger").is_none() {
        return Ok(None);
    }
    audit_input(a).map(Some)
}

fn check_grant(a: &Args) -> Answer {
    let grant = match grant_of(&args::slurp(&a.need("grant"))) {
        Ok(g) => g,
        Err(ans) => return ans,
    };
    let input = match input_given(a) {
        Ok(i) => i,
        Err(ans) => return ans,
    };
    // A copy of the issuer's ledger behind the succession book is no ledger to judge from (`book::under_book`, the
    // desktop's too); then the six checks, read under the law the grant and its ledger name
    // (`zikaron_glue::book::grant_check`, the desktop's too).
    let keys = book_keys(a);
    let input = book::under_book(input.as_ref(), book_key(&keys, &grant, input.as_ref()).as_deref());
    let value = book::grant_check(&grant, input, a.now());
    out::verbatim(verdict_exit(&value), value)
}

/// The succession book's keys in office, by root, as the readings given say them (`scan`'s `book` rows): the reading
/// `--fragment` names, when it is one, and each `--book`. None given: none, and every copy is read as it is.
fn book_keys(a: &Args) -> Vec<(String, String)> {
    let bare = |k: &str| k.trim().trim_start_matches("0x").to_ascii_lowercase();
    let mut out = Vec::new();
    for p in a.one("fragment").into_iter().chain(a.many("book")) {
        let v = args::slurp_json(&p);
        for r in v.member(Key::Book.as_str()).and_then(Value::as_arr).cloned().unwrap_or_default() {
            if let (Some(root), Some(key)) = (r.member(Key::Root.as_str()).and_then(Value::as_str), r.member(Key::InOffice.as_str()).and_then(Value::as_str)) {
                out.push((bare(root), bare(key)));
            }
        }
    }
    out
}

/// The book's key in office for the ledger a grant is judged against: its issuer's root as the desktop names it (the
/// input's `root`, else the grant's `ledger`, else its author).
fn book_key(keys: &[(String, String)], grant: &[u8], input: Option<&Value>) -> Option<String> {
    let bare = |k: &str| k.trim().trim_start_matches("0x").to_ascii_lowercase();
    let root = input.and_then(|i| i.member("root")).and_then(Value::as_str).map(str::to_string).or_else(|| {
        book::check(grant).ok().map(|e| e.body.member("ledger").and_then(Value::as_str).map(str::to_string).unwrap_or(e.author))
    })?;
    keys.iter().find(|(r, _)| *r == bare(&root)).map(|(_, k)| format!("0x{k}"))
}

/// The exit code of a check's result object, by its verdict.
pub(crate) fn verdict_exit(value: &Value) -> Exit {
    match value.member(zikaron_kit::tokens::Key::Verdict.as_str()).and_then(|x| x.as_str()) {
        Some(x) if x == CheckVerdict::Green.as_str() => Exit::Affirmed,
        Some(x) if x == CheckVerdict::Partial.as_str() => Exit::Partial,
        _ => Exit::Denied,
    }
}

/// The grant to check from what `--grant` holds: entry bytes as they are; a grant package or a grant file of 0.1.x
/// (the app's single-file bundle, recognized by its start) opened by the one reading the app uses
/// (`zikaron_glue::grantfile`), and the grant it is for is its chain's last hop. One that does not open is refused
/// by name ([`grant_file_refused`]); nothing is checked.
fn grant_of(bytes: &[u8]) -> Result<Vec<u8>, Answer> {
    if !zikaron_glue::container::is_container(bytes) {
        return Ok(bytes.to_vec());
    }
    match zikaron_glue::grantfile::open(bytes) {
        Ok(o) => o.hops.last().cloned().ok_or_else(|| out::denied(Reason::GrantFile, vec![(Key::Token, s("E_GRANT_FILE_CODE"))])),
        Err(r) => Err(grant_file_refused(r)),
    }
}

/// A grant package (or a grant file of 0.1.x) that does not open, refused by name: `E_GRANT_FILE` with the refusing
/// layer's token (the bundle shape's code, the kit law verdict, a grant file's own two names, a badge token, or a
/// grant package's verdict by its legal name, kit/2 §5.2) and what it names.
pub(crate) fn grant_file_refused(r: zikaron_glue::grantfile::Refused) -> Answer {
    use zikaron_glue::grantfile::Refused;
    let ms = match r {
        Refused::Shape(b) => vec![(Key::Token, s(b.code())), (Key::Detail, s(&b.subject()))],
        Refused::Kit(verdict, subject) => {
            let mut m = vec![(Key::Token, s(&verdict))];
            if let Some(x) = subject {
                m.push((Key::Detail, s(&x)));
            }
            m
        }
        Refused::NoCode(at) => vec![(Key::Token, s("E_GRANT_FILE_CODE")), (Key::Detail, s(&at))],
        Refused::Code(r) => vec![(Key::Token, s(r.token.as_str()))],
        Refused::Uncarried(id) => vec![(Key::Token, s("E_GRANT_FILE_CHAIN")), (Key::EntryId, s(&id))],
        // A grant package's own verdict, by its legal name (`zikaron.kit/2` §5.2), with the hop or path it names.
        Refused::Package(token, subject) => grant_package_refusal(&token, subject.as_deref()),
    };
    out::denied(Reason::GrantFile, ms)
}

fn grant_package_refusal(token: &str, subject: Option<&str>) -> Vec<(Key, Value)> {
    use zikaron_kit::v2::tokens::GpToken;
    let mut m = vec![(Key::Token, s(token))];
    match subject {
        Some(x) if token == GpToken::Uncarried.as_str() => m.push((Key::EntryId, s(x))),
        Some(x) if token == GpToken::Content.as_str() || token == GpToken::Terms.as_str() => m.push((Key::Path, s(x))),
        _ => {}
    }
    m
}

fn chain_check(a: &Args) -> Answer {
    // A hop is `<grant file>` or `<grant file>=<audit input file>`.
    //
    // Hops without their own input use the input assembled from `--ledger` (or `--input`) when given: a chain
    // often lives in one ledger, and requiring one identical input file per hop invites mistakes.
    let shared: Option<Value> = match input_given(a) {
        Ok(v) => v,
        Err(ans) => return ans,
    };
    let mut loaded: Vec<(Vec<u8>, Option<Value>)> = Vec::new();
    for spec in a.many("hop") {
        let (g, input) = match spec.split_once('=') {
            Some((g, i)) => {
                let bytes = args::slurp(i);
                match json::parse_tests_1_3(&bytes) {
                    Ok(v) => (g.to_string(), Some(v)),
                    Err(_) => out::misuse(Reason::Unreadable, out::typed(i), out::Said::NotLawJson),
                }
            }
            None => (spec.clone(), shared.clone()),
        };
        loaded.push((args::slurp(&g), input));
    }
    // Each hop's copy of its issuer's ledger, read under the succession book as a single grant's is.
    let keys = book_keys(a);
    let loaded: Vec<(Vec<u8>, Option<Value>)> = loaded
        .into_iter()
        .map(|(g, input)| {
            let read = book::under_book(input.as_ref(), book_key(&keys, &g, input.as_ref()).as_deref()).cloned();
            (g, read)
        })
        .collect();
    let value = book::chain_check(&loaded, a.now());
    out::verbatim(verdict_exit(&value), value)
}

// Documents and payloads.

fn badge_verb(a: &Args) -> Answer {
    let encode = a.many("encode");
    let decode = a.one("decode");
    if encode.is_empty() == decode.is_none() {
        out::misuse(Reason::Args, out::Subject::Flags(vec!["encode", "decode"]), out::Said::OneOf);
    }
    if !encode.is_empty() {
        let entries: Vec<Vec<u8>> = encode.iter().map(|p| args::slurp(p)).collect();
        return match badge::badge_encode(&entries) {
            Ok(payload) => out::affirmed(vec![
                (Key::Payload, s(&payload)),
                (Key::State, s(BADGE_OK)),
            ]),
            Err(r) => out::denied(
                Reason::Badge,
                vec![
                    (
                        Key::Index,
                        match r.index {
                            Some(i) => Value::Int(i as u64),
                            None => Value::Null,
                        },
                    ),
                    (Key::Token, s(r.token.as_str())),
                ],
            ),
        };
    }
    let payload = args::slurp(&decode.unwrap_or_default());
    match badge::badge_decode(&payload) {
        Ok(entries) => out::affirmed(vec![
            (Key::Count, Value::Int(entries.len() as u64)),
            (
                Key::Entries,
                Value::Arr(entries.iter().map(|e| s(&e.id_hex())).collect()),
            ),
            (Key::State, s(BADGE_OK)),
        ]),
        Err(r) => out::denied(
            Reason::Badge,
            vec![
                (
                    Key::Index,
                    match r.index {
                        Some(i) => Value::Int(i as u64),
                        None => Value::Null,
                    },
                ),
                (Key::Token, s(r.token.as_str())),
            ],
        ),
    }
}

// Kits and showing entries.

/// The form `--as` names a kit in (`file` or `folder`); without it, one file.
fn form_of(a: &Args) -> kitout::Form {
    match a.one("as") {
        None => kitout::Form::File,
        Some(w) => kitout::Form::of(&w).unwrap_or_else(|| out::misuse(Reason::Args, out::Subject::flag("as"), out::Said::AsWord)),
    }
}

/// `--originals`: a home's chosen records' originals go in unless it is `none`, its one word; any other word is
/// misuse. Judged here for both ways a home is named (`--ledger`, and `--home` before the desktop is asked).
pub(crate) fn originals_wanted(a: &Args) -> bool {
    match a.one("originals").as_deref() {
        None => true,
        Some("none") => false,
        Some(_) => out::misuse(Reason::Args, out::Subject::flag("originals"), out::Said::OriginalsWord),
    }
}

fn kit_export(a: &Args) -> Answer {
    let at = a.need("ledger");
    let form = form_of(a);
    let out_dir = a.need("out");
    // Whom the one file is sealed to, and where an address's key is looked for: arguments, judged before anything
    // is read.
    let at_home = crate::sealed::is_home(&at);
    // A plain ledger folder has no index of signed files: its originals are each given with `--file`.
    if !at_home && a.one("originals").is_some() {
        out::misuse(Reason::Args, out::Subject::flag("originals"), out::Said::OriginalsHomeOnly);
    }
    let with_originals = originals_wanted(a);
    let to = seal_to(a);
    let seek = seek_of(a, to, at_home);
    // A home the desktop keeps sealed is read with the credential, as every read of it is (`sealed::read`).
    let (items, home) = if at_home {
        match crate::sealed::read(&at, now_secs()) {
            Ok(r) => (r.items.clone(), Some(r)),
            Err(t) => return crate::sealed::refused(&t),
        }
    } else {
        let dir = match ledger::open(&at) {
            Ok(d) => d,
            Err(t) => return ledger_trouble(&t),
        };
        match ledger::pile(&dir) {
            Ok(x) => (x, None),
            Err(t) => return ledger_trouble(&t),
        }
    };
    // The ledger's root entry (its first genesis's id, `book::root_entry`): which of this machine's signed files are
    // this ledger's.
    let root = book::root_entry(&items).map(|e| e.id_hex()).unwrap_or_default();
    let wanted = a.many("entry");
    let entries: Vec<Vec<u8>> = if wanted.is_empty() {
        items
    } else {
        // An unmatched id must not silently become "zero entries": an empty kit would get a valid seal. Ids
        // are recognized in one spelling rule (bare and `0x`-prefixed are the same id), and named ids that
        // are not found are reported as a refusal.
        let asked: Vec<String> = wanted.iter().map(|x| entry_id_form(x)).collect();
        let items_all = items.clone();
        let picked: Vec<Vec<u8>> = items
            .into_iter()
            .filter(|b| asked.contains(&hexfmt::encode(&book::entry_id(b))))
            .collect();
        let have: Vec<String> = picked
            .iter()
            .map(|b| hexfmt::encode(&book::entry_id(b)))
            .collect();
        let missing: Vec<Value> = asked
            .iter()
            .filter(|x| !have.contains(x))
            .map(|x| s(x))
            .collect();
        if !missing.is_empty() {
            return out::denied(Reason::EntryAbsent, vec![(Key::Names, Value::Arr(missing))]);
        }
        // Named choices pass the revocation closure rule too: naming a grant brings its revocations into the
        // kit. The rule lives in `zikaron_glue::select`; this calls the same selector.
        let mut picked = picked;
        let closure = zikaron_glue::select::choose(
            &items_all,
            &zikaron_glue::select::Selection { ids: asked.clone(), ..Default::default() },
        );
        for b in closure.items {
            if !picked.contains(&b) {
                picked.push(b);
            }
        }
        picked
    };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut contents: Vec<String> = Vec::new();
    for spec in a.many("file") {
        // `<kit path>=<disk path>`: kit paths contain no `=` (`zikaron.kit/1`), so the split is at the first one.
        let (kit_path, src) = match spec.split_once('=') {
            Some(x) => x,
            None => out::misuse(Reason::Args, out::typed(&spec), out::Said::FileShape),
        };
        files.push((kit_path.to_string(), args::slurp(src)));
        contents.push(kit_path.to_string());
    }
    // The manifest's `root` (kit/2 §4.3): `--root` when given, else the root the ledger names.
    let ledger_root = a.one("root").or_else(|| book::root_of(&entries).ok());
    let mut bundle = kitout::Bundle {
        entries,
        files,
        contents,
        root: ledger_root,
        note: a.one("note").unwrap_or_default(),
        ..Default::default()
    };
    // From a home: the chosen records' originals as the desktop takes them, and the note's anchoring line.
    let taken = match &home {
        Some(r) => match from_home(r, &root, &mut bundle, with_originals) {
            Ok(x) => Some(x),
            Err(answer) => return answer,
        },
        None => None,
    };
    // The recipient's key: given, or an address's found on chain (its own proof); every refusal leaves zero bytes
    // written.
    let key = match (to, seek) {
        (None, _) => None,
        (Some(SealTo::Key(k)), _) => Some(k),
        (Some(SealTo::Address(addr)), Some(seek)) => match key_by(seek, &addr, home.as_ref(), a.one("proxy").is_some()) {
            Ok(k) => Some(k),
            Err(answer) => return answer,
        },
        (Some(SealTo::Address(_)), None) => None,
    };
    // From a home: the exit gate the desktop's exports pass, as the last step before the package lands.
    if let Some(r) = &home {
        if let Err(answer) = crate::sealedsend::export_gate(r) {
            return answer;
        }
    }
    let out_path = std::path::Path::new(&out_dir);
    let landed = match key {
        None => kitout::export(out_path, bundle, form).map_err(|t| kit_out_refused(&t)),
        // Sealed: the plain one file laid out in a folder of its own and sealed into `--out`, the sealed layer's one
        // way for both ends (`zikaron_seal::addressed::seal_out`).
        Some(k) => {
            use zikaron_seal::addressed::Sealing;
            match zikaron_seal::addressed::seal_out(&k, out_path, |plain| kitout::export(plain, bundle, kitout::Form::File)) {
                Ok((l, _)) => Ok(l),
                Err(Sealing::Lay(t)) => Err(kit_out_refused(&t)),
                Err(Sealing::Land(t)) => Err(kit_out_refused(&kitout::Trouble::from(t))),
                Err(Sealing::Refused(r)) => Err(out::denied(Reason::Ledger, vec![(Key::Detail, said_detail("E_IO", Some(r.tail()))), (Key::Path, s(&out_dir))])),
            }
        }
    };
    let sealed = key.is_some();
    match landed {
        Ok(l) => {
            let written = kit_written(&l.dropped, l.entries as u64, l.files as u64, &l.kit_id, &out_dir);
            let written = match taken {
                Some((originals, left_out)) => written.with(vec![
                    (Key::Originals, Value::Arr(originals.iter().map(|x| s(x)).collect())),
                    (Key::LeftOut, Value::Arr(left_out.iter().map(|x| s(x)).collect())),
                ]),
                None => written,
            };
            listed_plain(written, home.as_ref(), sealed, zikaron_seal::exports::Kind::Kit, out_path)
        }
        Err(answer) => answer,
    }
}

/// A plain package exported from a home, listed for the clean-up as the desktop lists its own
/// (`sealed::Reading::list_export`); a sealed one, or one from a plain ledger folder, is not. A listing that fails is
/// said on stderr: the package stays written, and the answer says so.
pub(crate) fn listed_plain(written: Answer, home: Option<&crate::sealed::Reading>, sealed: bool, kind: zikaron_seal::exports::Kind, path: &std::path::Path) -> Answer {
    match home {
        Some(r) if !sealed => match r.list_export(kind, path, now_secs()) {
            Ok(()) => written,
            Err(t) => written.telling(format!("{}: {}", out::say(NOT_LISTED.0, NOT_LISTED.1), t.tail)),
        },
        _ => written,
    }
}

/// A plain export written but not listed for the clean-up: what is said.
const NOT_LISTED: (&str, &str) = ("明文包已写,但没有登进本机的导出清单,清理看不到它", "The plain package was written but not listed for clean-up");

/// A kit output failure as `kit-export` answers it, read from the kit output crate's error in one place: when the
/// kit core judges a kit invalid, `state` is the `zikaron.kit/1` verdict and `detail` its subject; disk failures
/// carry `path`.
pub(crate) fn kit_out_refused(t: &kitout::Trouble) -> Answer {
    match (t.verdict(), t.path()) {
            (Some(v), _) => out::denied(
                Reason::Kit,
                vec![
                    (
                        Key::Detail,
                        match t.subject().split_once(':') {
                            Some((_, subj)) if !subj.is_empty() => s(subj),
                            _ => Value::Null,
                        },
                    ),
                    (Key::State, s(v)),
                ],
            ),
            (None, Some(p)) => match t.said() {
                // A disk operation failed: what the system said is in `detail`.
                Some(w) => out::denied(Reason::Ledger, vec![(Key::Detail, said_detail(t.code(), Some(w))), (Key::Path, s(p))]),
                None => out::denied(Reason::Ledger, vec![(Key::Path, s(p))]),
            },
            _ => out::denied(Reason::Ledger, vec![(Key::Detail, s(&t.subject()))]),
    }
}

/// Whom `kit-export` seals its one file to: an address (`--to`), its key looked for on chain, or a key (`--to-key`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SealTo {
    Address([u8; 20]),
    Key([u8; 33]),
}

/// Whom `kit-export` seals to, judged as arguments before anything is read, on every road (the desktop's door
/// too, `desk::read_args`): both ways given, or either with `--as folder`, is misuse in the words of the addressed
/// package's one table (`zikaron_seal::addressed::words`); an address not in its form, or a key that is not a point
/// of the curve (`zikaron_seal::addressed::key_text`, both ends' one reading), is misuse naming its flag. None given,
/// the package is not sealed.
pub(crate) fn seal_to(a: &Args) -> Option<SealTo> {
    let (to, key) = (a.one("to"), a.one("to-key"));
    let flag = match (&to, &key) {
        (None, None) => return None,
        (Some(_), Some(_)) => out::misuse(Reason::Args, out::Subject::Flags(vec!["to", "to-key"]), out::Said::AddressedBoth),
        (Some(_), None) => "to",
        (None, Some(_)) => "to-key",
    };
    if a.one("as").as_deref().and_then(kitout::Form::of) == Some(kitout::Form::Folder) {
        out::misuse(Reason::Args, out::Subject::Flags(vec!["as", flag]), out::Said::AddressedFolder);
    }
    if let Some(t) = to {
        return match zikaron_seal::identities::address(&t) {
            Some(x) => Some(SealTo::Address(x)),
            None => out::misuse(Reason::Args, out::Subject::flag("to"), out::Said::Not20),
        };
    }
    match key.as_deref().and_then(zikaron_seal::addressed::key_text) {
        Some(k) => Some(SealTo::Key(k)),
        None => out::misuse(Reason::Args, out::Subject::flag("to-key"), out::Said::AddressedKeyShape),
    }
}

/// Where `kit-export --to` and `grant-package --to` look for the address's key.
pub(crate) enum Seek {
    /// A home's ledger: the home's network and this machine's read-only networks, with the home's nodes and this
    /// machine's proxy (`--proxy` given goes by it), as `scan --ledger` reads.
    Home,
    /// A plain ledger folder: the networks `--endpoint` gives, each chain's registry and start block from the known
    /// deployments table.
    Given(Vec<zikaron_send::recipient::Net>),
}

/// Where an address's key is looked for, judged as arguments: `--endpoint` and `--proxy` are taken only with
/// `--to` (misuse otherwise, naming the flag); a home's ledger reads its own networks and takes no `--endpoint`; a
/// plain ledger folder needs `--endpoint`, each chain one the known deployments table names
/// (`zikaron_anchor::deploy`; another is misuse naming the value by its place). The way out is set here
/// (`--proxy`, or the system's on a plain folder; a home without `--proxy` takes this machine's when its key is
/// sought, `key_by`).
fn seek_of(a: &Args, to: Option<SealTo>, at_home: bool) -> Option<Seek> {
    let endpoints = a.many_at("endpoint");
    let proxy_given = a.one("proxy").is_some();
    if !matches!(to, Some(SealTo::Address(_))) {
        for (flag, given) in [("endpoint", !endpoints.is_empty()), ("proxy", proxy_given)] {
            if given {
                out::misuse(Reason::Args, out::Subject::flag(flag), out::Said::OnlyWithTo);
            }
        }
        return None;
    }
    if at_home {
        if !endpoints.is_empty() {
            out::misuse(Reason::Args, out::Subject::flag("endpoint"), out::Said::HomeSettingsSay);
        }
        if proxy_given {
            proxy_from(a);
        }
        return Some(Seek::Home);
    }
    let specs = chain::endpoint_specs(&endpoints);
    for (at, spec) in &endpoints {
        let known = zikaron_anchor::rpc::endpoint_spec(spec).ok().map(|(c, _)| zikaron_anchor::deploy::ROWS.iter().any(|r| r.chain_id == c));
        if known != Some(true) {
            out::misuse(Reason::Args, out::unechoed_endpoint(*at, spec), out::Said::ChainNotDeployed);
        }
    }
    let mut nets = Vec::new();
    for c in chain::chains_of(&specs) {
        let Some((row, registry)) = zikaron_anchor::deploy::ROWS.iter().find(|r| r.chain_id == c).and_then(|r| Some((r, zikaron_seal::identities::address(r.registry)?))) else {
            out::misuse(Reason::Args, out::Subject::flag("endpoint"), out::Said::ChainNotDeployed);
        };
        let nodes = specs.iter().filter(|(x, _)| *x == c).map(|(_, u)| zikaron_send::node::NodeAddr::new(u.as_str())).collect();
        nets.push(zikaron_send::recipient::Net { chain: c, registry, from_block: row.from_block, nodes });
    }
    proxy_from(a);
    Some(Seek::Given(nets))
}

/// The key behind `address`, by the sender's one judgement for both ends (`zikaron_send::recipient::key_for`): on the
/// networks given; or on a home's network (none set is a network not read) and this machine's read-only networks,
/// each past its fingerprint gate, with the home's nodes, and this machine's proxy unless `--proxy` was given (set
/// already, `seek_of`). Not found: `E_ADDRESSED` with the table's code, exit 4 when some network was not read
/// through.
pub(crate) fn key_by(seek: Seek, address: &[u8; 20], home: Option<&crate::sealed::Reading>, proxy_given: bool) -> Result<[u8; 33], Answer> {
    use zikaron_send::recipient::Net;
    // The address is a ledger's root, and the key that opens is its key in office now (`zikaron.kit/2` §7.4), as a
    // ledger of that root held here says it (a home's road: this machine's identities and the home's kept packages).
    let held = match home {
        Some(r) => r.held_office(address).map_err(|t| crate::sealed::refused(&t))?,
        None => None,
    };
    let (nets, readonly, unread) = match (seek, home) {
        (Seek::Given(nets), _) => (nets, Vec::new(), Vec::new()),
        (Seek::Home, Some(r)) => {
            let ground = r.ground().map_err(|t| crate::sealed::refused(&t))?;
            if !proxy_given {
                let cli = r.machine_settings().map_err(|t| crate::sealed::refused(&t))?;
                zikaron_send::node::take_machine_route(cli.proxy.as_deref());
            }
            // A home's network with no chain set is no network to read (the sender's judgement counts it for nothing).
            let mut nets = Vec::new();
            if let (Some(chain), Some(registry)) = (ground.chain_id, ground.registry) {
                nets.push(Net { chain, registry, from_block: ground.from_block, nodes: crate::sealedsend::nodes_of(&ground, chain).into_iter().map(|e| e.url).collect() });
            }
            let readonly = r
                .read_networks()
                .map_err(|t| crate::sealed::refused(&t))?
                .into_iter()
                .map(|n| Net { chain: n.chain_id, registry: n.registry, from_block: n.from_block, nodes: n.nodes.iter().map(|u| zikaron_send::node::NodeAddr::new(u.as_str())).collect() })
                .collect();
            (nets, readonly, Vec::new())
        }
        (Seek::Home, None) => (Vec::new(), Vec::new(), Vec::new()),
    };
    // Else as the succession book says it on a network on offer, else the root itself; then that key looked for on
    // chain: both ends' one judgement (`zikaron_send::recipient::key_for_root`).
    zikaron_send::recipient::key_for_root(address, held, nets, &readonly, unread, zikaron_anchor::deploy::CODE_HASH).map(|(k, _)| k).map_err(|(why, words)| addressed_refused(why, &words))
}

/// A package addressed to one key that the one key given does not open: what is said.
pub const KEY_NOT_RECIPIENT: (&str, &str) = ("给出的钥不是这份记录包的接收方", "The key given is not this record package's recipient");

/// A record package addressed to one key, refused: `E_ADDRESSED` with the code of the addressed package's one table
/// (`token`, as the desktop spells it) and its evidence (`detail`, never a recipient), in that table's words; exit 4
/// for the one member that is no answer (`Why::unanswered`), 1 otherwise. Built here for every road this command
/// line opens or seals a package on.
pub(crate) fn addressed_refused(why: zikaron_seal::addressed::Why, evidence: &str) -> Answer {
    let members = vec![(Key::Token, s(why.code())), (Key::Detail, s(evidence))];
    let (zh, en) = why.words();
    let a = if why.unanswered() { out::unanswered(Reason::Addressed, members) } else { out::denied(Reason::Addressed, members) };
    a.telling(out::say(zh, en).to_string())
}

/// What a record package exported from a home takes besides its entries, as the desktop's export does: the
/// originals of its chosen records from this machine's index of signed files (`zikaron_seal::records`), each a
/// file still in place whose bytes match the record's `content`, named in the package as the desktop names them
/// (`zikaron_glue::kitnames`, renamed ones listed in its name table); the terms documents of its chosen grants
/// (`zikaron_seal::terms`); and the home's anchoring point as the note's last line (`zikaron_glue::anchoredon`,
/// from the home's settings). Returns the package paths of the originals taken and the paths of those left out
/// (gone, no longer the recorded bytes, or with a name that cannot be made kit-legal); both empty with
/// `with_originals` false (`--originals none`), when no original is looked for.
fn from_home(r: &crate::sealed::Reading, root: &str, b: &mut kitout::Bundle, with_originals: bool) -> Result<(Vec<String>, Vec<String>), Answer> {
    let rows = r.records().map_err(|t| crate::sealed::refused(&t))?;
    let chosen: Vec<String> = b
        .entries
        .iter()
        .filter_map(|x| book::check(x).ok())
        .filter(|e| zikaron_glue::recordcheck::work_of(e.kind, &e.body).is_some())
        .map(|e| e.id_hex())
        .collect();
    let (mut taken, mut left_out, mut contents): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    // Left out (`--originals none`): no chosen record is looked up, so none is taken or left out.
    let chosen = if with_originals { chosen } else { Vec::new() };
    for row in zikaron_seal::records::originals_for(&rows, root, &chosen) {
        let content = row.content.to_ascii_lowercase();
        if contents.contains(&content) {
            continue;
        }
        let bytes = match std::fs::read(&row.path) {
            Ok(x) if hexfmt::encode(&zikaron_glue::recording::content_of(&x)).eq_ignore_ascii_case(&content) => x,
            _ => {
                left_out.push(row.path.clone());
                continue;
            }
        };
        let name = std::path::Path::new(&row.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match zikaron_glue::kitnames::put_original(&name, bytes, b) {
            Ok(inside) => {
                contents.push(content);
                taken.push(inside);
            }
            Err(_) => left_out.push(row.path.clone()),
        }
    }
    // The terms documents kept when the chosen grants were signed travel with them, at their kept path, as the
    // desktop's export carries them.
    let grants: Vec<String> = b.entries.iter().filter_map(|x| book::check(x).ok()).filter(|e| e.kind == EntryType::Grant).map(|e| e.id_hex()).collect();
    for g in grants {
        if let Some((rel, doc)) = r.terms_of(&g).map_err(|t| crate::sealed::refused(&t))? {
            if !b.files.iter().any(|(p, _)| *p == rel) {
                b.files.push((rel, doc));
            }
        }
    }
    // The manifest names where the home anchors, and each entry's earliest anchor as the home's last self-audit read
    // it (kit/2 §4.3), as the desktop's export names them.
    let ground = r.ground().map_err(|t| crate::sealed::refused(&t))?;
    if let (Some(chain_id), Some(registry)) = (ground.chain_id, ground.registry) {
        b.anchored_on = Some(zikaron_glue::anchoredon::AnchoredOn { chain_id, from_block: ground.from_block, registry: hexfmt::encode(&registry) });
    }
    if let Some(a) = r.last_anchored().map_err(|t| crate::sealed::refused(&t))? {
        b.anchors = a.rows.into_iter().map(|(entry_id, (chain_id, tx))| zikaron_glue::pack::Anchor { entry_id, chain_id, tx }).collect();
    }
    Ok((taken, left_out))
}

/// `kit-export`'s affirmative answer, built here only (the command line's own export and the desktop's under
/// `--home` both answer by it).
pub(crate) fn kit_written(dropped: &[String], entries: u64, files: u64, kit_id: &str, path: &str) -> Answer {
    out::affirmed(vec![
        (Key::Dropped, Value::Arr(dropped.iter().map(|x| s(x)).collect())),
        (Key::Entries, Value::Int(entries)),
        (Key::Files, Value::Int(files)),
        (Key::KitId, s(kit_id)),
        (Key::Path, s(path)),
        (Key::State, s(KIT_OK)),
    ])
}

/// `kit-verify`: a record package, one file or a folder, record by record, with the same check the desktop's
/// verification uses (`zikaron_glue::recordcheck::records`): is each record's original the one it records
/// (`original`: `match`, `mismatch`, `missing`), and is it anchored on the chain read (`anchored`: `anchored` with
/// `firstAt`, `notAnchored`, or `unread` without `--fragment`). The package must pass the kit law first
/// (`verify_kit`; refused `E_KIT`). Every record holding is exit 0; an original that is not the one recorded is
/// `E_RECORDS` exit 1; otherwise a record not anchored, not read or without its original is `E_RECORDS` exit 3.
fn kit_verify(a: &Args) -> Answer {
    let at = a.need("kit");
    // Every argument is read before the package is read out, so no misuse exit leaves a folder behind.
    let fragment = a.one("fragment").map(|p| {
        let v = args::slurp_json(&p);
        v.member(Key::Fragment.as_str()).cloned().unwrap_or(v)
    });
    let given = std::path::Path::new(&at);
    let opened = match open_addressed(a, given) {
        Ok(o) => o,
        Err(answer) => return answer,
    };
    let p = opened.as_ref().map(|o| o.file.as_path()).unwrap_or(given);
    let unpacked = if zikaron_glue::container::is_container_at(p) {
        match zikaron_glue::read::unpack(p) {
            Ok(u) => Some(u),
            Err(b) => return out::denied(Reason::Kit, vec![(Key::Detail, s(&b.subject())), (Key::State, s(b.code()))]),
        }
    } else {
        None
    };
    let dir = unpacked.as_ref().map(|u| u.dir.as_path()).unwrap_or(p);
    let answer = records_of(dir, fragment.as_ref());
    drop(unpacked);
    let answer = match a.one("originals-to") {
        Some(to) => originals_to(answer, p, std::path::Path::new(&to)),
        None => answer,
    };
    drop(opened);
    answer
}

/// A package addressed to one key opened first, into a plain one-file package of its own (removed when the result
/// drops), by the first key offered that is its recipient: this machine's identities with the credential (`--ledger`
/// naming a home the desktop keeps), or the key given (`--key`, `--key-file`); one way, not both. `None` for a package
/// that is not addressed. No key opens it: refused by name, nothing opened kept. `kit-verify` and `grant-package`
/// open their packages here alike.
pub(crate) fn open_addressed(a: &Args, given: &std::path::Path) -> Result<Option<zikaron_seal::addressed::Opened>, Answer> {
    // The ways a package addressed to one key opens: this machine's identities with the credential (`--ledger`
    // naming a home the desktop keeps), or the key given (`--key`, `--key-file`); one way, not both.
    let ledger = a.one("ledger");
    let key_given = a.one("key").is_some() || a.one(args::KEY_FILE).is_some();
    if let Some(l) = &ledger {
        if key_given {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["key", args::KEY_FILE]), out::Said::SealedNoKey);
        }
        if !crate::sealed::is_home(l) {
            out::misuse(Reason::Args, out::Subject::flag("ledger"), out::Said::LedgerNotHome);
        }
    }
    let key = key_given.then(|| zikaron_seal::addressed::Bytes(a.key("key")));
    // A package addressed to one key is opened first, into a plain one-file package of its own (removed when this
    // returns), by the first key offered that is its recipient; that package is then verified, and its originals
    // taken, as any other. No key opens it: refused by name, nothing opened kept.
    let opened = if zikaron_glue::addressed::is_addressed_at(given) {
        // A seat passed over because its slot did not read may be the recipient: when no key offered opens the
        // package, its trouble is the answer, never "none of them is the recipient".
        let mut passed: Option<zikaron_seal::Trouble> = None;
        let keys: Vec<zikaron_seal::addressed::Bytes> = match (&ledger, key) {
            (Some(l), _) => match crate::sealed::identity_keys(l, now_secs()) {
                Ok((ks, p)) => {
                    passed = p;
                    ks.into_iter().map(zikaron_seal::addressed::Bytes).collect()
                }
                Err(t) => return Err(crate::sealed::refused(&t)),
            },
            (None, Some(k)) => vec![k],
            (None, None) => out::misuse(Reason::Args, out::Subject::Flags(vec!["key", "ledger", "home"]), out::Said::AddressedNeedsKey),
        };
        let lent: Vec<&dyn zikaron_seal::addressed::Recipient> = keys.iter().map(|k| k as &dyn zikaron_seal::addressed::Recipient).collect();
        match (zikaron_seal::addressed::open(given, &lent), passed) {
            (Ok(o), _) => Some(o),
            (Err(zikaron_seal::addressed::Refused::NotRecipient), Some(t)) => return Err(crate::sealed::refused(&t)),
            // The one key given (`--key`, `--key-file`) is not the recipient: said of that key, not of this machine's
            // identities, which were not asked.
            (Err(r @ zikaron_seal::addressed::Refused::NotRecipient), None) if ledger.is_none() => {
                let why = zikaron_seal::addressed::Why::NotRecipient;
                let members = vec![(Key::Token, s(why.code())), (Key::Detail, s(r.code()))];
                return Err(out::denied(Reason::Addressed, members).telling(out::say(KEY_NOT_RECIPIENT.0, KEY_NOT_RECIPIENT.1).to_string()));
            }
            (Err(r), _) => return Err(addressed_open_refused(&r)),
        }
    } else {
        None
    };
    Ok(opened)
}

/// Opening a package addressed to one key, refused: in the addressed package's one table (`addressed_refused`); a
/// disk or entropy failure, which has no code there, as unreadable with the system's words (`E_UNREADABLE`, exit 1,
/// `token` `IO`).
pub(crate) fn addressed_open_refused(r: &zikaron_seal::addressed::Refused) -> Answer {
    match zikaron_seal::addressed::Why::of(r) {
        Some(why) => addressed_refused(why, format!("{} {}", r.code(), r.tail()).trim()),
        None => out::denied(Reason::Unreadable, vec![(Key::Token, s(r.code())), (Key::Detail, s(r.tail()))]),
    }
}

/// `kit-verify --originals-to <folder>`: a package the kit law refuses gives nothing (its answer as it is);
/// otherwise its originals are taken out into the folder by the one way the desktop takes them
/// (`zikaron_glue::extract::take`: the package read again and judged, the matching originals placed all or nothing),
/// and the records' answer says under which names (`taken`) and where (`path`). Not taken, nothing is written and
/// the answer is `E_EXTRACT` with the refusal's code (`token`), the names it is about (`names`) and what it names
/// besides (`detail`), its words those of `zikaron_glue::extract::words`; a package that no longer passes when read
/// again is refused as the kit law refuses it.
pub(crate) fn originals_to(records: Answer, kit: &std::path::Path, to: &std::path::Path) -> Answer {
    if records.value.member(Key::Reason.as_str()).and_then(|v| v.as_str()) == Some(Reason::Kit.as_str()) {
        return records;
    }
    match zikaron_glue::extract::take(kit, to) {
        Ok((_, landed)) => with_taken(records, &landed.names, &to.display().to_string()),
        Err(r) => extract_refused(r),
    }
}

/// Taking originals out, refused: a package the kit law refuses as such; a single file that does not read; else
/// `E_EXTRACT` with the extraction's code, the names it is about, what it names besides, in its words.
pub(crate) fn extract_refused(r: zikaron_glue::extract::Refused) -> Answer {
    use zikaron_glue::extract::Refused;
    match r {
        Refused::Kit { verdict, subject } => kit_refused(&verdict, subject.as_deref()),
        Refused::Unpack { code, subject } => out::denied(Reason::Kit, vec![(Key::Detail, s(&subject)), (Key::State, s(&code))]),
        r => {
            let mut ms = vec![(Key::Token, s(&r.code()))];
            if !r.names().is_empty() {
                ms.push((Key::Names, Value::Arr(r.names().iter().map(|n| s(n)).collect())));
            }
            if let Some(d) = r.detail() {
                ms.push((Key::Detail, s(&d)));
            }
            let words = r.words().map(|(zh, en)| out::say(zh, en).to_string()).unwrap_or_default();
            out::denied(Reason::Extract, ms).telling(words)
        }
    }
}

/// The record verdicts of a record package folder (see [`kit_verify`]).
fn records_of(dir: &std::path::Path, fragment: Option<&Value>) -> Answer {
    // The package under the law its manifest names (`zikaron.kit/1` read only, `zikaron.kit/2` otherwise).
    let kit_id = match book::kit_verdict(dir) {
        Ok(id) => id,
        Err((verdict, subject)) => return kit_refused(&verdict, subject.as_deref()),
    };
    let items = match zikaron_glue::read::kit_entries(dir) {
        Ok(x) => x,
        Err(p) => return out::denied(Reason::Kit, vec![(Key::Detail, s(&p)), (Key::State, s(zikaron_kit::tokens::KitFailToken::Unreadable.as_str()))]),
    };
    let originals = zikaron_glue::recordcheck::originals_in_dir(dir);
    // The chain as the fragment reads it: the first anchors of the one reading of these entries under their root,
    // as the desktop reads them; none without a fragment, or when it does not read.
    let first = fragment.and_then(|f| book::read(&items, f).ok()).map(|r| r.first);
    let rows: Vec<zikaron_glue::door::Record> = zikaron_glue::recordcheck::records(&items, &originals, first.as_ref())
        .into_iter()
        .map(|r| zikaron_glue::door::Record { entry_id: r.id, content: r.content, original: r.original, chain: r.chain })
        .collect();
    records_answer(&kit_id, items.len() as u64, &rows)
}

/// A record package the kit law refuses: `E_KIT` with its verdict (`state`) and subject (`detail`). Built here for
/// both roads (the package read here, and the desktop's word through `--home`).
pub(crate) fn kit_refused(verdict: &str, subject: Option<&str>) -> Answer {
    let mut ms = vec![(Key::State, s(verdict))];
    if let Some(x) = subject {
        ms.push((Key::Detail, s(x)));
    }
    out::denied(Reason::Kit, ms)
}

/// The answer of `kit-verify` from the record facts (`zikaron_glue::recordcheck`, the one judge): the package's id,
/// how many entries it carries, each record's `entryId`, `content`, `original`, `anchored` and `firstAt`; exit 0
/// when every original matches and every record is anchored, `E_RECORDS` exit 1 when an original is not the one
/// recorded, `E_RECORDS` exit 3 otherwise. Built here for both roads (the package read here, and the desktop's facts
/// through `--home`), so the two cannot answer in two shapes.
pub(crate) fn records_answer(kit_id: &str, entries: u64, rows: &[zikaron_glue::door::Record]) -> Answer {
    use zikaron_glue::recordcheck::{OnChain, Original};
    let listed: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut ms = vec![
                (Key::EntryId.as_str().to_string(), s(&r.entry_id)),
                (Key::Content.as_str().to_string(), s(&r.content)),
                (Key::Original.as_str().to_string(), s(r.original.word())),
                (Key::Anchored.as_str().to_string(), s(r.chain.word())),
            ];
            if let Some(first_at) = r.chain.first_at() {
                ms.push((Key::FirstAt.as_str().to_string(), Value::Int(first_at)));
            }
            Value::Obj(ms)
        })
        .collect();
    let members = vec![(Key::KitId, s(kit_id)), (Key::Entries, Value::Int(entries)), (Key::Records, Value::Arr(listed))];
    if rows.iter().any(|r| r.original == Original::Mismatch) {
        out::denied(Reason::Records, members).telling(out::Said::RecordsNotAll.text().to_string())
    } else if rows.iter().all(|r| r.original == Original::Match && matches!(r.chain, OnChain::Anchored { .. })) {
        out::affirmed(members)
    } else {
        out::partial(Reason::Records, members).telling(out::Said::RecordsNotAll.text().to_string())
    }
}

/// The records' answer with the originals taken out: under which names (`taken`) and where (`path`).
pub(crate) fn with_taken(records: Answer, names: &[String], to: &str) -> Answer {
    records.with(vec![(Key::Taken, Value::Arr(names.iter().map(|n| s(n)).collect())), (Key::Path, s(to))])
}

/// The one rule for entry ids: strip at most one `0x`, then apply the storage crate's naming rule (64
/// lowercase hex; `EntryName` is its only constructor). Anything else is misuse, so `show` and `kit-export`
/// read the same bytes the same way.
pub(crate) fn entry_id_form(x: &str) -> String {
    let bare = x.strip_prefix("0x").unwrap_or(x);
    match zikaron_store::layout::EntryName::parse(bare) {
        Some(n) => format!("0x{}", n.as_str()),
        None => out::misuse(Reason::Args, out::typed(x), out::Said::EntryNotId),
    }
}

fn show(a: &Args) -> Answer {
    let bytes = match (a.one("path"), a.one("entry")) {
        (Some(p), None) => args::slurp(&p),
        (None, Some(id)) => {
            let form = entry_id_form(&id);
            // A mirror bundle, a record package (a folder or one file) or a home the desktop keeps sealed (with the
            // credential) is read by the read-only reading (`ledger::read_any`), and the entry is the one whose id
            // the core computes as `--entry`; not there is `E_ENTRY_ABSENT`.
            let at = a.need("ledger");
            let p = std::path::Path::new(&at);
            if zikaron_glue::mirror::is_bundle(p) || zikaron_glue::read::is_kit(p) || zikaron_glue::container::is_container_at(p) || zikaron_glue::addressed::is_addressed_at(p) || crate::sealed::is_home(&at) {
                let items = match ledger::read_any(&at, now_secs()) {
                    Ok(x) => x,
                    Err(r) => return read_refused(r),
                };
                match items.into_iter().find(|b| hexfmt::encode(&book::entry_id(b)) == form) {
                    Some(b) => b,
                    None => return out::denied(Reason::EntryAbsent, vec![(Key::EntryId, s(&form))]),
                }
            } else {
                let dir = match ledger::open(&at) {
                    Ok(d) => d,
                    Err(t) => return ledger_trouble(&t),
                };
                // The file name comes from the storage naming rule (`EntryName` is the only constructor).
                let name = match zikaron_store::layout::EntryName::parse(form.trim_start_matches("0x")) {
                    Some(n) => n,
                    None => out::misuse(Reason::Args, out::typed(&id), out::Said::EntryNotId),
                };
                match dir.read_named(&zikaron_store::layout::entry_file_name(&name)) {
                    Ok(b) => {
                        ledger::refuse_sealed(&at, std::slice::from_ref(&b));
                        b
                    }
                    Err(t) => return ledger_trouble(&t),
                }
            }
        }
        _ => out::misuse(Reason::Args, out::Subject::Flags(vec!["entry", "path"]), out::Said::OneOf),
    };
    match book::check(&bytes) {
        Ok(e) => out::affirmed(vec![
            (Key::Author, s(&e.author)),
            (Key::EntryId, s(&e.id_hex())),
            (Key::Prev, match &e.prev {
                Some(p) => s(p),
                None => Value::Null,
            }),
            (Key::Seq, Value::Int(e.seq)),
            (Key::EntryType, s(&e.entry_type)),
            (Key::Value, e.value.clone()),
        ]),
        Err(t) => out::denied(Reason::Entry, vec![(Key::Token, s(t.as_str()))]),
    }
}

// The command line's own contract.

/// The command line's contract as one canonical JSON value, built from the closed tables alone: the verbs and
/// each one's flags ([`ACCEPTS`]), the flags that stand for another (`args::STANDS_FOR`), the exit codes
/// ([`Exit::ALL`]) and the refusal reasons ([`Reason::ALL`]). Member names are [`Contract`] (and `ok`). It reads
/// nothing and writes nothing: a reading of the tables is an answer, exit 0.
fn contract(_a: &Args) -> Answer {
    let m = |k: Contract, v: Value| (k.as_str().to_string(), v);
    let names = |xs: &[&str]| Value::Arr(xs.iter().map(|x| s(x)).collect());
    let exits = Exit::ALL
        .iter()
        .map(|e| Value::Obj(vec![m(Contract::Code, Value::Int(e.code() as u64)), m(Contract::Name, s(e.name()))]))
        .collect();
    let reasons = Reason::ALL.iter().map(|r| s(r.as_str())).collect();
    let stands = args::STANDS_FOR
        .iter()
        .map(|(flag, of)| Value::Obj(vec![m(Contract::Flag, s(flag)), m(Contract::For, s(of))]))
        .collect();
    let verbs = ACCEPTS
        .iter()
        .map(|(name, shared, own, need)| {
            let mut ms = vec![m(Contract::Name, s(name)), m(Contract::Flags, names(&flags(shared, own)))];
            // A verb the desktop does under `--home`: the flags it takes beside `--home`.
            if let Some((_, home)) = HOME.iter().find(|(v, _)| v == name) {
                ms.push(m(Contract::HomeFlags, names(home)));
            }
            // What a call must give: each cell the flags that give it.
            ms.push(m(Contract::Required, Value::Arr(need.iter().map(|n| names(&n.flags())).collect())));
            Value::Obj(ms)
        })
        .collect();
    out::verbatim(
        Exit::Affirmed,
        Value::Obj(vec![
            (Key::Ok.as_str().to_string(), Value::Bool(true)),
            m(Contract::Exits, Value::Arr(exits)),
            m(Contract::Reasons, Value::Arr(reasons)),
            m(Contract::StandsFor, Value::Arr(stands)),
            m(Contract::Verbs, Value::Arr(verbs)),
        ]),
    )
}

// Shared parts.

fn write_entry(a: &Args, kind: EntryType, body: Vec<(Field, Value)>) -> Answer {
    let at = a.need("ledger");
    // A home ZIKARON Desk keeps sealed: written with the command line's credential (`sealed`), the key the
    // desktop's vault keeps for the home; a key given here is misuse.
    if crate::sealed::is_home(&at) {
        if a.one("key").is_some() || a.one(args::KEY_FILE).is_some() {
            out::misuse(Reason::Args, out::Subject::Flags(vec!["key", args::KEY_FILE]), out::Said::SealedNoKey);
        }
        // Handing the ledger to another key is final and rare, and is done on the desktop by hand alone, as through its
        // door (`--home`).
        if kind == EntryType::Succession {
            return crate::desk::on_desktop();
        }
        let now = now_secs();
        let home = match crate::sealed::open(&at, now) {
            Ok(h) => h,
            Err(t) => return crate::sealed::refused(&t),
        };
        let (seq, prev) = match next_link(a, &home.items) {
            Ok(x) => x,
            Err(answer) => return answer,
        };
        let body = with_ledger_root(kind, body, &home.items, a.one("root").as_deref());
        // The home's write gates, as for a send: its read-only mark, a ledger that broke, a ledger handed off.
        if let Some(refused) = crate::sealedsend::write_gates(&home) {
            return refused;
        }
        let records = match home.terms_records() {
            Ok(r) => r,
            Err(t) => return crate::sealed::refused(&t),
        };
        if let Some(refused) = object_gate(kind, &body, &home.items, &records) {
            return refused;
        }
        // A file recorded into the home is this machine's original of that record, indexed as the desktop indexes
        // the files it signs (`--file` of `history`: its place, its name, the content it gave).
        let original = match (kind, a.one("file")) {
            (EntryType::History, Some(p)) => body.iter().find(|(f, _)| *f == Field::Content).and_then(|(_, v)| v.as_str().map(str::to_string)).map(|content| {
                let at = std::fs::canonicalize(&p).unwrap_or_else(|_| std::path::PathBuf::from(&p));
                Original { name: at.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: at.display().to_string(), content }
            }),
            _ => None,
        };
        return seal_and_append(
            Landing::Sealed(&home, now, original.map_or(Then::Nothing, Then::Original)),
            &home.items,
            &home.author.clone(),
            kind.as_str(),
            seq,
            prev.as_deref(),
            entry::shape(body),
            &home.key,
            a.one("root").as_deref(),
        );
    }
    let key = a.key("key");
    let author = match entry::address(&key) {
        Some(x) => x,
        None => return out::denied(Reason::Key, vec![]),
    };
    let dir = match ledger::open(&at) {
        Ok(d) => d,
        Err(t) => return ledger_trouble(&t),
    };
    let items = match ledger::pile(&dir) {
        Ok(x) => x,
        Err(t) => return ledger_trouble(&t),
    };
    let (seq, prev) = match next_link(a, &items) {
        Ok(x) => x,
        Err(answer) => return answer,
    };
    let body = with_ledger_root(kind, body, &items, a.one("root").as_deref());
    // A plain ledger folder keeps no issuance records: of a grant, only the deleted work is asked.
    if let Some(refused) = object_gate(kind, &body, &items, &[]) {
        return refused;
    }
    seal_and_append(
        Landing::Dir(&dir),
        &items,
        &author,
        kind.as_str(),
        seq,
        prev.as_deref(),
        entry::shape(body),
        &key,
        a.one("root").as_deref(),
    )
}

/// The writing rules an entry that names something asks before it is signed, each the one rule every road asks: a
/// grant's work not deleted and no clash with an exclusive grant (`zikaron_seal::terms::may_grant`, over `records`); a
/// revocation's grant a grant of this ledger (`zikaron_glue::retraction::revocation`); an annotation's subject an entry of this
/// ledger that may be named (`zikaron_glue::retraction::annotation`); a succession's `to` not this ledger's root nor a key of its
/// lineage (`zikaron_glue::book::Ledger::may_succeed`). A pile naming no single root is not asked here (refused at its
/// tip). `None`: written on.
fn object_gate(kind: EntryType, body: &[(Field, Value)], items: &[Vec<u8>], records: &[zikaron_seal::terms::Record]) -> Option<Answer> {
    let text = |f: Field| body.iter().find(|(x, _)| *x == f).and_then(|(_, v)| v.as_str()).map(str::to_string);
    let refused = |r: Reason, token: &str, subject: Option<String>| -> Option<Answer> {
        let mut m = vec![(Key::Token, s(token))];
        if let Some(x) = subject {
            m.push((Key::EntryId, s(&x)));
        }
        Some(out::denied(r, m))
    };
    let read = book::read(items, &book::empty_fragment()).ok()?;
    let lines = zikaron_glue::retraction::lines_of(&read.entries);
    match kind {
        EntryType::Grant => {
            let window = body.iter().find(|(f, _)| *f == Field::Window).and_then(|(_, w)| match (w.member("from"), w.member("to")) {
                (Some(Value::Int(a)), Some(Value::Int(b))) => Some((*a, *b)),
                _ => None,
            });
            match zikaron_seal::terms::may_grant(items, records, &text(Field::Work).unwrap_or_default(), window) {
                Ok(()) => None,
                Err(w) => {
                    let names = match &w {
                        zikaron_seal::terms::Withheld::Clash(ids) => ids.clone(),
                        zikaron_seal::terms::Withheld::Deleted => Vec::new(),
                    };
                    Some(out::denied(Reason::GrantWithheld, vec![(Key::Token, s(w.token())), (Key::Names, Value::Arr(names.iter().map(|x| s(x)).collect()))]))
                }
            }
        }
        EntryType::Revocation => {
            let g = text(Field::Grant)?;
            zikaron_glue::retraction::revocation::may_revoke(&lines, &g).err().and_then(|w| refused(Reason::Revocation, w.token(), Some(g)))
        }
        EntryType::Annotation => {
            let x = text(Field::Subject)?;
            zikaron_glue::retraction::annotation::may_name(&lines, &x).err().and_then(|w| refused(Reason::Annotation, w.token(), Some(x)))
        }
        EntryType::Succession => {
            let to = text(Field::To)?;
            (!read.may_succeed(&to)).then(|| out::denied(Reason::Succession, vec![(Key::Token, s(SUCCEED_TO_IN_LINEAGE)), (Key::Detail, s(&to))]))
        }
        _ => None,
    }
}

/// `succeed` whose `to` is this ledger's root or a key of its lineage.
const SUCCEED_TO_IN_LINEAGE: &str = "E_SUCCEED_TO_IN_LINEAGE";

/// A grant names the root of the ledger it is published in (law §6.3 `ledger`): `--root` when given, else the one
/// root the ledger names. Once the ledger changed hands its signing key is not its root, and a reader audits the
/// grant under the root it names (kit/2 §5.1, §7.1). Other entries, and a ledger naming no single root (refused
/// further on by name), are left as they are.
fn with_ledger_root(kind: EntryType, mut body: Vec<(Field, Value)>, items: &[Vec<u8>], root: Option<&str>) -> Vec<(Field, Value)> {
    if kind != EntryType::Grant || body.iter().any(|(f, _)| *f == Field::Ledger) {
        return body;
    }
    let named = match root {
        Some(r) => Some(r.trim().to_ascii_lowercase()),
        None => book::root_of(items).ok(),
    };
    if let Some(r) = named {
        body.push((Field::Ledger, s(&r)));
    }
    body
}

/// Seconds since the epoch now (when a sealed home's credential is checked, and its queue's time).
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Where a sealed entry lands: a ledger directory the command line keeps (its own bytes), or a home the desktop
/// keeps sealed (the sealed layer's ledger and queue, at the time given, and the original of a file recorded there).
enum Landing<'a> {
    Dir(&'a LedgerDir),
    Sealed(&'a crate::sealed::Opened, u64, Then),
}

/// What a home records with an entry it writes: the original of a recorded file, or a delete's queue
/// (`zikaron_seal::queue::Queue::retracting`, the record and its delete as the rule says).
enum Then {
    Nothing,
    Original(Original),
    Retracted(String, zikaron_seal::queue::Retracting),
}

/// A file recorded into a home: where it is, its name, the content it gave its record.
struct Original {
    path: String,
    name: String,
    content: String,
}

/// Seal one entry and land it, after the one write gate: the core audits this pile with the candidate
/// offline, and a chain finding the pile did not already have refuses the write by name (`E_WOULD_BREAK`,
/// the findings' names) with not one byte written (`ledger::new_findings`). Every entry-writing verb comes here,
/// `init` and `retract` included, after the tip and the root are asked.
fn seal_and_append(
    landing: Landing,
    items: &[Vec<u8>],
    author: &str,
    entry_type: &str,
    seq: u64,
    prev: Option<&str>,
    body: Value,
    key: &[u8; 32],
    root: Option<&str>,
) -> Answer {
    // A plain ledger the desktop adopted is written through its sealed copy from then on, never here: checked
    // against this machine's adopted list (`zikaron_seal::adopted`) before anything is written (no passcode, no
    // credential needed).
    if let Landing::Dir(_) = landing {
        if let Some(refused) = adopted_here(items) {
            return refused;
        }
    }
    // A ledger this machine handed off to another place is not written here until its handoff comes back, a plain
    // folder and a sealed home alike (`zikaron_seal::pens`).
    if let Some(refused) = handed_here(items) {
        return refused;
    }
    let sealed = match entry::seal(author, entry_type, seq, prev, body.clone(), key) {
        Ok(x) => x,
        // The core's token passes through unchanged: no translation, no regrouping. A body refusal also tells
        // people which member and which flags, on stderr only.
        Err(t) => {
            let answer = out::denied(Reason::Entry, vec![(Key::Token, s(t.as_str()))]);
            let kind = book::Kind::of_literal(entry_type);
            return match (t, zikaron::v2::entry::body_fault(zikaron::v2::tokens::EntryType::of(entry_type), &body)) {
                (zikaron::tokens::Token::BodyField, Some(member)) if body_flags(kind, member).is_some() => {
                    answer.telling(out::body_line(member, body_flags(kind, member).unwrap_or_default()))
                }
                _ => answer,
            };
        }
    };
    match ledger::new_findings(items, &sealed.bytes, root) {
        Ok(names) if names.is_empty() => {}
        Ok(names) => {
            return out::denied(
                Reason::WouldBreak,
                vec![(Key::EntryId, s(&sealed.entry.id_hex())), (Key::Names, Value::Arr(names.iter().map(|n| s(n)).collect()))],
            )
        }
        Err(r) => return out::denied(r, vec![]),
    }
    match landing {
        Landing::Dir(dir) => match ledger::append(dir, &sealed.entry, &sealed.bytes) {
            Ok(stored) => wrote(&sealed.entry.id_hex(), &dir.root().to_string_lossy(), seq, matches!(stored, Stored::Written)),
            Err(t) => ledger_trouble(&t),
        },
        Landing::Sealed(home, now, then) => {
            // The original is indexed before the entry lands: a row whose entry never landed names no chosen
            // record and is never taken; an entry landed without its row would export without its original.
            if let Then::Original(o) = &then {
                let o = Original { path: o.path.clone(), name: o.name.clone(), content: o.content.clone() };
                let root = book::root_entry(items).map(|e| e.id_hex()).unwrap_or_default();
                let row = zikaron_seal::records::Row { root, content: o.content, id: sealed.entry.id_hex(), seq, name: o.name, path: o.path };
                if let Err(t) = home.index_original(row) {
                    return crate::sealed::refused(&t);
                }
            }
            let written = match home.append(&sealed.entry.id_hex(), &sealed.bytes, now) {
                Ok(w) => w,
                Err(t) => return crate::sealed::refused(&t),
            };
            // A delete: the record and its delete follow the queue rule, written first, then the queue.
            if let (Then::Retracted(target, plan), true) = (&then, written) {
                if let Err(t) = home.amend_queue(|q| q.retracted(target, &sealed.entry.id_hex(), *plan)) {
                    return crate::sealed::refused(&t);
                }
            }
            wrote(&sealed.entry.id_hex(), &home.ledger_root(), seq, written)
        }
    }
}

/// The refusal for a plain ledger this machine's desktop adopted (`zikaron_seal::adopted`), by its root id; `None`
/// when it was not adopted here (or has no root yet, or this user has no machine folder). A list that does not
/// read is refused by name: nothing is written past a check that could not be made.
fn adopted_here(items: &[Vec<u8>]) -> Option<Answer> {
    let root = book::root_entry(items)?.id;
    let (machine, _) = zikaron_os::machine::here().ok()?;
    match zikaron_seal::adopted::contains(&machine, &root) {
        Ok(false) => None,
        Ok(true) => Some(out::denied(Reason::Adopted, vec![]).telling(out::Said::Adopted.text().to_string())),
        Err(t) => Some(crate::sealed::refused(&t)),
    }
}

/// The refusal for a ledger this machine handed off (`zikaron_seal::pens`, by its root id): `E_HANDED_OFF` naming
/// the handoff; `None` when its pen is here (or it has no root yet, or this user has no machine folder). A pen
/// list that does not read is refused by name: nothing is written past a check that could not be made.
pub(crate) fn handed_here(items: &[Vec<u8>]) -> Option<Answer> {
    let root = book::root_entry(items)?.id;
    let (machine, _) = zikaron_os::machine::here().ok()?;
    zikaron_seal::pens::may_write(&machine, &root).err().map(|t| crate::sealed::refused(&t))
}

/// An entry-writing verb's affirmative answer, built here only (the command line's own writing and the
/// desktop's under `--home` both answer by it).
pub(crate) fn wrote(entry_id: &str, ledger: &str, seq: u64, written: bool) -> Answer {
    out::affirmed(vec![(Key::EntryId, s(entry_id)), (Key::Ledger, s(ledger)), (Key::Seq, Value::Int(seq)), (Key::Written, Value::Bool(written))])
}

/// Which entry to follow: the caller's `--seq`/`--prev` when given, otherwise the core's lineage. Shared by
/// every entry-writing verb.
fn next_link(a: &Args, items: &[Vec<u8>]) -> Result<(u64, Option<String>), Answer> {
    match (a.u64_of("seq"), a.one("prev")) {
        (Some(n), Some(p)) => Ok((n, Some(p))),
        (None, None) => {
            let root = root_named(a, items)?;
            match ledger::tip(&root, items) {
                Ok((n, p)) => Ok((n, Some(p))),
                Err(r) => Err(out::denied(r, vec![])),
            }
        }
        _ => out::misuse(Reason::Args, out::Subject::Flags(vec!["seq", "prev"]), out::Said::SeqPrevPair),
    }
}

/// The root: `--root` when given, otherwise the author of the genesis entry in the pile (the core decides
/// which one that is).
fn root_named(a: &Args, items: &[Vec<u8>]) -> Result<String, Answer> {
    match a.one("root") {
        Some(x) => Ok(x),
        None => ledger::root_of(items).map_err(|r| out::denied(r, vec![])),
    }
}

/// A read-only verb's refusal of what `--ledger` names, each by its own layer: a storage refusal passed on in
/// full (code, named files, size and cap), the kit core's verdict, a mirror manifest that is not this kind, a
/// file that does not read.
fn read_refused(r: ledger::ReadRefused) -> Answer {
    match r {
        ledger::ReadRefused::Ledger(t) => ledger_trouble(&t),
        ledger::ReadRefused::Kit(verdict, subject) => {
            let mut ms = vec![(Key::State, s(&verdict))];
            if let Some(x) = subject {
                ms.push((Key::Detail, s(&x)));
            }
            out::denied(Reason::Kit, ms)
        }
        ledger::ReadRefused::Mirror(said) => out::denied(Reason::Ledger, vec![(Key::Detail, s(&said))]),
        ledger::ReadRefused::Unreadable(p) => out::misuse(Reason::Unreadable, out::typed(&p), out::Said::Unreadable),
        // A record package in one file: the layout's code is the kit's state, as a kit the kit law refused.
        ledger::ReadRefused::File(b) => out::denied(Reason::Kit, vec![(Key::Detail, s(&b.subject())), (Key::State, s(b.code()))]),
        ledger::ReadRefused::Sealed(t) => crate::sealed::refused(&t),
        // The addressed package's code; the line for people says where this command line opens it.
        ledger::ReadRefused::Addressed => {
            out::denied(Reason::Addressed, vec![(Key::Token, s(zikaron_seal::addressed::Why::Elsewhere.code())), (Key::Detail, Value::Str(String::new()))]).telling(out::Said::AddressedElsewhere.text().to_string())
        }
    }
}

/// `detail` for a refusal carrying a storage or landing code: the code, and for a failed disk operation
/// (`E_IO`) what the system said after `: ` (the operation, the path, the system's words).
fn said_detail(code: &str, said: Option<&str>) -> Value {
    match said {
        Some(w) if !w.is_empty() => s(&format!("{code}: {w}")),
        _ => s(code),
    }
}

pub(crate) fn ledger_trouble(t: &zikaron_store::codes::Trouble) -> Answer {
    let mut ms = vec![(Key::Detail, said_detail(t.code.as_str(), t.said.as_deref()))];
    if !t.names.is_empty() {
        ms.push((
            Key::Names,
            Value::Arr(t.names.iter().map(|x| s(x)).collect()),
        ));
    }
    if let Some(n) = t.size {
        ms.push((Key::Count, Value::Int(n as u64)));
    }
    out::denied(Reason::Ledger, ms)
}

fn refused(r: chain::Refused) -> Answer {
    let a = out::unanswered(r.reason, vec![(Key::Detail, s(&r.detail)), (Key::Token, s(&r.code))]);
    match r.line {
        Some(said) => a.telling(said.text().to_string()),
        None => a,
    }
}

/// Every flag a verb uses must be in [`ALL_FLAGS`] or [`MORE_FLAGS`]; the tests scan for it.
pub fn all_flag_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ALL_FLAGS.to_vec();
    v.extend(MORE_FLAGS.iter().copied());
    v
}

pub fn is_known_flag(x: &str) -> bool {
    known(x)
}

/// A word as a flag of the closed table: that flag's own name (the table's, never the word typed), or none.
pub fn flag_named(x: &str) -> Option<&'static str> {
    ALL_FLAGS.iter().chain(MORE_FLAGS.iter()).find(|f| **f == x).copied()
}

/// The twenty-two verbs: the first column of [`ACCEPTS`], in its order.
pub const VERBS: [&str; ACCEPTS.len()] = {
    let mut names = [""; ACCEPTS.len()];
    let mut i = 0;
    while i < ACCEPTS.len() {
        names[i] = ACCEPTS[i].0;
        i += 1;
    }
    names
};
