//! Path handling that must not let Win32 silently rewrite a name.

use std::cmp::Ordering;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Key for case-insensitive comparison, approximating the NTFS upcase table
/// (one character maps to one character). This only drives the preview; the
/// operating system remains the final judge when a rename is executed.
pub fn fold_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii() {
                return c.to_ascii_uppercase();
            }
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => single,
                _ => c,
            }
        })
        .collect()
}

pub fn fold_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.trim_end_matches(['\\', '/']);
    fold_name(&text.replace('/', "\\"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

const BACKSLASH: u16 = b'\\' as u16;

/// Converts an absolute path to its `\\?\` form. Unlike `std::path::absolute`
/// this never strips trailing dots or spaces, which would address another file.
fn verbatim_units(path: &Path) -> io::Result<Vec<u16>> {
    let units: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|u| if u == b'/' as u16 { BACKSLASH } else { u })
        .collect();
    if units.contains(&0) {
        return Err(invalid("path contains NUL"));
    }
    let prefix = |text: &str| -> Vec<u16> { text.encode_utf16().collect() };
    let verbatim = prefix(r"\\?\");
    if units.starts_with(&verbatim) {
        return Ok(units);
    }
    if units.starts_with(&prefix(r"\\.\")) {
        return Err(invalid("device paths are not supported"));
    }
    let has_dot_component = units.split(|u| *u == BACKSLASH).any(|part| {
        matches!(part, [dot] if *dot == b'.' as u16)
            || matches!(part, [a, b] if *a == b'.' as u16 && *b == b'.' as u16)
    });
    if has_dot_component {
        return Err(invalid("path must not contain . or .."));
    }
    if units.starts_with(&[BACKSLASH, BACKSLASH]) {
        let mut out = prefix(r"\\?\UNC\");
        out.extend_from_slice(&units[2..]);
        return Ok(out);
    }
    if units.len() >= 3 && units[1] == b':' as u16 && units[2] == BACKSLASH {
        let mut out = verbatim;
        out.extend(units);
        return Ok(out);
    }
    Err(invalid("path must be absolute"))
}

pub(crate) fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut units = verbatim_units(path)?;
    units.push(0);
    Ok(units)
}

/// `\\?\` form of an absolute path, for use with `std::fs`.
pub fn verbatim_path(path: &Path) -> io::Result<PathBuf> {
    Ok(PathBuf::from(OsString::from_wide(&verbatim_units(path)?)))
}

/// Normalises a path typed or dropped by the user. Verbatim paths are kept.
pub fn absolute(path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().to_string_lossy().starts_with(r"\\?\") {
        Ok(path.to_path_buf())
    } else {
        std::path::absolute(path)
    }
}

/// The order Explorer uses: `file2` sorts before `file10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let (a_wide, b_wide) = (to_wide(a), to_wide(b));
    // SAFETY: both pointers are to NUL-terminated buffers that outlive the call.
    let result =
        unsafe { windows_sys::Win32::UI::Shell::StrCmpLogicalW(a_wide.as_ptr(), b_wide.as_ptr()) };
    result.cmp(&0).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verbatim(text: &str) -> Option<String> {
        verbatim_path(Path::new(text))
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
    }

    #[test]
    fn verbatim_forms() {
        assert_eq!(verbatim(r"C:\a\b. ").as_deref(), Some(r"\\?\C:\a\b. "));
        assert_eq!(verbatim("C:/a/b").as_deref(), Some(r"\\?\C:\a\b"));
        assert_eq!(
            verbatim(r"\\server\share\x").as_deref(),
            Some(r"\\?\UNC\server\share\x")
        );
        assert_eq!(verbatim(r"\\?\C:\x").as_deref(), Some(r"\\?\C:\x"));
        assert_eq!(verbatim(r"relative\x"), None);
        assert_eq!(verbatim(r"C:\a\..\b"), None);
        assert_eq!(verbatim(r"\\.\PhysicalDrive0"), None);
    }

    #[test]
    fn folding_and_ordering() {
        assert_eq!(fold_name("straße Ａbc"), fold_name("STRAßE ａBC"));
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
    }
}
