//! A ledger's basis declaration (law §9.4): which chain, which registry contract, which blocks and which senders a
//! scan asks about. Built only here; both the desktop's self-audit and the command line's `scan` of a home use it.

use zikaron::json::Value;

/// The senders this ledger declares: the author of every entry in the pile, of either law, plus every
/// succession's `to` ([`crate::book::senders_of`]).
///
/// This is a superset: the audit discards anchor records outside the lineage and lists them as DISCARDED, so
/// declaring wider only scans more, never counts more. Sorted and deduplicated (one scan, one assembly).
pub fn senders_of(items: &[Vec<u8>]) -> Vec<String> {
    crate::book::senders_of(items)
}

/// One chain window of a basis: the chain, the registry (hex20), the blocks from and to, the senders.
pub struct Window<'a> {
    pub chain: u64,
    pub registry: &'a str,
    pub from_block: u64,
    pub to_block: u64,
    pub senders: &'a [String],
}

/// Lays out a basis of one window: `chains` holds that window and is the basis's one member; members in
/// canonical byte order.
pub fn basis_of(w: &Window) -> Value {
    basis_of_all(std::slice::from_ref(w))
}

/// Lays out a basis of several windows (law §9.4): `chains` ordered by chain id, then start block, ascending.
pub fn basis_of_all(ws: &[Window]) -> Value {
    let mut order: Vec<&Window> = ws.iter().collect();
    order.sort_by_key(|w| (w.chain, w.from_block));
    Value::Obj(vec![("chains".to_string(), Value::Arr(order.into_iter().map(window_of).collect()))])
}

fn window_of(w: &Window) -> Value {
    Value::Obj(vec![
        ("chainId".to_string(), Value::Int(w.chain)),
        ("fromBlock".to_string(), Value::Int(w.from_block)),
        ("registries".to_string(), Value::Arr(vec![Value::Str(w.registry.to_string())])),
        ("senders".to_string(), Value::Arr(w.senders.iter().map(|s| Value::Str(s.clone())).collect())),
        ("toBlock".to_string(), Value::Int(w.to_block)),
    ])
}
