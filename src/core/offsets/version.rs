use std::sync::LazyLock;

use regex::Regex;

static DECLARED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"ClientVersion\s*=\s*"(version-[0-9A-Za-z]+)""#).expect("valid regex")
});
static LOOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"version-[0-9A-Fa-f]{8,}").expect("valid regex"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionMatch {
    Match,
    Mismatch,
    /// One of the two versions is not known.
    Unknown,
}

/// The Roblox version an offsets header was generated for: the declared `ClientVersion`, or the
/// first `version-<hex>` in its first 2 KiB. Empty when none is found.
pub fn parse_offsets_version(source: &str) -> String {
    if let Some(captures) = DECLARED.captures(source) {
        return captures[1].to_string();
    }
    let mut end = source.len().min(2048);
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    LOOSE.find(&source[..end]).map(|m| m.as_str().to_string()).unwrap_or_default()
}

/// `...\Versions\version-abc\RobloxPlayerBeta.exe` -> `version-abc` (empty when not found).
pub fn version_from_image_path(image_path: &str) -> String {
    let normalized = image_path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 {
        return String::new();
    }
    let parent = parts[parts.len() - 2];
    if parent.len() >= 8 && parent[..8].eq_ignore_ascii_case("version-") {
        parent.to_string()
    } else {
        String::new()
    }
}

pub fn compare_versions(offsets_version: &str, client_version: &str) -> VersionMatch {
    if offsets_version.is_empty() || client_version.is_empty() {
        VersionMatch::Unknown
    } else if offsets_version.eq_ignore_ascii_case(client_version) {
        VersionMatch::Match
    } else {
        VersionMatch::Mismatch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_version_wins() {
        let source = r#"// version-0123456789abcdef
            constexpr auto ClientVersion = "version-deadbeef1234";"#;
        assert_eq!(parse_offsets_version(source), "version-deadbeef1234");
    }

    #[test]
    fn loose_version_comes_from_the_head_only() {
        assert_eq!(parse_offsets_version("// Roblox version-0123456789abcdef dump"), "version-0123456789abcdef");
        let far = format!("{}version-0123456789abcdef", " ".repeat(3000));
        assert_eq!(parse_offsets_version(&far), "");
        assert_eq!(parse_offsets_version("version-123"), "");
        assert_eq!(parse_offsets_version(""), "");
    }

    #[test]
    fn head_cut_is_safe_with_multibyte_text() {
        let source = format!("{}version-0123456789abcdef", "é".repeat(1500));
        let _ = parse_offsets_version(&source); // must not panic
    }

    #[test]
    fn version_from_paths() {
        assert_eq!(
            version_from_image_path(r"C:\Users\me\AppData\Local\Roblox\Versions\version-abc123\RobloxPlayerBeta.exe"),
            "version-abc123"
        );
        assert_eq!(version_from_image_path("/x/Version-ABC/app.exe"), "Version-ABC");
        assert_eq!(version_from_image_path(r"C:\Program Files\Roblox\RobloxPlayerBeta.exe"), "");
        assert_eq!(version_from_image_path("app.exe"), "");
        assert_eq!(version_from_image_path(""), "");
    }

    #[test]
    fn comparison() {
        assert_eq!(compare_versions("", "version-a"), VersionMatch::Unknown);
        assert_eq!(compare_versions("version-a", ""), VersionMatch::Unknown);
        assert_eq!(compare_versions("version-A", "version-a"), VersionMatch::Match);
        assert_eq!(compare_versions("version-a", "version-b"), VersionMatch::Mismatch);
    }
}
