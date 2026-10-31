//! Derivation literals: the ZIKARON row of the shared family derivation-path table.
//!
//! Path form `m/44'/60'/project'/group/index`. The project number, group number, the two roles' indices and
//! the recovery word count live only in this table; the `zikaron/1` spec does not define them.

use crate::roles::Role;

/// BIP-44 purpose.
pub const PURPOSE: u32 = 44;
/// Ethereum coin type.
pub const COIN: u32 = 60;
/// ZIKARON's project number in the family table (account level).
pub const PROJECT: u32 = 0;
/// Group number within the project.
pub const GROUP: u32 = 0;
/// Recorder key index.
pub const AUTHOR_INDEX: u32 = 0;
/// User key index.
pub const GRANTEE_INDEX: u32 = 1;
/// Hardened bit.
pub const HARDENED: u32 = 0x8000_0000;
/// Recovery word count (English word list).
pub const WORDS: usize = 12;
/// Entropy length matching the word count (bytes).
pub const ENTROPY_BYTES: usize = 16;

/// The role's index in the table.
pub fn index_of(role: Role) -> u32 {
    match role {
        Role::Author => AUTHOR_INDEX,
        Role::Grantee => GRANTEE_INDEX,
    }
}

/// The role's derivation path (per-level indices, the first three hardened).
pub fn path(role: Role) -> [u32; 5] {
    path_at(role, GROUP)
}

/// The role's derivation path at group `group`: a seat's key of that group under one set of recovery words. Group
/// [`GROUP`] is the first key; a key rotated under the same words takes the group of its generation, so every
/// generation of one seat is a key of its own and the words recover each one.
pub fn path_at(role: Role, group: u32) -> [u32; 5] {
    [PURPOSE | HARDENED, COIN | HARDENED, PROJECT | HARDENED, group, index_of(role)]
}

/// The most groups a recovery reading searches for a seat's key in office (groups 0 to this, inclusive).
pub const GROUPS_SEARCHED: u32 = 64;

/// The role's derivation path as text (`m/44'/60'/0'/0/0` form).
pub fn path_text(role: Role) -> String {
    path_text_at(role, GROUP)
}

/// [`path_at`] as text (`m/44'/60'/0'/g/i` form).
pub fn path_text_at(role: Role, group: u32) -> String {
    format!("m/{PURPOSE}'/{COIN}'/{PROJECT}'/{group}/{}", index_of(role))
}
