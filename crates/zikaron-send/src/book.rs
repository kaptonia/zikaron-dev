//! Reading the family's succession book on a chain (`zikaron_anchor::book`), one reading for every end: the code at the
//! book's address read back first and compared with the family's lock, then the views asked of every node at one pinned
//! block, the answers judged alike (nodes that answer differently are refused, never averaged). A chain with no book row
//! is answered as such ([`State::Off`]); an address whose code is not the book's ([`State::Wrong`]) is neither read nor
//! written.

use crate::node::{self, Endpoint};
use crate::{Code, Trouble, Why};
use zikaron::json::Value;
use zikaron_anchor::book::{self, Call};

/// Whether a chain's book may be used now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The chain has no book row: nothing is read or sent there.
    Off,
    /// The address holds no code, or other code than the family's book: nothing is read or sent there.
    Wrong,
    /// The book, at this address, its code read back equal to the lock.
    At([u8; 20]),
}

/// The book's state on `chain` through these nodes: its row, and the code at its address read back now (every node
/// answering alike, at the lowest head they all reached).
pub fn state(eps: &[Endpoint], chain: u64) -> Result<State, Trouble> {
    let Some(at) = book::at(chain) else { return Ok(State::Off) };
    let eps: Vec<Endpoint> = eps.iter().filter(|e| e.chain == chain).cloned().collect();
    let (height, _) = node::head_block(&eps, chain)?;
    let r = node::ask(&eps, "eth_getCode", &Value::Arr(vec![Value::Str(zikaron::hexfmt::encode(&at)), Value::Str(format!("0x{height:x}"))]))?;
    let code = r.value.as_str().and_then(zikaron::hexfmt::decode).ok_or_else(|| Trouble::new(Code::ChainShape, Why::Text(format!("eth_getCode {:?}", r.value))))?;
    Ok(if book::is_the_book(&code) { State::At(at) } else { State::Wrong })
}

/// One view of the book at `at` on `chain` (`current`, `root`, `pending`: an address; `entered`: a word read as a
/// boolean by [`entered`]), asked of every node at the lowest head they all reached.
fn view(eps: &[Endpoint], chain: u64, at: &[u8; 20], call: Call, who: &[u8; 20]) -> Result<String, Trouble> {
    let eps: Vec<Endpoint> = eps.iter().filter(|e| e.chain == chain).cloned().collect();
    let (height, _) = node::head_block(&eps, chain)?;
    let r = node::ask(&eps, "eth_call", &book::call_params(at, &call.data(who), &format!("0x{height:x}")))?;
    r.value.as_str().map(str::to_string).ok_or_else(|| Trouble::new(Code::ChainShape, Why::Text(format!("eth_call {:?}", r.value))))
}

/// An address view (`current`, `root`, `pending`).
pub fn address(eps: &[Endpoint], chain: u64, at: &[u8; 20], call: Call, who: &[u8; 20]) -> Result<[u8; 20], Trouble> {
    let answer = view(eps, chain, at, call, who)?;
    book::address_word(&answer).ok_or_else(|| Trouble::new(Code::ChainShape, Why::Text(format!("{} {answer}", call.signature()))))
}

/// Whether `who` has entered the book (declared or taken up a record).
pub fn entered(eps: &[Endpoint], chain: u64, at: &[u8; 20], who: &[u8; 20]) -> Result<bool, Trouble> {
    let answer = view(eps, chain, at, Call::Entered, who)?;
    book::bool_word(&answer).ok_or_else(|| Trouble::new(Code::ChainShape, Why::Text(format!("entered {answer}"))))
}
