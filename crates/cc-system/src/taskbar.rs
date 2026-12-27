//! Whether Windows 11 shows an icon of the notification area on the taskbar or behind the arrow (ADR 0001 #51).
//!
//! Windows hides the icons of new programs and has no function to ask for more. It keeps its choice per icon in
//! `HKCU\Control Panel\NotifyIconSettings\<number>`: `ExecutablePath` names the program and `IsPromoted` is what the
//! user wants, 1 on the taskbar and 0 behind the arrow. The value is missing as long as nobody has chosen, and the
//! taskbar follows it at once. Windows 10 does not have the key; nothing happens there.

/// The user's choice for an icon, as Windows keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    key: String,
    exe: String,
    chosen: bool,
}

/// Whether `stored`, as Windows writes it, is the program `exe`. Windows writes the start of many paths as the id of a
/// known folder: `{6D809377-6AF0-444B-8957-A3773F02200E}\CaseControl\casecontrol-desktop.exe`.
fn is_program(stored: &str, exe: &str) -> bool {
    let (stored, exe) = (stored.to_lowercase(), exe.to_lowercase());
    match stored.strip_prefix('{').and_then(|s| s.split_once('}')) {
        Some((_, rest)) => rest.starts_with('\\') && exe.ends_with(rest),
        None => stored == exe,
    }
}

/// The keys of the icons of `exe` nobody has chosen a place for. `None` while Windows does not know the program.
fn undecided<'a>(entries: &'a [Entry], exe: &str) -> Option<Vec<&'a str>> {
    let mut own = entries.iter().filter(|e| is_program(&e.exe, exe)).peekable();
    own.peek()?;
    Some(own.filter(|e| !e.chosen).map(|e| e.key.as_str()).collect())
}

/// Puts the icon of this program on the taskbar unless the user has already chosen where it belongs. Call it after the
/// icon was added, not on the window's thread: Windows writes its entry a moment later. Returns whether it changed
/// something.
#[cfg(windows)]
pub fn show_own_icon() -> Result<bool, crate::Error> {
    use std::time::Duration;

    let exe = std::env::current_exe().map_err(|e| crate::Error::Invalid(format!("no program path: {e}")))?;
    let exe = exe.to_string_lossy();
    for pause in [0, 100, 200, 400, 800, 1600, 3200] {
        std::thread::sleep(Duration::from_millis(pause));
        let Ok(root) = windows_registry::CURRENT_USER.open(ROOT) else {
            return Ok(false);
        };
        let entries = told(read(&root))?;
        let Some(keys) = undecided(&entries, &exe) else {
            continue;
        };
        for key in &keys {
            let path = format!(r"{ROOT}\{key}");
            let key = told(windows_registry::CURRENT_USER.options().read().write().open(path))?;
            told(key.set_u32(CHOICE, 1))?;
        }
        return Ok(!keys.is_empty());
    }
    Ok(false)
}

/// Other systems have no such entry.
#[cfg(not(windows))]
pub fn show_own_icon() -> Result<bool, crate::Error> {
    Err(crate::Error::Unsupported)
}

#[cfg(windows)]
const ROOT: &str = r"Control Panel\NotifyIconSettings";
#[cfg(windows)]
const CHOICE: &str = "IsPromoted";

#[cfg(windows)]
fn read(root: &windows_registry::Key) -> windows_registry::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for key in root.keys()? {
        // An entry can go away meanwhile, and one without a program is nobody's.
        let Ok(entry) = root.open(&key) else { continue };
        let Ok(exe) = entry.get_string("ExecutablePath") else {
            continue;
        };
        let chosen = entry.get_type(CHOICE).is_ok();
        entries.push(Entry { key, exe, chosen });
    }
    Ok(entries)
}

#[cfg(windows)]
fn told<T>(result: windows_registry::Result<T>) -> Result<T, crate::Error> {
    result.map_err(|err| crate::Error::Win32 {
        call: "NotifyIconSettings",
        code: err.code().0 as u32,
        message: err.message(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\me\AppData\Local\CaseControl\casecontrol-desktop.exe";

    fn entry(key: &str, exe: &str, chosen: bool) -> Entry {
        Entry {
            key: key.into(),
            exe: exe.into(),
            chosen,
        }
    }

    #[test]
    fn only_own_icons_without_a_choice_are_shown() {
        let other = entry("1", r"C:\other\casecontrol-desktop.exe", false);
        let new = entry("2", &EXE.to_uppercase(), false);
        let chosen = entry("3", EXE, true);
        assert_eq!(undecided(&[], EXE), None, "Windows has no entry yet");
        assert_eq!(undecided(std::slice::from_ref(&other), EXE), None);
        assert_eq!(undecided(&[other.clone(), new.clone()], EXE), Some(vec!["2"]));
        assert_eq!(undecided(&[other, chosen.clone()], EXE), Some(vec![]));
        assert_eq!(undecided(&[chosen, new], EXE), Some(vec!["2"]));
    }

    #[test]
    fn paths_that_start_with_a_known_folder_are_recognised() {
        let exe = r"C:\Program Files\CaseControl\casecontrol-desktop.exe";
        let id = "{6D809377-6AF0-444B-8957-A3773F02200E}";
        assert!(is_program(
            &format!(r"{id}\CaseControl\casecontrol-desktop.exe"),
            exe
        ));
        assert!(!is_program(&format!(r"{id}\Case\casecontrol-desktop.exe"), exe));
        assert!(!is_program(id, exe));
        assert!(!is_program("", exe));
    }
}
