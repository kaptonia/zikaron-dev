//! What a home's settings say about where its anchors are: the chain, the registry contract and the block to scan
//! from (law §9.4's basis fields), and the nodes to ask. The settings file is the desktop's (`settings/desk.json`,
//! sealed as `Doc::Settings`); these four members are read here only, by the desktop and by the command line
//! reading a home with the credential alike.

use zikaron::json::Value;

/// The settings file's name, in a home's settings room.
pub const SETTINGS_FILE: &str = "desk.json";

/// The four members' names.
pub const CHAIN_ID: &str = "chainId";
pub const REGISTRY: &str = "registry";
pub const FROM_BLOCK: &str = "fromBlock";
pub const ENDPOINTS: &str = "endpoints";
/// The chains this home anchored on before it moved to the one it anchors on now: each read with the rest of its
/// basis (law §9.4: `chains`), none anchored on again but for what every chain of a basis takes (a succession, a
/// migration, law §5.7).
pub const EARLIER: &str = "earlier";
/// The address the home publishes its record packages at (a grant package's publish pointer, kit/2 §5).
pub const PUBLISH: &str = "publish";

/// A chain of the basis that is not the anchoring one: its chain, registry and the block it is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Earlier {
    pub chain_id: u64,
    pub registry: [u8; 20],
    pub from_block: u64,
}

impl Earlier {
    /// As the settings write it: `{chainId, fromBlock, registry}`.
    pub fn value(&self) -> Value {
        Value::Obj(vec![
            (CHAIN_ID.to_string(), Value::Int(self.chain_id)),
            (FROM_BLOCK.to_string(), Value::Int(self.from_block)),
            (REGISTRY.to_string(), Value::Str(zikaron::hexfmt::encode(&self.registry))),
        ])
    }
}

/// The earlier chains as the settings hold them, in the order they were added (the first is the chain the home was
/// made on). An item of another shape is not a chain.
pub fn earlier_of(v: &Value) -> Vec<Earlier> {
    let Some(Value::Arr(a)) = v.member(EARLIER) else { return Vec::new() };
    a.iter()
        .filter_map(|x| {
            let chain_id = match x.member(CHAIN_ID) {
                Some(Value::Int(n)) => *n,
                _ => return None,
            };
            let from_block = match x.member(FROM_BLOCK) {
                Some(Value::Int(n)) => *n,
                _ => return None,
            };
            let registry = registry_of(x.member(REGISTRY))?;
            Some(Earlier { chain_id, registry, from_block })
        })
        .collect()
}

fn registry_of(v: Option<&Value>) -> Option<[u8; 20]> {
    match v {
        Some(Value::Str(s)) => {
            let low = s.trim().to_ascii_lowercase();
            if zikaron::hexfmt::is_hex20(&low) {
                zikaron::hexfmt::decode(&low).and_then(|b| <[u8; 20]>::try_from(b.as_slice()).ok())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The four fields as the settings hold them: a chain and a registry not set are `None`, a start block not set
/// is block 0, no nodes is an empty list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    pub chain_id: Option<u64>,
    pub registry: Option<[u8; 20]>,
    pub from_block: u64,
    /// The nodes, each as written (`<chain id>=<url>`, the address possibly carrying a key): read as text, their
    /// form judged where they are used, so one that does not read is reported there and never dropped here.
    pub endpoints: Vec<String>,
    /// The chains anchored on before, oldest first ([`EARLIER`]).
    pub earlier: Vec<Earlier>,
    /// The publish address as the settings hold it ([`PUBLISH`]; the desktop writes only an `https://` base).
    pub publish: Option<String>,
}

impl Ground {
    /// Every chain of the basis other than the anchoring one: the earlier chains, each once.
    pub fn other_chains(&self) -> Vec<u64> {
        let mut out: Vec<u64> = Vec::new();
        for e in &self.earlier {
            if Some(e.chain_id) != self.chain_id && !out.contains(&e.chain_id) {
                out.push(e.chain_id);
            }
        }
        out
    }

    /// The registry and start block this home reads `chain` with: the anchoring chain's, or an earlier chain's.
    pub fn window_of(&self, chain: u64) -> Option<([u8; 20], u64)> {
        if Some(chain) == self.chain_id {
            return self.registry.map(|r| (r, self.from_block));
        }
        self.earlier.iter().find(|e| e.chain_id == chain).map(|e| (e.registry, e.from_block))
    }

    /// Whether this home anchors at all: a chain and a node set.
    pub fn can_anchor(&self) -> bool {
        self.chain_id.is_some() && !self.endpoints.is_empty()
    }

    /// The chain a queue row or record written before rows named their chain is read as: the chain the home was made
    /// on (the first earlier chain, else the anchoring chain; 0 when none is set).
    pub fn home_chain(&self) -> u64 {
        self.earlier.first().map(|e| e.chain_id).or(self.chain_id).unwrap_or(0)
    }
}

/// Read the four from the settings' value. A member of another shape reads as not set (a registry that is not
/// forty hex digits included); in the node list, an item that is not text is not a node.
pub fn of_settings(v: &Value) -> Ground {
    let registry = registry_of(v.member(REGISTRY));
    Ground {
        chain_id: match v.member(CHAIN_ID) {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        },
        registry,
        from_block: match v.member(FROM_BLOCK) {
            Some(Value::Int(n)) => *n,
            _ => 0,
        },
        endpoints: match v.member(ENDPOINTS) {
            Some(Value::Arr(a)) => a
                .iter()
                .filter_map(|x| match x {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        },
        earlier: earlier_of(v),
        publish: match v.member(PUBLISH) {
            Some(Value::Str(x)) => Some(x.clone()),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_read_as_set_or_not_set() {
        let v = zikaron::json::parse(br#"{"chainId":11155111,"endpoints":["11155111=https://a.example/k","x",7],"fromBlock":7,"registry":"0x36EA8A857A5FE813429D4D9947000C644A88809A"}"#).ok().expect("json");
        let g = of_settings(&v);
        assert_eq!(g.chain_id, Some(11155111));
        assert_eq!(g.from_block, 7);
        assert_eq!(g.registry.map(|r| r[0]), Some(0x36), "大小写不论");
        assert_eq!(g.endpoints, vec!["11155111=https://a.example/k".to_string(), "x".to_string()], "节点照写的原样读,形在用处判;不是字的不算节点");
        let none = of_settings(&zikaron::json::parse(br#"{"chainId":"1","endpoints":"1=http://a","registry":"0x12"}"#).ok().expect("json"));
        assert_eq!(none, Ground::default(), "形不对的读作没设");
    }
}
