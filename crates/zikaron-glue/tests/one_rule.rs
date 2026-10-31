//! The judgements every road asks, laid in this crate once: where the next entry goes and what it
//! would break (`book::tip`, `book::new_findings`, the desktop's write path and the command line's alike), whom a
//! ledger may be handed to (`Ledger::may_succeed`), and whether a copy of an issuer's ledger is behind the succession
//! book (`book::behind_book`, `book::under_book`, the desktop's grant check and the command line's alike).

use zikaron::json::Value;
use zikaron_glue::book::{self, Law};

const A: [u8; 32] = [0x11; 32];
const B: [u8; 32] = [0x22; 32];

fn addr(k: &[u8; 32]) -> String {
    zikaron::hexfmt::encode(&zikaron::cryptox::address_of_privkey(k).expect("an address"))
}

/// One `zikaron/2` entry signed by `key`.
fn entry(key: &[u8; 32], kind: &str, seq: u64, prev: Option<&str>, body: Value) -> Vec<u8> {
    let sealed = book::seal::<()>(Law::Two, &addr(key), kind, seq, prev, body, |pre, domain| {
        let (_, digest) = zikaron::entry::presig_and_digest(pre, domain);
        let (r, s, v) = zikaron::cryptox::sign_digest(key, &digest).ok_or(())?;
        let mut raw = r.to_vec();
        raw.extend_from_slice(&s);
        raw.push(v);
        Ok(zikaron::hexfmt::encode(&raw))
    });
    match sealed {
        book::Sealed::Done(e) => e.bytes,
        _ => panic!("sealed"),
    }
}

fn obj(ms: &[(&str, Value)]) -> Value {
    Value::Obj(ms.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
}

fn genesis(key: &[u8; 32]) -> Vec<u8> {
    entry(key, "genesis", 0, None, obj(&[("statement_md", Value::Str("开端".into()))]))
}

fn note(key: &[u8; 32], seq: u64, prev: &[u8], text: &str) -> Vec<u8> {
    entry(key, "annotation", seq, Some(&zikaron::hexfmt::encode(&book::entry_id(prev))), obj(&[("note_md", Value::Str(text.into()))]))
}

/// Two entries at the highest `seq` are a fork: no writer can choose where the next one goes, and one written there
/// is a finding the ledger did not have. One line gives the place after its head, and an entry after it breaks nothing.
#[test]
fn the_tip_and_what_a_write_would_break_are_one_reading() {
    let g = genesis(&A);
    let one = note(&A, 1, &g, "一");
    let root = addr(&A);
    let line = vec![g.clone(), one.clone()];
    assert_eq!(book::tip(&root, &line), Ok((2, zikaron::hexfmt::encode(&book::entry_id(&one)))));
    let next = note(&A, 2, &one, "二");
    assert_eq!(book::new_findings(&line, &next, None), Ok(Vec::new()), "the next entry after the head breaks nothing");
    let other = note(&A, 1, &g, "另一");
    let forked = vec![g.clone(), one.clone(), other.clone()];
    assert_eq!(book::tip(&root, &forked), Err(book::NoTip::Forked), "a fork at the tip is no place to write");
    assert!(!book::new_findings(&line, &other, None).expect("read").is_empty(), "a second entry at one place is a new finding");
    assert_eq!(book::tip(&root, &[]), Err(book::NoTip::Absent));
}

/// A ledger is handed only to a key outside it: its root and every key of its lineage are refused, a fresh key is not.
#[test]
fn a_ledger_is_handed_only_to_a_key_outside_its_lineage() {
    let g = genesis(&A);
    let read = book::read(&[g], &book::empty_fragment()).expect("read");
    assert!(!read.may_succeed(&addr(&A)), "its root");
    assert!(!read.may_succeed(&addr(&A).to_ascii_uppercase().replace("0X", "0x")), "in any letter case");
    assert!(read.may_succeed(&addr(&B)), "a key outside it");
}

/// A copy of an issuer's ledger is behind the succession book when the book names a key in office no entry of the copy
/// names: a grant is not judged from it (the input goes); no key from the book, or the key the copy names, keeps it.
#[test]
fn a_copy_behind_the_book_is_no_ledger_to_judge_from() {
    let g = genesis(&A);
    let copy = vec![g.clone()];
    assert!(book::behind_book(&copy, Some(&addr(&B))), "the book names a key the copy does not");
    assert!(!book::behind_book(&copy, Some(&addr(&A))), "the key the copy names");
    assert!(!book::behind_book(&copy, None), "no book read is no judgement");
    let input = obj(&[("pile", Value::Arr(vec![Value::Str(zikaron::hexfmt::encode(&g))])), ("root", Value::Str(addr(&A)))]);
    assert!(book::under_book(Some(&input), Some(&addr(&B))).is_none(), "the input goes");
    assert!(book::under_book(Some(&input), None).is_some(), "kept without a book");
}
