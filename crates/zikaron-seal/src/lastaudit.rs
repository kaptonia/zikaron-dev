//! The last self-audit's anchored set, as a home keeps it (`settings/last-audit.json`, sealed as `Doc::LastAudit`):
//! each ledger entry some counted record anchors, with the chain and transaction of its earliest anchor, the audit's
//! time, and whether that audit read everything it was to read. The desktop writes it after every self-audit; the
//! desktop and the command line read it alike (the start-up lamps, a record package's `anchors`).

use zikaron::json::Value;

/// The file's name in the home's settings room.
pub const FILE: &str = "last-audit.json";

/// What the file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anchored {
    /// Entry id, and the (chain id, transaction) of its earliest anchor.
    pub rows: Vec<(String, (u64, String))>,
    pub at: u64,
    pub whole: bool,
}

/// The file's plain bytes for these rows (canonical JSON).
pub fn bytes(a: &Anchored) -> Vec<u8> {
    let arr: Vec<Value> = a
        .rows
        .iter()
        .map(|(id, (chain, tx))| {
            Value::Obj(vec![
                ("chain".to_string(), Value::Int(*chain)),
                ("id".to_string(), Value::Str(id.clone())),
                ("tx".to_string(), Value::Str(tx.clone())),
            ])
        })
        .collect();
    zikaron::json::canon_bytes(&Value::Obj(vec![
        ("anchored".to_string(), Value::Arr(arr)),
        ("at".to_string(), Value::Int(a.at)),
        ("whole".to_string(), Value::Bool(a.whole)),
    ]))
}

/// Read the file's plain bytes. Anything but this shape is refused (a row without its three cells, no `whole`):
/// never read as an empty set.
pub fn parse(plain: &[u8]) -> Result<Anchored, String> {
    let v = zikaron::json::parse(plain).map_err(|t| format!("{t:?}"))?;
    let (Some(Value::Arr(rows)), Some(Value::Int(at))) = (v.member("anchored"), v.member("at")) else {
        return Err("shape".to_string());
    };
    let mut out = Vec::new();
    for r in rows {
        match (r.member("id"), r.member("chain"), r.member("tx")) {
            (Some(Value::Str(id)), Some(Value::Int(chain)), Some(Value::Str(tx))) => out.push((id.clone(), (*chain, tx.clone()))),
            _ => return Err("row".to_string()),
        }
    }
    let Some(Value::Bool(whole)) = v.member("whole") else { return Err("whole".to_string()) };
    Ok(Anchored { rows: out, at: *at, whole: *whole })
}
