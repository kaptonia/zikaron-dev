//! Closed tables of `zikaron.kit/2` (`base/docs/zikaron-kit-v2.md` §8) that differ from `zikaron.kit/1`'s: the
//! spec literal, the kit verdicts (no proof files, a directory original's content), the manifest rule names,
//! the grant-package tokens, the layout literals of §4 and §5, and every output key. The vocabularies the two
//! laws share are the `zikaron.kit/1` crate's own and are used from there: the badge tokens and prefix and cap
//! (§3), the check tokens, states, reasons and verdicts (§7), the chain tokens and failing kinds (§7.5).

/// The trace mark of this law's core (diagnostic only, never a decision).
pub const K4: &str = "K4";

/// The manifest's spec literal (§4.3).
pub const SPEC_KIT: &str = "zikaron.kit/2";

/// The 18-byte header of the one-file form and its line feed (§4.1a).
pub const ONE_FILE_MAGIC: &[u8] = b"zikaron-kit-file/1\n";

/// The kit path of the manifest (§4.3).
pub const MANIFEST: &str = "manifest.json";

/// The grant package's badge payload (§5.1).
pub const GRANT_CODE: &str = "files/zikaron-grant.txt";

/// The directory of a grant package's terms documents (§5.1, §5.3).
pub const TERMS_PREFIX: &str = "files/terms/";

/// The record kit verdicts of §4.4 and §4.1 (`KIT_OK` is the kit/1 crate's one success word).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KitToken {
    Unreadable,
    ManifestAbsent,
    Manifest,
    EntryBytes,
    File,
    Content,
    Extra,
}

impl KitToken {
    pub fn as_str(self) -> &'static str {
        match self {
            KitToken::Unreadable => "E_KIT_UNREADABLE",
            KitToken::ManifestAbsent => "E_KIT_MANIFEST_ABSENT",
            KitToken::Manifest => "E_KIT_MANIFEST",
            KitToken::EntryBytes => "E_KIT_ENTRY_BYTES",
            KitToken::File => "E_KIT_FILE",
            KitToken::Content => "E_KIT_CONTENT",
            KitToken::Extra => "E_KIT_EXTRA",
        }
    }
}

/// The manifest rule names of §4.3, in the order the rules are decided.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    Canonical,
    Members,
    Spec,
    Root,
    Entries,
    Files,
    Contents,
    AnchoredOn,
    Anchors,
    NoteMd,
}

impl Rule {
    pub fn as_str(self) -> &'static str {
        match self {
            Rule::Canonical => "canonical",
            Rule::Members => "members",
            Rule::Spec => "spec",
            Rule::Root => "root",
            Rule::Entries => "entries",
            Rule::Files => "files",
            Rule::Contents => "contents",
            Rule::AnchoredOn => "anchoredOn",
            Rule::Anchors => "anchors",
            Rule::NoteMd => "note_md",
        }
    }
}

/// The grant-package tokens of §5.2 steps 2 and 4 to 7.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpToken {
    NoCode,
    Root,
    Uncarried,
    Content,
    Terms,
}

impl GpToken {
    pub fn as_str(self) -> &'static str {
        match self {
            GpToken::NoCode => "E_GP_NO_CODE",
            GpToken::Root => "E_GP_ROOT",
            GpToken::Uncarried => "E_GP_UNCARRIED",
            GpToken::Content => "E_GP_CONTENT",
            GpToken::Terms => "E_GP_TERMS",
        }
    }
}

/// The grant package's success word (§5.3).
pub const GP_OK: &str = "GP_OK";

/// Keys of every result object this law writes (§3, §4.4, §5.3, §7.3, §7.5) and of the manifest it reads
/// (§4.3) and the directory manifest it computes (§4.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Ok,
    Token,
    Index,
    Inner,
    Payload,
    Grants,
    Verdict,
    Subject,
    KitId,
    Counts,
    Entries,
    Files,
    InvalidEntries,
    EntryId,
    Contents,
    Hops,
    Root,
    Terms,
    Content,
    Path,
    Sha256,
    Size,
    NameMd,
    Spec,
    AnchoredOn,
    Anchors,
    NoteMd,
    ChainId,
    Registry,
    FromBlock,
    Tx,
    Basis,
    Checks,
    Failed,
    N,
    State,
    Reason,
    Links,
    Failing,
    Kind,
}

impl Key {
    pub fn as_str(self) -> &'static str {
        match self {
            Key::Ok => "ok",
            Key::Token => "token",
            Key::Index => "index",
            Key::Inner => "inner",
            Key::Payload => "payload",
            Key::Grants => "grants",
            Key::Verdict => "verdict",
            Key::Subject => "subject",
            Key::KitId => "kit_id",
            Key::Counts => "counts",
            Key::Entries => "entries",
            Key::Files => "files",
            Key::InvalidEntries => "invalid_entries",
            Key::EntryId => "entry_id",
            Key::Contents => "contents",
            Key::Hops => "hops",
            Key::Root => "root",
            Key::Terms => "terms",
            Key::Content => "content",
            Key::Path => "path",
            Key::Sha256 => "sha256",
            Key::Size => "size",
            Key::NameMd => "name_md",
            Key::Spec => "spec",
            Key::AnchoredOn => "anchoredOn",
            Key::Anchors => "anchors",
            Key::NoteMd => "note_md",
            Key::ChainId => "chainId",
            Key::Registry => "registry",
            Key::FromBlock => "fromBlock",
            Key::Tx => "tx",
            Key::Basis => "basis",
            Key::Checks => "checks",
            Key::Failed => "failed",
            Key::N => "n",
            Key::State => "state",
            Key::Reason => "reason",
            Key::Links => "links",
            Key::Failing => "failing",
            Key::Kind => "kind",
        }
    }
}
