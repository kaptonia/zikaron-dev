//! One transaction that is not an anchor, sent from a seat's key: a call to the family's succession book
//! (`declare`, `accede`) or a plain transfer of value to a key that is to take the seat (its gas). Same rules as a
//! batch where they apply: the gas is the nodes' estimate of these very bytes (never a fixed figure: a transfer to an
//! address the chain has never seen costs more than the oldest rule of thumb on later forks), the fees are read at the
//! nodes, the balance must cover value plus fee cap times gas limit, the nonce is the largest pending one any node
//! gives, the bytes go out only through the exit gate's pass ([`crate::gate::Pass`]), and the receipt is waited for;
//! a receipt of another status than 1 is a landing all the same (reverted), recorded as it fell.
//!
//! A plain transfer carries no call data and calls no contract (law §5.7: an author's key signs entries and its own
//! tooling's transactions, and a gas transfer is an ordinary transfer).

use crate::node::{self, Endpoint, NodeAddr};
use crate::{gate, Code, Trouble, Why};
use zikaron::json::Value;
use zikaron_anchor::rpc;
use zikaron_anchor::send::Fees;

/// The signing port for one such transaction: the key stays with the end, lent for exactly this signature.
pub trait PlainSigner {
    fn from(&self) -> Option<[u8; 20]>;
    /// Sign one transaction to `to` with `value` wei and call data `data`; nothing is sent.
    fn sign_plain(&self, chain: u64, to: [u8; 20], value: u64, data: &[u8], fees: Fees, nonce: u64) -> Result<(Vec<u8>, [u8; 32]), rpc::Trouble>;
}

/// The transaction: chain, recipient, value (wei) and call data (empty for a transfer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub chain: u64,
    pub to: [u8; 20],
    pub value: u64,
    pub data: Vec<u8>,
}

impl Call {
    /// A plain transfer: value, no call data.
    pub fn transfer(chain: u64, to: [u8; 20], value: u64) -> Call {
        Call { chain, to, value, data: Vec::new() }
    }

    /// The estimate's call object: the very transaction's `from`, `to`, `value` and `data`.
    fn asked(&self, from: &[u8; 20]) -> Value {
        let mut m = vec![("from".to_string(), Value::Str(zikaron::hexfmt::encode(from))), ("to".to_string(), Value::Str(zikaron::hexfmt::encode(&self.to)))];
        if !self.data.is_empty() {
            m.insert(0, ("data".to_string(), Value::Str(zikaron::hexfmt::encode(&self.data))));
        }
        if self.value > 0 {
            m.push(("value".to_string(), Value::Str(format!("0x{:x}", self.value))));
        }
        Value::Obj(m)
    }
}

/// The nodes' estimate of this transaction from `from`, at the lowest head every node reached, and the fees read
/// with the gas limit it gives: one and a half times the estimate, the anchor's rule without the anchor's ceiling
/// (`zikaron_anchor::send::estimate_plain_gas`; a book call or a first transfer to a key costs what the chain prices
/// it at, above an anchor's ceiling on chains that price new state high). What it may spend is held by the balance
/// check in [`send`] and the amount the card shows. A refusal of the call is `GasRefused` (it would revert); the
/// network's absence keeps its own code.
pub fn estimate(eps: &[Endpoint], from: &[u8; 20], call: &Call) -> Result<(u64, Fees), Trouble> {
    use zikaron_anchor::send::NoGas;
    let gas = zikaron_anchor::send::estimate_plain_gas(
        || node::head_block(eps, call.chain).map(|(h, _)| h).map_err(|t| (t, false)),
        |params| node::ask_call(eps, "eth_estimateGas", params).map(|r| r.value),
        call.asked(from),
        |(_, about): &(Trouble, bool)| !about,
    )
    .map_err(|no| match no {
        NoGas::Network((t, _)) => t,
        NoGas::Refused((t, _)) => Trouble::new(Code::GasRefused, t.why),
        NoGas::NotText(v) => Trouble::new(Code::ChainShape, Why::GasNotText(format!("{v:?}"))),
        NoGas::Unreadable(h) => Trouble::new(Code::ChainShape, Why::GasNotQty(h)),
        NoGas::OverCap(n) => Trouble::text(Code::GasRefused, format!("{n} > {}", zikaron_anchor::send::PLAIN_GAS_MAX)),
    })?;
    let (fees, _) = node::fees(eps, call.chain);
    Ok((gas, fees.with_plain_estimate(gas)))
}

/// Where the transaction fell: its hash, block, receipt status (1 ran; another status reverted) and the gas it used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fell {
    pub tx: String,
    pub block: u64,
    pub status: u64,
    pub gas_used: Option<u64>,
}

/// Send `call` from `signer` at `fees` (from [`estimate`]) through the nodes `urls`, past the exit gate's `pass`, and
/// wait up to `wait` for its receipt. Refused before anything is signed when the balance does not cover the value and
/// the fees. Not included by the end of the wait: `NotYet`-coded refusal with the hash (the transaction may still
/// land; asking the chain again tells).
pub fn send(_pass: &gate::Pass, urls: &[NodeAddr], call: &Call, signer: &dyn PlainSigner, fees: Fees, wait: std::time::Duration) -> Result<Fell, Trouble> {
    let from = signer.from().ok_or_else(|| Trouble::new(Code::KeyMalformed, Why::NoAddress))?;
    let urls = crate::batch::serving_urls(urls, call.chain)?;
    let eps: Vec<Endpoint> = urls.iter().map(|u| Endpoint::at(call.chain, u.clone())).collect();
    let (have, _) = node::balance(&eps, call.chain, &from)?;
    let need = fees.cap_wei().saturating_add(call.value as u128);
    crate::batch::funds_check(need, have)?;
    let r = node::ask(&eps, "eth_getTransactionCount", &zikaron_anchor::send::nonce_params(&from))?;
    let nonce = r.value.as_str().and_then(node::wei).and_then(|n| u64::try_from(n).ok()).ok_or_else(|| Trouble::new(Code::Unreachable, Why::NonceUnread { node: urls.first().map(NodeAddr::said).unwrap_or_default() }))?;
    let (raw, hash) = signer.sign_plain(call.chain, call.to, call.value, &call.data, fees, nonce).map_err(|t| node::said_trouble(urls.first().map(NodeAddr::for_transport).unwrap_or_default(), &t))?;
    let mut sent = false;
    let mut last: Option<Trouble> = None;
    for u in &urls {
        let Some(mut ep) = node::endpoint_at(u.for_transport()) else { continue };
        match zikaron_anchor::send::submit(ep.as_mut(), &raw, &hash) {
            Ok(()) => {
                sent = true;
                break;
            }
            Err(e) => {
                let t = node::said_trouble(u.for_transport(), &e);
                if node::already_taken(&t) && node::tx_known(&urls, call.chain, &hash) {
                    sent = true;
                    break;
                }
                if node::next_after(&t) == node::Next::Stop {
                    return Err(t);
                }
                last = Some(t);
            }
        }
    }
    if !sent && !node::tx_known(&urls, call.chain, &hash) {
        return Err(last.unwrap_or_else(|| Trouble::new(Code::Unreachable, Why::NoNodes)));
    }
    let tx = zikaron::hexfmt::encode(&hash);
    let mut opened: Vec<Box<dyn rpc::Endpoint + Send>> = urls.iter().filter_map(|u| node::endpoint_at(u.for_transport())).collect();
    let mut refs: Vec<&mut dyn rpc::Endpoint> = opened.iter_mut().map(|b| b.as_mut() as &mut dyn rpc::Endpoint).collect();
    match zikaron_anchor::send::confirm_each(&mut refs, &hash, wait, &node::SEND_BACKOFF) {
        zikaron_anchor::send::Confirm::Included { status, block_number } => {
            // What it used, as the node that answers first says (shown, never decided on).
            let gas_used = urls.iter().find_map(|u| {
                let mut ep = node::endpoint_at(u.for_transport())?;
                let w = zikaron_anchor::patience::ask(ep.as_mut(), "eth_getTransactionReceipt", &Value::Arr(vec![Value::Str(tx.clone())])).ok()?;
                w.member("gasUsed").and_then(|g| g.as_str()).and_then(node::wei).and_then(|n| u64::try_from(n).ok())
            });
            Ok(Fell { tx, block: block_number, status, gas_used })
        }
        _ => Err(Trouble::text(Code::NotIncluded, tx)),
    }
}
