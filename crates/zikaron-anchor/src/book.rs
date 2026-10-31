//! The family's succession book (`SuccessionBook`): where it stands on each chain, the code it must carry, and the
//! calls this product makes to it. The book is outside the ledger law: no audit reads it. A key in office declares
//! the key that takes its seat next (`declare`, sent from the key in office), the named key takes it up (`accede`,
//! sent from that key), and anyone reads a seat's current key and root (`current`, `root`) or what is pending
//! (`pending`, `entered`).
//!
//! A book is used on a chain only where this table has a row for it and the code at that address hashes to
//! [`CODE_HASH`]: read back before every read and every write, so an address that holds other code is neither read
//! nor written. A chain with no row has no book: nothing is read or sent there, and the ledger's own lineage stands.

use zikaron::cryptox::keccak256;
use zikaron::json::Value;

/// The book's runtime code hash (keccak-256 of the runtime bytecode), `0x` and sixty-four lowercase hex digits: the
/// family's lock on the book's code (`SuccessionBook`, the same bytes on every chain).
pub const CODE_HASH: &str = "0xdb3293b42187b8b7270e62d5eaafee45af02c9caf3a0c8fe376cb4195f2f6aca";

/// Where the book stands, by chain: each row a chain id and the book's address there. Closed; a chain not listed has
/// no book.
pub const ROWS: [(u64, &str); 1] = [(11_155_111, "0x3db7c505dd25361f1a66f6c5bd96b48df27f668c")];

/// A row as the family register spells it: `<chain id>:<address>`.
pub fn row(chain: u64) -> Option<String> {
    ROWS.iter().find(|(c, _)| *c == chain).map(|(c, a)| format!("{c}:{a}"))
}

/// The book's address on `chain`, when the table has a row for it.
pub fn at(chain: u64) -> Option<[u8; 20]> {
    let (_, a) = ROWS.iter().find(|(c, _)| *c == chain)?;
    zikaron::hexfmt::decode(a)?.try_into().ok()
}

/// The book's calls this product makes, each with its ABI signature. Closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Declare,
    Accede,
    Current,
    Root,
    Pending,
    Entered,
}

impl Call {
    pub const ALL: [Call; 6] = [Call::Declare, Call::Accede, Call::Current, Call::Root, Call::Pending, Call::Entered];

    /// The ABI signature, as the book's source declares it.
    pub fn signature(self) -> &'static str {
        match self {
            Call::Declare => "declare(address)",
            Call::Accede => "accede(address)",
            Call::Current => "current(address)",
            Call::Root => "root(address)",
            Call::Pending => "pending(address)",
            Call::Entered => "entered(address)",
        }
    }

    /// The four-byte selector.
    pub fn selector(self) -> [u8; 4] {
        let h = keccak256(self.signature().as_bytes());
        [h[0], h[1], h[2], h[3]]
    }

    /// The call data: the selector and the one address argument, ABI encoded.
    pub fn data(self, who: &[u8; 20]) -> Vec<u8> {
        let mut out = self.selector().to_vec();
        out.extend_from_slice(&[0u8; 12]);
        out.extend_from_slice(who);
        out
    }
}

/// The `eth_call` parameters for a view of the book at `book` (at block `at`, `0x` quantity, or `latest`).
pub fn call_params(book: &[u8; 20], data: &[u8], at: &str) -> Value {
    Value::Arr(vec![
        Value::Obj(vec![("data".into(), Value::Str(zikaron::hexfmt::encode(data))), ("to".into(), Value::Str(zikaron::hexfmt::encode(book)))]),
        Value::Str(at.to_string()),
    ])
}

/// An address returned by a view: one 32-byte word whose first twelve bytes are zero. `None` for any other answer.
pub fn address_word(answer: &str) -> Option<[u8; 20]> {
    let b = zikaron::hexfmt::decode(answer)?;
    if b.len() != 32 || b[..12].iter().any(|x| *x != 0) {
        return None;
    }
    b[12..].try_into().ok()
}

/// A boolean returned by a view: one word, 0 or 1. `None` for any other answer.
pub fn bool_word(answer: &str) -> Option<bool> {
    let b = zikaron::hexfmt::decode(answer)?;
    if b.len() != 32 || b[..31].iter().any(|x| *x != 0) {
        return None;
    }
    match b[31] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Whether code read at a book's address is the family's book: its keccak-256 equals [`CODE_HASH`]. Empty code (no
/// contract there) is not.
pub fn is_the_book(code: &[u8]) -> bool {
    !code.is_empty() && zikaron::hexfmt::encode(&keccak256(code)) == CODE_HASH
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The calls' selectors are the book's (as `cast sig` gives them), the call data puts the address in the one word,
    /// and a view's answer reads only in the word's shape: an address with nonzero high bytes, a short answer, or a
    /// boolean other than 0 or 1 reads as nothing. Guards: everyone who rotates a key (a wrong selector reverts, a
    /// misread `current` sends a seat's reader to the wrong key).
    #[test]
    fn the_books_calls_and_answers_read_in_its_shape() {
        let sel = |c: Call| zikaron::hexfmt::encode(&c.selector());
        let want = [(Call::Declare, "0xa8788022"), (Call::Accede, "0x2e3eadf8"), (Call::Current, "0xdc9d067b"), (Call::Root, "0x6e5ac882"), (Call::Pending, "0x5eebea20"), (Call::Entered, "0x17b299aa")];
        for (c, w) in want {
            assert_eq!(sel(c), w, "{}", c.signature());
        }
        let who = [0xabu8; 20];
        let d = Call::Accede.data(&who);
        assert_eq!(d.len(), 36);
        assert_eq!(&d[4..16], &[0u8; 12]);
        assert_eq!(&d[16..], &who);
        let word = format!("0x{}{}", "00".repeat(12), "ab".repeat(20));
        assert_eq!(address_word(&word), Some(who));
        assert_eq!(address_word(&format!("0x01{}{}", "00".repeat(11), "ab".repeat(20))), None, "high bytes set");
        assert_eq!(address_word("0x"), None, "no word");
        assert_eq!(bool_word(&format!("0x{}01", "00".repeat(31))), Some(true));
        assert_eq!(bool_word(&format!("0x{}00", "00".repeat(31))), Some(false));
        assert_eq!(bool_word(&format!("0x{}02", "00".repeat(31))), None);
        assert!(!is_the_book(&[]), "no code is no book");
        assert!(!is_the_book(b"other code"), "other code is no book");
        assert_eq!(row(11_155_111).as_deref(), Some("11155111:0x3db7c505dd25361f1a66f6c5bd96b48df27f668c"));
        assert_eq!(at(1), None, "a chain with no row has no book");
    }
}
