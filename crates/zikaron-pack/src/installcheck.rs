use crate::windows::{self, Made, Own};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MACHINE_ENV: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

pub const USER_ENV: &str = r"HKCU\Environment";

pub const UNINSTALL: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

pub const MENU_DIR: &str = r"Microsoft\Windows\Start Menu\Programs";

pub const MACHINE_FOLDERS: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

pub const USER_FOLDERS: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

pub const MACHINE_DESKTOP: &str = "Common Desktop";

pub const USER_DESKTOP: &str = "Desktop";

pub const MARKER: &str = "install-check-marker";

pub const READINGS: &str = "windows-check.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
    Text(String),
    Int(i64),
    Yes(bool),
    List(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub name: &'static str,
    pub facts: Vec<(&'static str, Fact)>,
    pub ok: bool,
}

impl Cell {
    pub fn new(name: &'static str) -> Cell {
        Cell { name, facts: Vec::new(), ok: true }
    }

    pub fn text(&mut self, k: &'static str, v: impl Into<String>) {
        self.facts.push((k, Fact::Text(v.into())));
    }

    pub fn int(&mut self, k: &'static str, v: i64) {
        self.facts.push((k, Fact::Int(v)));
    }

    pub fn list(&mut self, k: &'static str, v: Vec<String>) {
        self.facts.push((k, Fact::List(v)));
    }

    pub fn check(&mut self, k: &'static str, holds: bool) {
        self.facts.push((k, Fact::Yes(holds)));
        self.ok &= holds;
    }
}

pub fn escaped(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn fact_json(f: &Fact) -> String {
    match f {
        Fact::Text(t) => escaped(t),
        Fact::Int(n) => n.to_string(),
        Fact::Yes(b) => b.to_string(),
        Fact::List(v) => format!("[{}]", v.iter().map(|x| escaped(x)).collect::<Vec<_>>().join(",")),
    }
}

pub fn json(cells: &[Cell]) -> String {
    let rows: Vec<String> = cells
        .iter()
        .map(|c| {
            let facts: Vec<String> = c.facts.iter().map(|(k, v)| format!("{}:{}", escaped(k), fact_json(v))).collect();
            format!("{{\"name\":{},\"ok\":{},\"facts\":{{{}}}}}", escaped(c.name), c.ok, facts.join(","))
        })
        .collect();
    format!("{{\"cells\":[{}],\"ok\":{}}}\n", rows.join(","), !cells.is_empty() && cells.iter().all(|c| c.ok))
}

pub fn around(v: (u32, u32, u32)) -> Result<((u32, u32, u32), (u32, u32, u32)), String> {
    let higher = if v.2 < 65535 {
        (v.0, v.1, v.2 + 1)
    } else if v.1 < 255 {
        (v.0, v.1 + 1, 0)
    } else {
        return Err(format!("no installer version above {}", windows::version_text(v)));
    };
    let lower = if v.2 > 0 {
        (v.0, v.1, v.2 - 1)
    } else if v.1 > 0 {
        (v.0, v.1 - 1, 0)
    } else if v.0 > 0 {
        (v.0 - 1, 0, 0)
    } else {
        return Err(format!("no installer version below {}", windows::version_text(v)));
    };
    Ok((higher, lower))
}

pub fn reg_value(said: &str, name: &str) -> Option<String> {
    said.lines().find_map(|l| {
        let mut parts = l.trim_start().splitn(3, "    ");
        let (n, kind, value) = (parts.next()?, parts.next()?, parts.next().unwrap_or(""));
        (n.eq_ignore_ascii_case(name) && kind.starts_with("REG_")).then(|| value.to_string())
    })
}

pub fn arp_rows(said: &str) -> Vec<(String, String, String)> {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    for l in said.lines() {
        if l.starts_with("HKEY_") {
            rows.push((l.trim().to_string(), String::new(), String::new()));
            continue;
        }
        let Some(last) = rows.last_mut() else { continue };
        if let Some(v) = reg_value(l, "DisplayName") {
            last.1 = v;
        } else if let Some(v) = reg_value(l, "DisplayVersion") {
            last.2 = v;
        }
    }
    rows
}

pub fn expand(text: &str, var: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match var(name) {
                    Some(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn lnk_target(b: &[u8]) -> Option<String> {
    let u16_at = |i: usize| b.get(i..i.checked_add(2)?).map(|s| usize::from(u16::from_le_bytes([s[0], s[1]])));
    let u32_at = |i: usize| b.get(i..i.checked_add(4)?).and_then(|s| usize::try_from(u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok());
    let narrow = |i: usize| {
        let rest = b.get(i..)?;
        let end = rest.iter().position(|&c| c == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    };
    let wide = |i: usize| {
        let rest = b.get(i..)?;
        let units: Vec<u16> = rest.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        let end = units.iter().position(|&u| u == 0)?;
        Some(String::from_utf16_lossy(&units[..end]))
    };
    if u32_at(0)? != 0x4C {
        return None;
    }
    let flags = u32_at(0x14)?;
    let mut info: usize = 0x4C;
    if flags & 1 != 0 {
        info = info.checked_add(2)?.checked_add(u16_at(info)?)?;
    }
    if flags & 2 == 0 || u32_at(info.checked_add(8)?)? & 1 == 0 {
        return None;
    }
    let field = |k: usize| info.checked_add(u32_at(info.checked_add(k)?)?);
    if u32_at(info.checked_add(4)?)? >= 0x24 {
        Some(wide(field(0x1C)?)? + &wide(field(0x20)?)?)
    } else {
        Some(narrow(field(0x10)?)? + &narrow(field(0x18)?)?)
    }
}

pub fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_lowercase();
    !norm(a).is_empty() && norm(a) == norm(b)
}

pub fn on_path(path: &str, dir: &str) -> bool {
    path.split(';').any(|e| same_dir(e, dir))
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

fn query(key: &str, extra: &[&str]) -> (i32, String) {
    match Command::new("reg").arg("query").arg(key).args(extra).arg("/reg:64").output() {
        Ok(o) => (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned()),
        Err(e) => (-1, e.to_string()),
    }
}

fn read(key: &str, name: &str) -> Option<String> {
    let (code, said) = query(key, &["/v", name]);
    if code != 0 {
        return None;
    }
    reg_value(&said, name)
}

fn msiexec(args: &[&str], log: &Path) -> i32 {
    match Command::new("msiexec").args(args).arg("/l*v").arg(log).status() {
        Ok(s) => s.code().unwrap_or(-1),
        Err(_) => -1,
    }
}

fn installed(code: i32) -> bool {
    code == 0 || code == 3010
}

fn files_in(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn four(own: &Own) -> Vec<String> {
    let mut v = vec![own.window_exe.to_string(), own.cli_exe.to_string(), windows::LICENCE.to_string(), windows::NOTICES.to_string()];
    v.sort();
    v
}

fn paths_now() -> (String, String) {
    (read(MACHINE_ENV, "Path").unwrap_or_default(), read(USER_ENV, "Path").unwrap_or_default())
}

fn record(side: &str, own: &Own) -> Option<String> {
    read(&format!(r"{side}\{}", own.registry), windows::RECORD_VALUE)
}

fn products(own: &Own) -> Vec<String> {
    let (_, said) = query(UNINSTALL, &["/s"]);
    arp_rows(&said).into_iter().filter(|(_, n, _)| n == own.product).map(|(_, _, v)| v).collect()
}

fn by_name(c: &mut Cell, own: &Own, dir: &str) {
    let (machine, user) = paths_now();
    let var = |k: &str| std::env::var(k).ok();
    let path = format!("{};{}", expand(&machine, &var), expand(&user, &var));
    let stem = own.cli_exe.trim_end_matches(".exe");
    let found = Command::new("where.exe").arg(stem).env("PATH", &path).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string()).unwrap_or_default();
    c.text("foundByName", found.clone());
    c.check("foundInTheInstalledFolder", Path::new(&found).parent().is_some_and(|p| same_dir(&p.display().to_string(), dir)));
    let ran = Command::new(stem).arg("contract").env("PATH", &path).output();
    let (code, head) = match ran {
        Ok(o) => (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).chars().take(8).collect::<String>()),
        Err(e) => (-1, e.to_string()),
    };
    c.int("runByNameExit", i64::from(code));
    c.text("runByNameHead", head.clone());
    c.check("runsByName", code == 0 && head.starts_with('{'));
}

fn laid_in(c: &mut Cell, own: &Own, dir: &str) {
    let seen = files_in(dir);
    c.list("files", seen.clone());
    c.check("theFourFiles", seen == four(own));
}

fn shortcut(own: &Own) -> String {
    format!("{}.lnk", own.menu)
}

fn menu_item(base: &str, own: &Own) -> PathBuf {
    Path::new(base).join(MENU_DIR).join(shortcut(own))
}

fn desktop(machine: bool) -> String {
    let (key, name) = if machine { (MACHINE_FOLDERS, MACHINE_DESKTOP) } else { (USER_FOLDERS, USER_DESKTOP) };
    let var = |k: &str| std::env::var(k).ok();
    expand(&read(key, name).unwrap_or_default(), &var)
}

fn desktop_item(machine: bool, own: &Own) -> PathBuf {
    Path::new(&desktop(machine)).join(shortcut(own))
}

fn desktop_there(c: &mut Cell, machine: bool, own: &Own, dir: &str) {
    let item = desktop_item(machine, own);
    let target = std::fs::read(&item).ok().and_then(|b| lnk_target(&b)).unwrap_or_default();
    c.text("desktopItem", item.display().to_string());
    c.text("desktopItemTarget", target.clone());
    c.check("desktopItemThere", item.is_file());
    c.check("desktopItemOpensTheWindowProgram", same_dir(&target, &Path::new(dir).join(own.window_exe).display().to_string()));
    let other = desktop_item(!machine, own);
    c.text("otherDesktopItem", other.display().to_string());
    c.check("otherDesktopRead", Path::new(&desktop(!machine)).is_dir());
    c.check("notOnTheOtherDesktop", !other.exists());
}

fn desktop_none(c: &mut Cell, machine: bool, own: &Own) {
    let item = desktop_item(machine, own);
    c.text("desktopItem", item.display().to_string());
    c.check("desktopRead", Path::new(&desktop(machine)).is_dir());
    c.check("noDesktopItem", !item.exists());
}

pub fn run(root: &Path, dist: &Path, out: &Path, own: &Own) -> Result<Vec<Cell>, String> {
    if !cfg!(windows) {
        return Err("windows-check installs and removes the installer on this machine: it runs on Windows only".into());
    }
    let version = windows::version(root)?;
    let v = windows::msi_version(&version)?;
    let laid = dist.join(windows::folder_name(own, &version));
    let msi = dist.join(windows::msi_name(own, &version));
    if !msi.is_file() || !laid.is_dir() {
        return Err(format!("{} and {} are made by `windows` first", msi.display(), laid.display()));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let work = std::env::temp_dir().join(format!("windows-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let got = cells_of(root, out, &work, own, &laid, &msi, v);
    let _ = std::fs::remove_dir_all(&work);
    got
}

fn cells_of(root: &Path, out: &Path, work: &Path, own: &Own, laid: &Path, msi: &Path, v: (u32, u32, u32)) -> Result<Vec<Cell>, String> {
    let (hi, lo) = around(v)?;
    let other = |v: (u32, u32, u32), into: &str| -> Result<PathBuf, String> {
        match windows::make_msi(root, laid, &work.join(into), &windows::version_text(v), own, windows::TARGET, &mut |a| windows::run_wix(a, root))? {
            Made::Msi(p) => Ok(p),
            other => Err(format!("{into}: {other:?}")),
        }
    };
    let higher = other(hi, "higher")?;
    let lower = other(lo, "lower")?;
    let (msi_s, higher_s, lower_s) = (msi.display().to_string(), higher.display().to_string(), lower.display().to_string());
    let log = |n: &str| out.join(format!("{n}.log"));
    let mut cells = Vec::new();

    let mut c = Cell::new("noMachinePaths");
    let cwd = std::env::current_dir().ok().map(|p| p.display().to_string());
    let needles = crate::paths::needles(|k| std::env::var(k).ok(), cwd);
    let bytes = std::fs::read(&msi).map_err(|e| format!("{msi_s}: {e}"))?;
    let hits: Vec<String> = crate::paths::found(&bytes, &needles).into_iter().map(|(p, at, form)| format!("{form} {p} at {at}")).collect();
    c.list("searched", needles.clone());
    c.list("hits", hits.clone());
    c.check("none", hits.is_empty());
    cells.push(c);

    let data = Path::new(&env("LOCALAPPDATA")).join(own.data);
    let marker = data.join(MARKER);
    let made_data = !data.exists();
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::write(&marker, b"kept");

    let machine_dir = Path::new(&env("ProgramW6432")).join(own.folder).display().to_string();
    let mut c = Cell::new("machineInstall");
    let code = msiexec(&["/i", &msi_s, "/qn", "/norestart", "ALLUSERS=1"], &log("machine-install"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let rec = record("HKLM", own).unwrap_or_default();
    c.text("machineRecord", rec.clone());
    c.check("recordIsTheProgramsFolder", same_dir(&rec, &machine_dir));
    let (wide, narrow) = (env("ProgramW6432"), env("ProgramFiles(x86)"));
    c.text("programFiles64", wide.clone());
    c.text("programFiles32", narrow.clone());
    let under = Path::new(&rec).parent().map(|p| p.display().to_string()).unwrap_or_default();
    c.check("inThe64BitProgramFiles", !wide.is_empty() && same_dir(&under, &wide) && !same_dir(&under, &narrow));
    c.check("noUserRecord", record("HKCU", own).is_none());
    laid_in(&mut c, own, &rec);
    let (mp, up) = paths_now();
    c.text("machinePath", mp.clone());
    c.check("onMachinePath", on_path(&mp, &rec));
    c.check("notOnUserPath", !on_path(&up, &rec));
    let item = menu_item(&env("ProgramData"), own);
    c.text("menuItem", item.display().to_string());
    c.check("menuItemThere", item.is_file());
    desktop_there(&mut c, true, own, &rec);
    by_name(&mut c, own, &rec);
    cells.push(c);

    let mut c = Cell::new("sameVersionAgain");
    let code = msiexec(&["/i", &msi_s, "/qn", "/norestart", "ALLUSERS=1"], &log("same-again"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let listed = products(own);
    c.list("listedVersions", listed.clone());
    c.check("listedOnce", listed.len() == 1);
    cells.push(c);

    let mut c = Cell::new("upgrade");
    let code = msiexec(&["/i", &higher_s, "/qn", "/norestart", "ALLUSERS=1"], &log("upgrade"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let listed = products(own);
    c.list("listedVersions", listed.clone());
    c.check("onlyTheHigherListed", listed == [windows::version_text(hi)]);
    let rec = record("HKLM", own).unwrap_or_default();
    c.text("machineRecord", rec.clone());
    laid_in(&mut c, own, &rec);
    desktop_there(&mut c, true, own, &rec);
    by_name(&mut c, own, &rec);
    cells.push(c);

    let mut c = Cell::new("downgradeRefused");
    let code = msiexec(&["/i", &lower_s, "/qn", "/norestart", "ALLUSERS=1"], &log("downgrade"));
    c.int("exit", i64::from(code));
    c.check("refused", !installed(code));
    let listed = products(own);
    c.list("listedVersions", listed.clone());
    c.check("theHigherStays", listed == [windows::version_text(hi)]);
    laid_in(&mut c, own, &rec);
    cells.push(c);

    let mut c = Cell::new("machineRemove");
    let code = msiexec(&["/x", &higher_s, "/qn", "/norestart"], &log("machine-remove"));
    c.int("exit", i64::from(code));
    c.check("removed", installed(code));
    c.check("folderGone", !Path::new(&machine_dir).exists());
    c.check("recordGone", record("HKLM", own).is_none());
    let (mp, _) = paths_now();
    c.text("machinePath", mp.clone());
    c.check("offMachinePath", !on_path(&mp, &machine_dir));
    c.check("menuItemGone", !menu_item(&env("ProgramData"), own).exists());
    desktop_none(&mut c, true, own);
    c.check("listedNone", products(own).is_empty());
    c.check("dataKept", marker.is_file());
    cells.push(c);

    let mut c = Cell::new("userInstall");
    let code = msiexec(&["/i", &msi_s, "/qn", "/norestart", "ALLUSERS=2", "MSIINSTALLPERUSER=1"], &log("user-install"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let rec = record("HKCU", own).unwrap_or_default();
    c.text("userRecord", rec.clone());
    c.check("recordUnderTheUsersFolder", !rec.is_empty() && rec.to_lowercase().starts_with(&env("LOCALAPPDATA").to_lowercase()));
    c.check("noMachineRecord", record("HKLM", own).is_none());
    laid_in(&mut c, own, &rec);
    c.check("recordIsTheCommandLinesFolder", Path::new(&rec).join(own.cli_exe).is_file());
    let (mp, up) = paths_now();
    c.text("userPath", up.clone());
    c.check("onUserPath", on_path(&up, &rec));
    c.check("notOnMachinePath", !on_path(&mp, &rec));
    let item = menu_item(&env("APPDATA"), own);
    c.text("menuItem", item.display().to_string());
    c.check("menuItemThere", item.is_file());
    desktop_there(&mut c, false, own, &rec);
    by_name(&mut c, own, &rec);
    cells.push(c);

    let mut c = Cell::new("userRemove");
    let code = msiexec(&["/x", &msi_s, "/qn", "/norestart"], &log("user-remove"));
    c.int("exit", i64::from(code));
    c.check("removed", installed(code));
    c.check("folderGone", !rec.is_empty() && !Path::new(&rec).exists());
    c.check("recordGone", record("HKCU", own).is_none());
    let (_, up) = paths_now();
    c.text("userPath", up.clone());
    c.check("offUserPath", !on_path(&up, &rec));
    c.check("menuItemGone", !menu_item(&env("APPDATA"), own).exists());
    desktop_none(&mut c, false, own);
    c.check("dataKept", marker.is_file());
    cells.push(c);

    let mut c = Cell::new("withoutPathInstall");
    let code = msiexec(&["/i", &msi_s, "/qn", "/norestart", "ALLUSERS=2", "MSIINSTALLPERUSER=1", "ADDLOCAL=Program"], &log("without-path-install"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let rec = record("HKCU", own).unwrap_or_default();
    c.text("userRecord", rec.clone());
    c.check("recordIsTheCommandLinesFolder", !rec.is_empty() && Path::new(&rec).join(own.cli_exe).is_file());
    let (mp, up) = paths_now();
    c.text("userPath", up.clone());
    c.text("machinePath", mp.clone());
    c.check("offUserPath", !on_path(&up, &rec));
    c.check("offMachinePath", !on_path(&mp, &rec));
    cells.push(c);

    let mut c = Cell::new("withoutPathRemove");
    let code = msiexec(&["/x", &msi_s, "/qn", "/norestart"], &log("without-path-remove"));
    c.int("exit", i64::from(code));
    c.check("removed", installed(code));
    c.check("folderGone", !rec.is_empty() && !Path::new(&rec).exists());
    c.check("recordGone", record("HKCU", own).is_none());
    c.check("listedNone", products(own).is_empty());
    let (mp, up) = paths_now();
    c.check("offUserPath", !on_path(&up, &rec));
    c.check("offMachinePath", !on_path(&mp, &rec));
    cells.push(c);

    let mut c = Cell::new("withoutDesktopInstall");
    let code = msiexec(&["/i", &msi_s, "/qn", "/norestart", "ALLUSERS=2", "MSIINSTALLPERUSER=1", "ADDLOCAL=Program,OnPath"], &log("without-desktop-install"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let rec = record("HKCU", own).unwrap_or_default();
    c.text("userRecord", rec.clone());
    c.check("recordIsTheCommandLinesFolder", !rec.is_empty() && Path::new(&rec).join(own.cli_exe).is_file());
    let (_, up) = paths_now();
    c.check("onUserPath", on_path(&up, &rec));
    desktop_none(&mut c, false, own);
    cells.push(c);

    let mut c = Cell::new("withoutDesktopUpgrade");
    let code = msiexec(&["/i", &higher_s, "/qn", "/norestart", "ALLUSERS=2", "MSIINSTALLPERUSER=1"], &log("without-desktop-upgrade"));
    c.int("exit", i64::from(code));
    c.check("installed", installed(code));
    let listed = products(own);
    c.list("listedVersions", listed.clone());
    c.check("onlyTheHigherListed", listed == [windows::version_text(hi)]);
    let rec = record("HKCU", own).unwrap_or_default();
    c.text("userRecord", rec.clone());
    laid_in(&mut c, own, &rec);
    let (_, up) = paths_now();
    c.check("stillOnUserPath", on_path(&up, &rec));
    desktop_none(&mut c, false, own);
    cells.push(c);

    let mut c = Cell::new("withoutDesktopRemove");
    let code = msiexec(&["/x", &higher_s, "/qn", "/norestart"], &log("without-desktop-remove"));
    c.int("exit", i64::from(code));
    c.check("removed", installed(code));
    c.check("folderGone", !rec.is_empty() && !Path::new(&rec).exists());
    c.check("recordGone", record("HKCU", own).is_none());
    c.check("listedNone", products(own).is_empty());
    let (_, up) = paths_now();
    c.check("offUserPath", !on_path(&up, &rec));
    desktop_none(&mut c, false, own);
    cells.push(c);

    let _ = std::fs::remove_file(&marker);
    if made_data {
        let _ = std::fs::remove_dir(&data);
    }
    std::fs::write(out.join(READINGS), json(&cells)).map_err(|e| format!("{}: {e}", out.join(READINGS).display()))?;
    Ok(cells)
}
