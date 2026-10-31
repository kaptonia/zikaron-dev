//! Proof kits (law §9.6): the reading of a self-contained proof of one anchor, verified offline. No
//! `zikaron.kit/2` document carries one, so this program builds none; it still reads one handed to it.
//!
//! A kit reduces trust in the chain to two 32-byte block hashes the recipient trusts on their own; everything
//! else is computed from the kit: the transaction is pinned to the header's transaction root, the receipt to
//! the receipt root at the same index, the sender's two account proofs to the two headers' state roots.
//! Verification asks no node.
//!
//! A missing account proof means that boundary was not asked, so the verdict is `UNPROVEN` (§9.3, §9.7); any
//! other missing part proves nothing. Any altered part is refused by name.

use crate::mpt::{self, Answer};
use crate::rlp;
use crate::tx;
use crate::wire::W;
use zikaron::cryptox::keccak256;
use zikaron::hexfmt;
use zikaron::tokens::Verdict;

/// Why a kit is refused: each part has its own name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refuse {
    /// A missing part (by name).
    Missing(&'static str),
    /// The header hash is not the one it claims.
    Header,
    /// The previous header is not this block's parent.
    ParentHeader,
    /// The transaction does not pin to the header's transaction root.
    TxProof,
    /// The receipt does not pin to the header's receipt root.
    ReceiptProof,
    /// Transaction and receipt are not at the same index.
    IndexMismatch,
    /// The transaction cannot be read, or its signature does not name the kit's chain.
    Tx,
    /// The receipt says the transaction failed.
    Status,
    /// Registry form: the log is malformed, or its emitter, topic 1 or topic 2 differs from the kit's claim.
    Log,
    /// The anchored word is not at an aligned offset of the calldata the sender signed.
    Containment,
    /// An account proof does not pin to the state root.
    AccountProof,
    /// Bare form: the recipient is not the sender, calldata is not a positive multiple of 32, or the claimed
    /// hash is not in it.
    BareForm,
}

impl Refuse {
    pub fn code(&self) -> &'static str {
        match self {
            Refuse::Missing(_) => "E_KIT_MISSING",
            Refuse::Header => "E_KIT_HEADER",
            Refuse::ParentHeader => "E_KIT_PARENT",
            Refuse::TxProof => "E_KIT_TX_PROOF",
            Refuse::ReceiptProof => "E_KIT_RECEIPT_PROOF",
            Refuse::IndexMismatch => "E_KIT_INDEX",
            Refuse::Tx => "E_KIT_TX",
            Refuse::Status => "E_KIT_STATUS",
            Refuse::Log => "E_KIT_LOG",
            Refuse::Containment => "E_KIT_CONTAINMENT",
            Refuse::AccountProof => "E_KIT_ACCOUNT_PROOF",
            Refuse::BareForm => "E_KIT_BARE_FORM",
        }
    }
    pub fn detail(&self) -> String {
        match self {
            Refuse::Missing(p) => p.to_string(),
            _ => String::new(),
        }
    }
}

/// The anchor a kit proves.
///
/// Emitter, form and block hash go out with the verdict: §9.7 puts the emitter in the kit so the recipient
/// can run the §9.1 question "did I declare this address" against their own basis, and the whole kit depends on
/// the recipient trusting the block hash independently.
pub struct Proven {
    pub chain_id: u64,
    pub block_number: u64,
    pub block_timestamp: u64,
    pub block_hash: [u8; 32],
    pub tx: [u8; 32],
    pub sender: [u8; 20],
    pub hash: [u8; 32],
    pub verdict: Verdict,
    /// Registry form: the address that emitted the log (the recipient checks it against their `registries`);
    /// none for the bare form.
    pub emitter: Option<[u8; 20]>,
    pub registry_form: bool,
}

fn need<'a>(v: &'a W, k: &'static str) -> Result<&'a W, Refuse> {
    v.member(k).ok_or(Refuse::Missing(k))
}

fn bytes_of(v: &W, k: &'static str) -> Result<Vec<u8>, Refuse> {
    hexfmt::decode(need(v, k)?.as_str().ok_or(Refuse::Missing(k))?).ok_or(Refuse::Missing(k))
}

fn proof_of(v: &W, k: &'static str) -> Result<Vec<Vec<u8>>, Refuse> {
    let arr = need(v, k)?.as_arr().ok_or(Refuse::Missing(k))?;
    arr.iter()
        .map(|x| x.as_str().and_then(hexfmt::decode).ok_or(Refuse::Missing(k)))
        .collect()
}

fn u64_of(v: &W, k: &'static str) -> Result<u64, Refuse> {
    need(v, k)?.as_u64().ok_or(Refuse::Missing(k))
}

/// Header field positions (the fixed order of the RLP list).
struct Header {
    parent_hash: [u8; 32],
    state_root: [u8; 32],
    tx_root: [u8; 32],
    receipt_root: [u8; 32],
    number: u64,
    timestamp: u64,
    hash: [u8; 32],
}

fn read_header(raw: &[u8]) -> Option<Header> {
    let items = rlp::decode_all(raw)?.list()?.to_vec();
    if items.len() < 15 {
        return None;
    }
    let fixed = |i: usize| -> Option<[u8; 32]> {
        let b = items.get(i)?.bytes()?;
        if b.len() != 32 {
            return None;
        }
        let mut h = [0u8; 32];
        h.copy_from_slice(b);
        Some(h)
    };
    Some(Header {
        parent_hash: fixed(0)?,
        state_root: fixed(3)?,
        tx_root: fixed(4)?,
        receipt_root: fixed(5)?,
        number: items.get(8)?.u64()?,
        timestamp: items.get(11)?.u64()?,
        hash: keccak256(raw),
    })
}

/// What an account proof says at a boundary: with code, without code, or not asked.
fn codeless_at(state_root: &[u8; 32], who: &[u8; 20], proof: &[Vec<u8>]) -> Result<bool, Refuse> {
    let key = keccak256(who);
    match mpt::verify(state_root, &key, proof) {
        None => Err(Refuse::AccountProof),
        // The address is not in the state trie: it has no code (§9.3 says so).
        Some(Answer::Absent) => Ok(true),
        Some(Answer::Value(account)) => {
            let items = rlp::decode_all(&account).and_then(|x| x.list().map(<[rlp::Item]>::to_vec)).ok_or(Refuse::AccountProof)?;
            let code_hash = items.get(3).and_then(|x| x.bytes()).ok_or(Refuse::AccountProof)?;
            Ok(code_hash == keccak256(&[]))
        }
    }
}

/// Verify a kit offline. No node is asked.
pub fn verify(kit: &W) -> Result<Proven, Refuse> {
    crate::seam();
    let chain_id = u64_of(kit, "chainId")?;
    let claimed = bytes_of(kit, "hash")?;
    if claimed.len() != 32 {
        return Err(Refuse::Missing("hash"));
    }
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&claimed);
    let form = need(kit, "form")?.as_str().ok_or(Refuse::Missing("form"))?.to_string();

    // 1. The header, and the block hash the recipient trusts independently.
    let header_raw = bytes_of(kit, "header")?;
    let header = read_header(&header_raw).ok_or(Refuse::Header)?;
    let block_hash = bytes_of(kit, "blockHash")?;
    if block_hash != header.hash {
        return Err(Refuse::Header);
    }

    // 2. The transaction and its position under the transaction root.
    let index = u64_of(kit, "txIndex")?;
    let key = rlp::quantity(index);
    let tx_raw = bytes_of(kit, "tx")?;
    match mpt::verify(&header.tx_root, &key, &proof_of(kit, "txProof")?) {
        Some(Answer::Value(v)) if v == tx_raw => {}
        _ => return Err(Refuse::TxProof),
    }
    let t = tx::from_raw(&tx_raw).ok_or(Refuse::Tx)?;
    if t.chain_id != Some(chain_id) {
        return Err(Refuse::Tx);
    }
    let sender = t.sender.ok_or(Refuse::Tx)?;

    // 3. The receipt must be at the transaction's index, so the status read is this transaction's.
    let receipt_raw = bytes_of(kit, "receipt")?;
    match mpt::verify(&header.receipt_root, &key, &proof_of(kit, "receiptProof")?) {
        Some(Answer::Value(v)) if v == receipt_raw => {}
        _ => return Err(Refuse::ReceiptProof),
    }
    let (status, logs) = read_receipt(&receipt_raw).ok_or(Refuse::ReceiptProof)?;
    if status != 1 {
        return Err(Refuse::Status);
    }

    // 4. The checks of each form.
    match form.as_str() {
        "registry" => {
            let emitter = bytes_of(kit, "emitter")?;
            let mut found = false;
            for (addr, topics, data) in &logs {
                if addr != &emitter || topics.len() != 3 || !data.is_empty() {
                    continue;
                }
                // Topics on chain are always 32 bytes, and this receipt comes from the kit: check length
                // before taking bytes.
                if topics.iter().any(|t| t.len() != 32) {
                    continue;
                }
                if topics[0] != crate::scan::topic0().to_vec() {
                    continue;
                }
                if topics[1][..12].iter().any(|x| *x != 0) || topics[1][12..] != sender[..] {
                    continue;
                }
                if topics[2] != hash.to_vec() {
                    continue;
                }
                found = true;
            }
            if !found {
                return Err(Refuse::Log);
            }
            if t.to.is_none() || !crate::scan::calldata_carries(&t.input, &hash) {
                return Err(Refuse::Containment);
            }
        }
        _ => {
            if t.to != Some(sender) || t.input.is_empty() || t.input.len() % 32 != 0 {
                return Err(Refuse::BareForm);
            }
            if !t.input.chunks(32).any(|w| w == hash) {
                return Err(Refuse::BareForm);
            }
        }
    }

    // 5. The two §9.3 boundaries. A missing account proof means that boundary was not asked and the verdict
    // is `UNPROVEN`; any other missing part (the previous header included) proves nothing.
    let anchor_proof = match kit.member("accountProofAnchor") {
        None => None,
        Some(_) => Some(proof_of(kit, "accountProofAnchor")?),
    };
    let here = match &anchor_proof {
        None => None,
        Some(p) => Some(codeless_at(&header.state_root, &sender, p)?),
    };
    let verdict = if header.number == 0 {
        // Before block 0 is the pre-genesis state with no addresses, so that boundary needs no query.
        match here {
            None => Verdict::Unproven,
            Some(true) => Verdict::Counted,
            Some(false) => Verdict::Void,
        }
    } else {
        // The previous header is required except at block 0.
        let parent_raw = bytes_of(kit, "parentHeader")?;
        let parent = read_header(&parent_raw).ok_or(Refuse::ParentHeader)?;
        if parent.hash != header.parent_hash {
            return Err(Refuse::ParentHeader);
        }
        let before = match kit.member("accountProofParent") {
            None => None,
            Some(_) => Some(codeless_at(&parent.state_root, &sender, &proof_of(kit, "accountProofParent")?)?),
        };
        // The §9.3 order: not asked outranks has code. VOID needs both boundaries asked and one with code;
        // one unasked boundary makes it UNPROVEN even if the other shows code. A kit missing an account proof
        // proves UNPROVEN, not VOID.
        match (here, before) {
            (Some(a), Some(b)) => {
                if a && b {
                    Verdict::Counted
                } else {
                    Verdict::Void
                }
            }
            _ => Verdict::Unproven,
        }
    };

    let emitter = match form.as_str() {
        "registry" => {
            let e = bytes_of(kit, "emitter")?;
            let mut a = [0u8; 20];
            if e.len() != 20 {
                return Err(Refuse::Missing("emitter"));
            }
            a.copy_from_slice(&e);
            Some(a)
        }
        _ => None,
    };
    Ok(Proven {
        chain_id,
        block_number: header.number,
        block_timestamp: header.timestamp,
        block_hash: header.hash,
        tx: t.hash,
        sender,
        hash,
        verdict,
        emitter,
        registry_form: form == "registry",
    })
}

/// Receipt bytes to (status, logs).
fn read_receipt(raw: &[u8]) -> Option<(u64, Vec<(Vec<u8>, Vec<Vec<u8>>, Vec<u8>)>)> {
    let body = if raw.first().copied()? >= 0xc0 { raw } else { &raw[1..] };
    let items = rlp::decode_all(body)?.list()?.to_vec();
    if items.len() != 4 {
        return None;
    }
    let status = items[0].u64()?;
    let mut logs = Vec::new();
    for l in items[3].list()? {
        let parts = l.list()?;
        let addr = parts.first()?.bytes()?.to_vec();
        let topics: Vec<Vec<u8>> = parts.get(1)?.list()?.iter().map(|t| t.bytes().map(<[u8]>::to_vec)).collect::<Option<_>>()?;
        let data = parts.get(2)?.bytes()?.to_vec();
        logs.push((addr, topics, data));
    }
    Some((status, logs))
}
