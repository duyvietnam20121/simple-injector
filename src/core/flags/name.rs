//! Flag-name normalisation.

/// A longer prefix must come before any prefix it contains
/// (DFString before FString, DFFlag before FFlag, ...).
const PREFIXES: [&str; 9] = [
    "DFString", "FString", "DFInt", "FInt", "DFFlag", "SFFlag", "FFlag", "DFLog", "FLog",
];

/// Removes the type prefix of a FastFlag name (`FFlagFoo` -> `Foo`) and trims whitespace.
pub fn clean_prefix(name: &str) -> String {
    let name = name.trim();
    for prefix in PREFIXES {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_each_known_prefix() {
        for (input, expected) in [
            ("DFStringFoo", "Foo"),
            ("FStringFoo", "Foo"),
            ("DFIntFoo", "Foo"),
            ("FIntFoo", "Foo"),
            ("DFFlagFoo", "Foo"),
            ("SFFlagFoo", "Foo"),
            ("FFlagFoo", "Foo"),
            ("DFLogFoo", "Foo"),
            ("FLogFoo", "Foo"),
        ] {
            assert_eq!(clean_prefix(input), expected, "{input}");
        }
    }

    #[test]
    fn leaves_other_names_alone_and_trims() {
        assert_eq!(clean_prefix("  Plain  "), "Plain");
        assert_eq!(clean_prefix("fflagLower"), "fflagLower");
        assert_eq!(clean_prefix(""), "");
        assert_eq!(clean_prefix("FFlag"), "");
    }

    #[test]
    fn strips_only_one_prefix() {
        assert_eq!(clean_prefix("FFlagFIntX"), "FIntX");
    }
}
