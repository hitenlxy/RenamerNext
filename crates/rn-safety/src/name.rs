use crate::Issue;

const MAX_NAME_UNITS: usize = 255;

/// Device names that Windows reserves, with or without an extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let Some(digit) = upper
        .strip_prefix("COM")
        .or_else(|| upper.strip_prefix("LPT"))
    else {
        return false;
    };
    let mut chars = digit.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('0'..='9' | '¹' | '²' | '³'), None)
    )
}

/// Problems that make `name` unusable as a Windows file or folder name.
pub fn validate_name(name: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    if name.is_empty() || name == "." || name == ".." {
        issues.push(Issue::EmptyName);
        return issues;
    }
    if let Some(bad) = name
        .chars()
        .find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || *c < ' ')
    {
        issues.push(Issue::IllegalCharacter(bad));
    }
    if name.ends_with(['.', ' ']) {
        issues.push(Issue::TrailingDotOrSpace);
    }
    if is_reserved(name) {
        issues.push(Issue::ReservedName);
    }
    if name.encode_utf16().count() > MAX_NAME_UNITS {
        issues.push(Issue::NameTooLong);
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn illegal_names() {
        for name in ["", ".", ".."] {
            assert_eq!(validate_name(name), [Issue::EmptyName], "{name:?}");
        }
        for name in [
            "a<b", "a>b", "a:b", "a\"b", "a/b", "a\\b", "a|b", "a?b", "a*b", "a\tb",
        ] {
            assert!(
                matches!(validate_name(name)[..], [Issue::IllegalCharacter(_)]),
                "{name:?}"
            );
        }
        assert_eq!(validate_name("a."), [Issue::TrailingDotOrSpace]);
        assert_eq!(validate_name("a "), [Issue::TrailingDotOrSpace]);
    }

    #[test]
    fn reserved_names() {
        for name in [
            "CON",
            "con.txt",
            "Aux .log",
            "nul.tar.gz",
            "COM1",
            "lpt9.x",
            "COM¹",
            "conin$",
        ] {
            assert_eq!(validate_name(name), [Issue::ReservedName], "{name:?}");
        }
        for name in ["CONSOLE", "COM10", "xCON", "a.CON", "LPT"] {
            assert!(validate_name(name).is_empty(), "{name:?}");
        }
    }

    #[test]
    fn length_is_counted_in_utf16_units() {
        assert!(validate_name(&"中".repeat(255)).is_empty());
        assert_eq!(validate_name(&"😀".repeat(128)), [Issue::NameTooLong]);
    }
}
