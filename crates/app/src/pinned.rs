//! Values this binary pins from the protocol base. They are copied into the app's own sources so the build
//! never reads `base/`; tests compare them with `BASE-LOCK.json` (`codeHash`, `coreDigest`, `coreDigestV2`, `kitDigestV2`).

/// The registry build's runtime code hash (keccak-256 of the runtime bytecode), `0x` and sixty-four lowercase
/// hex digits: `base/zikaron-core/contracts/CODEHASH.md`. Pinned once, where the deployments are
/// (`zikaron_anchor::deploy`), for the desktop and the command line alike.
pub use zikaron_anchor::deploy::CODE_HASH;

/// The release digest of the `zikaron/1` core that performs every audit in this binary: `base/zikaron-v1.md`
/// §12.5.
pub const CORE_DIGEST: &str = "0xbecfb6f0d0f8b71c314f1b2efef414abfb6df74b711ca8f81efdef685d0132fc";

/// The release digest of the `zikaron/2` core: `base/docs/zikaron-v2.md` §12.5 (it embeds [`CORE_DIGEST`] for a
/// continued ledger's old segment, §12.6).
pub const CORE_DIGEST_V2: &str = "0x42ade567a7697457c807ec30507f3c4b022841dc5cc1feaba63e226602a9350e";

/// The release digest of the `zikaron.kit/2` core: `base/docs/zikaron-kit-v2.md` §10.5 (it embeds
/// [`CORE_DIGEST_V2`], §10.4).
pub const KIT_DIGEST_V2: &str = "0x6daf50a36b10d3cda520aea06961492c3a9de7f752db774fb953532c2ec7fd0e";

#[cfg(test)]
mod tests {
    /// The pinned digests equal the base lock's (`coreDigest`, `coreDigestV2`, `kitDigestV2`): a digest copied
    /// wrong here would name a core this binary does not run.
    #[test]
    fn pinned_core_digests_equal_the_base_lock() {
        let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../BASE-LOCK.json")).expect("BASE-LOCK.json");
        for (key, pinned) in [
            ("coreDigest", super::CORE_DIGEST),
            ("coreDigestV2", super::CORE_DIGEST_V2),
            ("kitDigestV2", super::KIT_DIGEST_V2),
        ] {
            let needle = format!("\"{key}\": \"{pinned}\"");
            assert!(lock.contains(&needle), "BASE-LOCK.json does not pin {key} = {pinned}");
        }
    }
}
