//! The plain exports this machine wrote, and clearing them, the desktop's side: the list of plain exports the kits
//! index does not hold (grant packages, ledger mirrors) kept sealed in the machine directory, and the clean-up over
//! it and the index. What is listed, how each export is judged and how it goes are the sealed layer's one judgement
//! (`zikaron_seal::exports`), the command line's `clean` too.

use crate::fault::{Fault, Known};
use std::path::{Path, PathBuf};

pub use zikaron_seal::exports::{Item, Kind, Plan, Row, Why, FILE};

fn path_in(machine: &Path) -> PathBuf {
    machine.join(crate::kitsindex::DIR).join(FILE)
}

/// The word that, given to a clean-up, removes what is still as written (any other word is refused, none only lists).
pub const YES: &str = "yes";

/// The list; none written yet is no rows. A list that does not read is refused by name, never read as empty.
pub fn read(machine: &Path) -> Result<Vec<Row>, Fault> {
    let p = path_in(machine);
    let Some(bytes) = crate::local::read(&p, crate::local::Doc::Exports)? else { return Ok(Vec::new()) };
    zikaron_seal::exports::parse(&bytes).map_err(|w| Fault::known(Known::SettingsShape, format!("{}: {w}", p.display())))
}

fn write(machine: &Path, rows: &[Row]) -> Result<(), Fault> {
    crate::local::put(&machine.join(crate::kitsindex::DIR), FILE, crate::local::Doc::Exports, &zikaron_seal::exports::render(rows))
}

/// List a plain export just written at `path`, replacing a row at the same place (`zikaron_seal::exports::listed`, the
/// command line's rule too).
pub fn record_plain(path: &Path, kind: Kind) -> Result<(), Fault> {
    let machine = crate::home::machine_dir()?;
    let at = crate::home::plain_path(path.to_path_buf());
    let rows = zikaron_seal::exports::listed(&read(&machine)?, kind, &at, crate::lastread::now_secs()).ok_or_else(|| Fault::known(Known::FileMissing, path.display().to_string()))?;
    write(&machine, &rows)
}

/// The kits index's bytes as they stand (none: nothing listed); one that does not read is refused by name
/// (`zikaron_seal::exports::index_at`, the command line's too).
fn index_bytes(machine: &Path) -> Result<Option<Vec<u8>>, Fault> {
    Ok(zikaron_seal::exports::index_at(machine)?)
}

/// What a clean-up would do now (`zikaron_seal::exports::plan` over the kits index and the list).
pub fn plan(machine: &Path) -> Result<Plan, Fault> {
    let index = index_bytes(machine)?.map(|b| zikaron_seal::exports::index_rows(&b)).transpose()?.unwrap_or_default();
    Ok(zikaron_seal::exports::plan(&index, &read(machine)?))
}

/// Clear the plain exports: the plan judged again now and carried out, then the kits index and the list rewritten
/// without what went. What is kept, and what failed to go, is answered with why.
pub fn clean(machine: &Path) -> Result<Plan, Fault> {
    let done = zikaron_seal::exports::remove(plan(machine)?);
    let gone = done.removed_paths();
    if let Some(b) = index_bytes(machine)? {
        if let Some(next) = zikaron_seal::exports::index_without(&b, &gone) {
            crate::home::put_at(&machine.join(crate::kitsindex::DIR), crate::kitsindex::FILE, &next)?;
        }
    }
    let rows: Vec<Row> = read(machine)?.into_iter().filter(|r| !gone.contains(&r.path)).collect();
    write(machine, &rows)?;
    Ok(done)
}
