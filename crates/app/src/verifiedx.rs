//! The kit verification result file: what a verification in the window found, written where sibling apps
//! read it.
//!
//! GALEED Desk and ERAVON read this desk's output, never the chain: which chain a kit's records are anchored
//! on, and whether the kit holds, reach them only through this file. A kit verified in the window writes
//! `<machine directory>/kits/verified/<manifestSha256>.json` ([`path_of`]); verifying the same kit again
//! replaces it whole.
//!
//! The file describes only chains actually read. A kit that holds is written when this pass read at least
//! one chain; when it read none (the kit names a network that is neither the main network nor a read-only
//! one, no network is configured, or none could be read) nothing is written, since there is no chain to
//! report. A kit that does not hold is written regardless (its verdict, no `kit`, no `basis`).
//!
//! This desk never reads it back: it is an export for people and their tools, not a second store for
//! verdicts. Plain (unsealed), owner-only, written under a temporary name then renamed (`home::put_at`). Being
//! plain, it carries only what its readers read (GALEED Desk's reader of this form) and nothing that names this
//! machine's keys beyond what those readers take.
//!
//! Format:
//!
//! `{"at":s,"basis":{"chains":[{"chainId","fromBlock","toBlock"}…]}?,"form":"zikaron.kit-verification/1",
//! "kit":hex32?,"kitVerdict":{"verdict":"…"},"manifestSha256":hex32,"records":[…]}`, canonical key order.
//! `records` is one row per record of the kit: `content` and `anchor` (`{blockNumber, blockTimestamp, chainId,
//! registry, tx}` of the first counted anchor reaching it, or null), the same reading the verify page shows.
//! `basis` is exactly the chains this pass read, each with the window read.

use crate::fault::Fault;
use crate::verifyx::{KitFacts, RecordRow};
use std::path::{Path, PathBuf};
use zikaron::json::{self, Value};

/// The file's format identifier.
pub const FORM: &str = "zikaron.kit-verification/1";
/// The directory under the machine directory's `kits` that holds the result files.
pub const DIR: &str = "verified";

/// Where the result file of the kit whose manifest bytes hash to `manifest_sha256` (hex32) is.
pub fn path_of(machine: &Path, manifest_sha256: &str) -> PathBuf {
    room(machine).join(file_name(manifest_sha256))
}

fn room(machine: &Path) -> PathBuf {
    machine.join(crate::kitsindex::DIR).join(DIR)
}

fn file_name(manifest_sha256: &str) -> String {
    format!("{manifest_sha256}.json")
}

/// The manifest's sha256, `0x` and sixty-four lowercase hex digits.
pub fn manifest_sha256(manifest: &[u8]) -> String {
    zikaron::hexfmt::encode(&zikaron::cryptox::sha256(manifest))
}

/// What one verification found, for the file.
pub struct Found<'a> {
    pub manifest: &'a [u8],
    pub at: u64,
    pub kit: &'a KitFacts,
    pub records: &'a [RecordRow],
    /// The fragment the chain reading gave (`None`: no chain was read).
    pub fragment: Option<&'a Value>,
}

/// The file's value; the only source for writing.
pub fn value_of(f: &Found) -> Value {
    let mut m: Vec<(String, Value)> = Vec::new();
    let ok = f.kit.ok;
    m.push(("at".to_string(), Value::Int(f.at)));
    if let (true, Some(Value::Arr(chains))) = (ok, f.fragment.and_then(|x| x.member("basis")).and_then(|b| b.member("chains"))) {
        // Each chain read, with the window read: what the readers take of the basis, and nothing of whose keys.
        let keep = ["chainId", "fromBlock", "toBlock"];
        let chains = chains
            .iter()
            .map(|c| match c {
                Value::Obj(cells) => Value::Obj(cells.iter().filter(|(k, _)| keep.contains(&k.as_str())).cloned().collect()),
                other => other.clone(),
            })
            .collect();
        m.push(("basis".to_string(), Value::Obj(vec![("chains".to_string(), Value::Arr(chains))])));
    }
    m.push(("form".to_string(), Value::Str(FORM.to_string())));
    if ok {
        m.push(("kit".to_string(), Value::Str(f.kit.kit_id.clone())));
    }
    let said = if ok { zikaron_kit::tokens::KIT_OK.to_string() } else { f.kit.verdict.clone() };
    m.push(("kitVerdict".to_string(), Value::Obj(vec![("verdict".to_string(), Value::Str(said))])));
    m.push(("manifestSha256".to_string(), Value::Str(manifest_sha256(f.manifest))));
    let records: Vec<Value> = if ok {
        f.records
            .iter()
            .map(|r| {
                let anchor = match &r.first {
                    Some(a) => Value::Obj(vec![
                        ("blockNumber".to_string(), Value::Int(a.block_number)),
                        ("blockTimestamp".to_string(), Value::Int(a.block_timestamp)),
                        ("chainId".to_string(), Value::Int(a.chain_id)),
                        ("registry".to_string(), a.registry.clone().map(Value::Str).unwrap_or(Value::Null)),
                        ("tx".to_string(), Value::Str(a.tx.clone())),
                    ]),
                    None => Value::Null,
                };
                Value::Obj(vec![("anchor".to_string(), anchor), ("content".to_string(), Value::Str(r.content.clone()))])
            })
            .collect()
    } else {
        Vec::new()
    };
    m.push(("records".to_string(), Value::Arr(records)));
    Value::Obj(m)
}

/// Write the result file of one verification, replacing any earlier one for the same kit. Returns the path.
/// The bytes are first checked with the canonical reader: bytes it would refuse are an error, never written.
pub fn write(machine: &Path, f: &Found) -> Result<PathBuf, Fault> {
    let bytes = json::canon_bytes(&value_of(f));
    if let Err(t) = json::parse(&bytes) {
        return Err(Fault::known(crate::fault::Known::SettingsShape, format!("{FORM}: {t:?}")));
    }
    let sha = manifest_sha256(f.manifest);
    crate::home::put_at(&room(machine), &file_name(&sha), &bytes)?;
    Ok(path_of(machine, &sha))
}
