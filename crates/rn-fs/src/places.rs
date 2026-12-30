//! Where the user's own folders are. Windows may have moved them, for example
//! into OneDrive, so they cannot be assumed to sit under the profile folder.

use std::path::PathBuf;

use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
}

impl KnownFolder {
    pub const ALL: [KnownFolder; 6] = [
        KnownFolder::Desktop,
        KnownFolder::Downloads,
        KnownFolder::Documents,
        KnownFolder::Pictures,
        KnownFolder::Music,
        KnownFolder::Videos,
    ];

    /// The registry value that records the location, and the usual folder name.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            KnownFolder::Desktop => ("Desktop", "Desktop"),
            KnownFolder::Downloads => ("{374DE290-123F-4565-9164-39C4925E467B}", "Downloads"),
            KnownFolder::Documents => ("Personal", "Documents"),
            KnownFolder::Pictures => ("My Pictures", "Pictures"),
            KnownFolder::Music => ("My Music", "Music"),
            KnownFolder::Videos => ("My Video", "Videos"),
        }
    }
}

const SHELL_FOLDERS: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

pub fn profile_folder() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The recorded location, else the usual place under the profile. The folder
/// may not exist.
pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    let (value, name) = folder.names();
    read_value(value)
        .map(|stored| expand(&stored, |variable| std::env::var(variable).ok()))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| profile_folder().map(|profile| profile.join(name)))
}

fn read_value(value: &str) -> Option<String> {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (key, value) = (wide(SHELL_FOLDERS), wide(value));
    let mut buffer = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: the strings are NUL-terminated and `bytes` gives the size of the
    // buffer. RRF_NOEXPAND leaves %VARIABLES% for `expand`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let units = &buffer[..(bytes as usize / 2).min(buffer.len())];
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    String::from_utf16(&units[..end])
        .ok()
        .filter(|t| !t.is_empty())
}

/// Replaces `%NAME%` as Windows does; unknown names are left as they are.
pub fn expand(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match variable(&after[..end]) {
                Some(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_replaced() {
        let lookup = |name: &str| (name == "USERPROFILE").then(|| r"C:\Users\me".to_string());
        assert_eq!(
            expand(r"%USERPROFILE%\Desktop", lookup),
            r"C:\Users\me\Desktop"
        );
        assert_eq!(expand("50%", lookup), "50%");
        assert_eq!(expand("100%% sure", lookup), "100%% sure");
        assert_eq!(
            expand(r"%NOPE%\x %USERPROFILE%", lookup),
            r"%NOPE%\x C:\Users\me"
        );
    }

    #[test]
    fn every_known_folder_has_a_location() {
        for folder in KnownFolder::ALL {
            assert!(
                known_folder(folder).is_some_and(|p| p.is_absolute()),
                "{folder:?}"
            );
        }
    }
}
