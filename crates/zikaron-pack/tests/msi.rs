use std::path::{Path, PathBuf};
use zikaron_pack::installcheck as check;
use zikaron_pack::own::WINDOWS;
use zikaron_pack::windows::{self as w, Made};

fn root() -> PathBuf {
    w::plain(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("zikaron-pack-msi-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch");
    d
}

#[test]
fn an_installer_takes_three_numbers_within_the_installers_bounds() {
    assert_eq!(w::msi_version("0.2.2"), Ok((0, 2, 2)));
    assert_eq!(w::msi_version("255.255.65535"), Ok((255, 255, 65535)));
    assert_eq!(w::msi_version("0.0.0"), Ok((0, 0, 0)));
    for (bad, form) in [
        ("0.2", "two parts"),
        ("0.2.2.1", "four parts"),
        ("0.1.2-android.2", "a suffix"),
        ("0.2.2+b", "build metadata"),
        ("256.0.0", "first past 255"),
        ("0.256.0", "second past 255"),
        ("0.0.65536", "third past 65535"),
        ("0.0.4294967296", "third past what 32 bits hold"),
        ("+1.2.3", "a sign"),
        ("1..3", "an empty part"),
        ("", "nothing"),
    ] {
        let e = w::msi_version(bad).expect_err(form);
        assert!(e.contains(&format!("{bad:?}")) && e.contains("makes no installer"), "{form}: {e}");
    }
}

#[test]
fn the_icon_holds_each_png_of_at_most_256_pixels_byte_for_byte() {
    let dir = root().join(w::ICONS);
    let ico = w::icon(&dir).expect("an icon");
    let mut want: Vec<(u32, Vec<u8>)> = std::fs::read_dir(&dir)
        .expect("icons")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".png"))
        .map(|e| std::fs::read(e.path()).expect("png"))
        .filter_map(|b| w::png_side(&b).map(|(s, _)| (s, b)))
        .filter(|(s, _)| *s <= w::ICON_SIDE_MOST)
        .collect();
    want.sort();
    assert!(want.len() >= 2 && want.iter().any(|(s, _)| *s == 256), "the folder holds small icons and a 256");
    assert_eq!(&ico[0..4], &[0, 0, 1, 0], "an icon container");
    assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, want.len(), "one entry per PNG, the 512 left out");
    for (i, (side, png)) in want.iter().enumerate() {
        let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let edge = if *side == 256 { 0 } else { *side as u8 };
        assert_eq!((e[0], e[1]), (edge, edge), "entry {i}: side {side}");
        assert_eq!(u16::from_le_bytes([e[6], e[7]]), 32);
        let len = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let at = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        assert_eq!(&ico[at..at + len], png.as_slice(), "entry {i}: the PNG as it is, not decoded");
    }
    let odd = scratch("odd");
    std::fs::write(odd.join("a.png"), b"not a png").expect("odd");
    assert!(w::icon(&odd).expect_err("not a PNG").contains("not a PNG"));
    let empty = scratch("empty");
    assert!(w::icon(&empty).expect_err("none").contains("no square PNG"));
    let mut wide = std::fs::read(dir.join("16.png")).expect("16");
    wide[16..20].copy_from_slice(&32u32.to_be_bytes());
    let bent = scratch("wide");
    std::fs::write(bent.join("w.png"), wide).expect("wide");
    assert!(w::icon(&bent).expect_err("not square").contains("not square"));
}

#[test]
fn the_licence_becomes_rtf_with_its_special_and_wide_characters_escaped() {
    let r = w::rtf("MIT {a\\b}\r\nnext\tline\né 中 😀");
    assert!(r.starts_with("{\\rtf1\\ansi") && r.ends_with('}'), "{r}");
    assert!(r.contains("MIT \\{a\\\\b\\}\\par\nnext\\tab line\\par\n"), "{r}");
    assert!(r.contains("\\u233? \\u20013? \\u-10179?\\u-8704?"), "{r}");
    assert_eq!(r.matches('{').count() - r.matches("\\{").count(), r.matches('}').count() - r.matches("\\}").count(), "braces balance");
    let licence = std::fs::read_to_string(root().join("LICENSE")).expect("LICENSE");
    let whole = w::rtf(&licence);
    assert!(whole.is_ascii(), "the converted licence is plain ASCII");
    assert_eq!(whole.matches("\\par\n").count(), licence.replace("\r\n", "\n").matches('\n').count());
}

fn laid(tag: &str) -> PathBuf {
    let d = scratch(tag).join(w::folder_name(&WINDOWS, "0.2.2"));
    std::fs::create_dir_all(&d).expect("laid");
    d
}

#[test]
fn the_installer_build_is_handed_each_of_this_products_values_and_the_one_definition() {
    let at = laid("args");
    let out = at.parent().expect("out").to_path_buf();
    let mut seen: Vec<Vec<String>> = Vec::new();
    let mut pictures: Vec<Vec<u8>> = Vec::new();
    let made = w::finish(&root(), &at, &out, "0.2.2", &WINDOWS, w::TARGET, true, &mut |a| {
        seen.push(a.to_vec());
        for k in ["DialogBmp=", "BannerBmp="] {
            let p = a.iter().find_map(|x| x.strip_prefix(k)).ok_or_else(|| k.to_string())?;
            pictures.push(std::fs::read(p).map_err(|e| e.to_string())?);
        }
        let o = a.iter().position(|x| x == "-o").map(|i| a[i + 1].clone()).expect("-o");
        std::fs::write(&o, b"msi").map_err(|e| e.to_string())
    })
    .expect("made");
    let msi = out.join(w::msi_name(&WINDOWS, "0.2.2"));
    assert_eq!(made, Made::Msi(msi.clone()));
    assert_eq!(seen.len(), 1);
    let a = &seen[0];
    assert_eq!(a[0], "build");
    assert_eq!(Path::new(&a[1]), root().join(w::DEFINITION));
    assert!(root().join(w::DEFINITION).is_file());
    let after = |flag: &str| a.iter().position(|x| x == flag).map(|i| a[i + 1].as_str());
    assert_eq!((after("-arch"), after("-pdbtype"), after("-ext"), after("-o")), (Some("x64"), Some("none"), Some(w::UI_EXTENSION), Some(msi.to_str().expect("utf-8"))));
    assert_eq!((after("-culture"), after("-loc").map(PathBuf::from)), (Some(w::CULTURE), Some(root().join(w::LOCALIZATION))));
    let defined: Vec<(String, String)> = a.windows(2).filter(|p| p[0] == "-d").filter_map(|p| p[1].split_once('=').map(|(k, v)| (k.to_string(), v.to_string()))).collect();
    let value = |k: &str| defined.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str());
    for (k, v) in [
        ("Product", WINDOWS.product),
        ("Publisher", WINDOWS.publisher),
        ("Folder", WINDOWS.folder),
        ("Menu", WINDOWS.menu),
        ("Registry", WINDOWS.registry),
        ("UpgradeCode", WINDOWS.upgrade),
        ("MenuId", WINDOWS.menu_id),
        ("DesktopId", WINDOWS.desktop_id),
        ("MachinePathId", WINDOWS.machine_path_id),
        ("UserPathId", WINDOWS.user_path_id),
        ("Url", WINDOWS.url),
        ("WindowExe", WINDOWS.window_exe),
        ("CliExe", WINDOWS.cli_exe),
        ("LicenceFile", w::LICENCE),
        ("NoticesFile", w::NOTICES),
        ("RecordValue", w::RECORD_VALUE),
        ("PathProperty", w::PATH_PROPERTY),
        ("DesktopProperty", w::DESKTOP_PROPERTY),
        ("PathRecord", w::PATH_RECORD),
        ("DesktopRecord", w::DESKTOP_RECORD),
        ("Version", "0.2.2"),
    ] {
        assert_eq!(value(k), Some(v), "{k}");
    }
    assert_eq!(value("Laid").map(PathBuf::from), Some(at.clone()), "the installer is made of the one laid folder");
    assert!(value("Icon").is_some_and(|p| p.ends_with("icon.ico")) && value("LicenceRtf").is_some_and(|p| p.ends_with("licence.rtf")));
    assert!(!Path::new(value("Icon").unwrap_or("")).exists(), "the icon and the RTF are made for the build and gone after it");
    let (dialog, banner) = zikaron_pack::art::wizard(&root().join(w::ICONS)).expect("pictures");
    assert_eq!(pictures, vec![dialog, banner], "the wizard's two pictures are the ones made from this product's icons");
    assert!(value("DialogBmp").is_some_and(|p| !Path::new(p).exists()) && value("BannerBmp").is_some_and(|p| !Path::new(p).exists()));
    let definition = std::fs::read_to_string(root().join(w::DEFINITION)).expect("definition");
    let mut used: Vec<String> = definition.split("$(var.").skip(1).filter_map(|r| r.split(')').next()).map(str::to_string).collect();
    used.sort();
    used.dedup();
    let mut given: Vec<String> = defined.iter().map(|(k, _)| k.clone()).collect();
    given.sort();
    assert_eq!(used, given, "the definition reads every value handed in and no other");
}

#[test]
fn without_an_installer_wix_is_never_called() {
    let at = laid("none");
    let out = at.parent().expect("out").to_path_buf();
    let mut called = false;
    let made = w::finish(&root(), &at, &out, "0.2.2", &WINDOWS, w::TARGET, false, &mut |_| {
        called = true;
        Ok(())
    });
    assert_eq!(made, Ok(Made::NoMsi));
    assert!(!called);
    let made = w::finish(&root(), &at, &out, "0.2.2-rc.1", &WINDOWS, w::TARGET, true, &mut |_| {
        called = true;
        Ok(())
    });
    assert!(matches!(&made, Ok(Made::Refused(why)) if why.contains("\"0.2.2-rc.1\"")), "{made:?}");
    assert!(!called, "a version the installer cannot take is refused by name before WiX");
    let made = w::finish(&root(), &at, &out, "0.2.2", &WINDOWS, "i686-pc-windows-msvc", true, &mut |_| {
        called = true;
        Ok(())
    });
    assert!(matches!(&made, Ok(Made::Refused(why)) if why.contains("i686-pc-windows-msvc")), "{made:?}");
    assert!(!called, "a target the installer is not for is refused by name before WiX");
    let made = w::finish(&root(), &at, &out, "0.2.2", &WINDOWS, w::TARGET, true, &mut |_| Ok(()));
    assert!(matches!(&made, Err(e) if e.contains("was not made")), "{made:?}");
}

#[test]
fn the_installers_architecture_is_the_targets_and_a_machine_install_goes_to_the_64_bit_programs_folder() {
    assert_eq!(w::wix_arch(w::TARGET), Ok("x64"));
    assert_eq!(w::wix_arch("x86_64-pc-windows-gnu"), Ok("x64"));
    assert_eq!(w::wix_arch("aarch64-pc-windows-msvc"), Ok("arm64"));
    for t in ["i686-pc-windows-msvc", "thumbv7a-pc-windows-msvc", ""] {
        assert!(w::wix_arch(t).is_err(), "{t}");
    }
    let definition = std::fs::read_to_string(root().join(w::DEFINITION)).expect("definition");
    assert!(definition.contains(r#"<StandardDirectory Id="ProgramFiles64Folder">"#));
    let set = definition.lines().find(|l| l.contains(r#"<CustomAction Id="WixSetDefaultPerMachineFolder""#)).expect("the per-machine folder is set by the definition");
    assert!(set.contains(r#"Value="[ProgramFiles64Folder][ApplicationFolderName]""#), "{set}");
    for step in [r#"<Custom Action="WixSetDefaultPerMachineFolder" After="WixSetDefaultPerUserFolder" />"#, r#"<Custom Action="WixSetPerMachineFolder" After="WixSetPerUserFolder""#] {
        assert_eq!(definition.matches(step).count(), 2, "{step} in both sequences");
    }
    assert!(!definition.contains("[ProgramFilesFolder]"));
}

#[test]
fn the_check_builds_one_version_above_and_one_below() {
    assert_eq!(check::around((0, 2, 2)), Ok(((0, 2, 3), (0, 2, 1))));
    assert_eq!(check::around((0, 3, 0)), Ok(((0, 3, 1), (0, 2, 0))));
    assert_eq!(check::around((1, 0, 0)), Ok(((1, 0, 1), (0, 0, 0))));
    assert_eq!(check::around((0, 2, 65535)), Ok(((0, 3, 0), (0, 2, 65534))));
    assert!(check::around((0, 0, 0)).is_err());
    assert!(check::around((255, 255, 65535)).is_err());
}

#[test]
fn the_systems_answers_are_read_as_they_are_written() {
    let said = "\r\nHKEY_LOCAL_MACHINE\\Software\\Kaptonia\\Zikaron\r\n    InstallDir    REG_SZ    C:\\Program Files\\Zikaron\\\r\n    OnPath    REG_DWORD    0x1\r\n\r\n";
    assert_eq!(check::reg_value(said, "InstallDir").as_deref(), Some("C:\\Program Files\\Zikaron\\"));
    assert_eq!(check::reg_value(said, "OnPath").as_deref(), Some("0x1"));
    assert_eq!(check::reg_value(said, "Missing"), None);
    let arp = "HKEY_LOCAL_MACHINE\\X\\Uninstall\\{A}\n    DisplayName    REG_SZ    Zikaron\n    DisplayVersion    REG_SZ    0.2.3\n\nHKEY_LOCAL_MACHINE\\X\\Uninstall\\{B}\n    DisplayName    REG_SZ    Other App\n";
    let rows = check::arp_rows(arp);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].1.as_str(), rows[0].2.as_str()), ("Zikaron", "0.2.3"));
    assert_eq!((rows[1].1.as_str(), rows[1].2.as_str()), ("Other App", ""));
    let var = |k: &str| (k == "SystemRoot").then(|| "C:\\Windows".to_string());
    assert_eq!(check::expand("%SystemRoot%\\system32;%NOPE%;50%", &var), "C:\\Windows\\system32;%NOPE%;50%");
    assert!(check::on_path("C:\\a;C:\\Program Files\\Zikaron\\;", "c:\\program files\\zikaron"));
    assert!(!check::on_path("C:\\a;C:\\Program Files\\Zikaron2", "C:\\Program Files\\Zikaron"));
    assert!(!check::same_dir("", ""), "an empty record names no folder");
    let mut c = check::Cell::new("one");
    c.text("path", "C:\\x \"y\"");
    c.list("files", vec!["a".into()]);
    c.check("holds", false);
    assert_eq!(check::json(&[c]), "{\"cells\":[{\"name\":\"one\",\"ok\":false,\"facts\":{\"path\":\"C:\\\\x \\\"y\\\"\",\"files\":[\"a\"],\"holds\":false}}],\"ok\":false}\n");
}

fn link(ids: Option<&[u8]>, info: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 0x4C];
    b[0..4].copy_from_slice(&0x4Cu32.to_le_bytes());
    b[0x14..0x18].copy_from_slice(&(u32::from(ids.is_some()) | 2).to_le_bytes());
    if let Some(ids) = ids {
        b.extend_from_slice(&u16::try_from(ids.len()).expect("short").to_le_bytes());
        b.extend_from_slice(ids);
    }
    b.extend_from_slice(info);
    b
}

fn info(header: u32, narrow: &str, wide: Option<&str>) -> Vec<u8> {
    let mut tail: Vec<u8> = Vec::new();
    let base = header;
    tail.extend_from_slice(narrow.as_bytes());
    tail.push(0);
    let suffix = header + u32::try_from(tail.len()).expect("short");
    tail.push(0);
    let (mut wide_base, mut wide_suffix) = (0, 0);
    if let Some(w) = wide {
        wide_base = header + u32::try_from(tail.len()).expect("short");
        tail.extend(w.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        wide_suffix = header + u32::try_from(tail.len()).expect("short");
        tail.extend_from_slice(&[0, 0]);
    }
    let mut fields = vec![0, header, 1, 0, base, 0, suffix];
    if header >= 0x24 {
        fields.extend([wide_base, wide_suffix]);
    }
    fields[0] = header + u32::try_from(tail.len()).expect("short");
    let mut b: Vec<u8> = fields.iter().flat_map(|f| f.to_le_bytes()).collect();
    b.extend_from_slice(&tail);
    b
}

#[test]
fn a_shortcut_is_read_to_the_program_it_opens() {
    let wide = "C:\\Users\\李\\AppData\\Local\\Programs\\Zikaron\\zikaron-desk.exe";
    let unicode = link(Some(&[7, 0, 1, 2, 3]), &info(0x24, "C:\\Users\\?\\zikaron-desk.exe", Some(wide)));
    assert_eq!(check::lnk_target(&unicode).as_deref(), Some(wide), "the wide path is read where the link carries one");
    let narrow = "C:\\Program Files\\Zikaron\\zikaron-desk.exe";
    assert_eq!(check::lnk_target(&link(None, &info(0x1C, narrow, None))).as_deref(), Some(narrow));
    let mut no_info = link(None, &info(0x1C, narrow, None));
    no_info[0x14..0x18].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(check::lnk_target(&no_info), None, "a link without its target's path names none");
    for cut in [0, 0x20, 0x4C, unicode.len() - 3] {
        assert_eq!(check::lnk_target(&unicode[..cut]), None, "cut at {cut}");
    }
    let mut other = unicode.clone();
    other[0] = 0x4D;
    assert_eq!(check::lnk_target(&other), None, "not a shortcut");
}

#[test]
fn the_check_installs_nothing_off_windows() {
    if cfg!(windows) {
        return;
    }
    let out = scratch("off");
    let e = check::run(&root(), &out, &out, &WINDOWS).expect_err("not here");
    assert!(e.contains("Windows only"), "{e}");
}

#[test]
fn the_data_folder_kept_through_removal_is_the_one_the_platform_keeps_data_in() {
    let platform = std::fs::read_to_string(root().join("crates/zikaron-os/src/windows.rs")).expect("platform");
    let named = platform.lines().find_map(|l| l.trim().strip_prefix("const APP_FOLDER: &str = \"").and_then(|r| r.strip_suffix("\";"))).expect("the platform's data folder");
    assert_eq!(named, WINDOWS.data);
}

const STOCK_STRINGS: &[&str] = &[
    "AdvancedWelcomeEulaDlgAdvanced",
    "AdvancedWelcomeEulaDlgBannerBitmap",
    "AdvancedWelcomeEulaDlgInstall",
    "AdvancedWelcomeEulaDlgTitle",
    "AdvancedWelcomeEulaDlg_Title",
    "Advanced_Font_Bigger_Size",
    "Advanced_Font_Emphasized_Size",
    "Advanced_Font_FaceName",
    "Advanced_Font_Normal_Size",
    "Advanced_Font_Title_Size",
    "InstallScopeDlgBannerBitmap",
    "InstallScopeDlg_Title",
    "WelcomeEulaDlgLicenseAcceptedCheckBox",
    "WixUIBack",
    "WixUICancel",
    "WixUINext",
    "WixUIPrint",
];

#[test]
fn the_wizard_is_chinese_only_and_every_sentence_of_the_definition_comes_from_the_chinese_strings() {
    use zikaron_pack::installcheck::{localization, CHINESE, OWN_TEXT, DOWNGRADE_TEXT};
    let wxl = std::fs::read_to_string(root().join(w::LOCALIZATION)).expect("localization");
    assert!(wxl.contains(&format!("Culture=\"{}\"", w::CULTURE)) && wxl.contains(&format!("Codepage=\"{CHINESE}\"")));
    let own = localization(&wxl);
    let definition = std::fs::read_to_string(root().join(w::DEFINITION)).expect("definition");
    let mut used: Vec<String> = definition.split("!(loc.").skip(1).filter_map(|r| r.split(')').next()).map(str::to_string).collect();
    used.sort();
    used.dedup();
    for id in &used {
        let ours = own.iter().any(|(k, _)| k == id);
        assert!(ours || STOCK_STRINGS.contains(&id.as_str()), "{id} is neither ours nor the interface's");
    }
    for (_, _, id) in OWN_TEXT.iter() {
        assert!(used.iter().any(|u| u == id), "{id} is shown");
    }
    assert!(used.iter().any(|u| u == DOWNGRADE_TEXT));
    let ids: Vec<&str> = own.iter().map(|(k, _)| k.as_str()).collect();
    for id in &ids {
        assert!(used.iter().any(|u| u == id), "{id} is written and not used");
    }
    for (id, v) in &own {
        assert!(v.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)), "{id} is Chinese: {v}");
    }
    for attr in ["Text=\"", "Title=\"", "Description=\"", "DowngradeErrorMessage=\""] {
        for v in definition.split(attr).skip(1).filter_map(|r| r.split('"').next()) {
            assert!(v.starts_with("!(loc.") || v.starts_with("$(var.") || v.starts_with("[") || v.is_empty(), "{attr}{v} is written in the definition, not taken from the strings");
        }
    }
}
