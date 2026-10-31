//! The `zikaron.kit/2` core (`base/docs/zikaron-kit-v2.md`, release digest `0x6daf50a3…7fd0e`, §10.5), beside
//! the `zikaron.kit/1` core of this crate, which stays as it is and reads the documents of that law. It embeds
//! the `zikaron/2` core ([`zikaron::v2`], §10.4) and through it the `zikaron/1` core.
//!
//! - [`doc`] `accept` by spec (§1) and badge payloads (§3).
//! - [`kit`] the record kit, directory and one-file (§4), and the grant package (§5).
//! - [`read`] reachability and anchoring as read (§6), the grant check, the ledger link and the chain check
//!   (§7).
//! - [`dispatch`] one entrance that reads a document under the law its `spec` names.
//! - [`tokens`] the closed tables this law changes.

pub mod dispatch;
pub mod doc;
pub mod kit;
pub mod read;
pub mod tokens;
