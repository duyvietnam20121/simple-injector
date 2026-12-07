use std::sync::LazyLock;

use regex::Regex;

use super::OffsetMap;
use crate::core::flags::clean_prefix;

static ENTRY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\w+)\s*=\s*(0x[0-9A-Fa-f]+)").expect("valid regex"));

/// Parses `Name = 0x123` entries out of the offsets header (`FFlags.hpp`). Every name is also
/// registered without its type prefix, unless a verbatim name already uses that spelling.
pub fn parse_offsets_header(source: &str) -> OffsetMap {
    let mut parsed = OffsetMap::new();
    let mut in_order: Vec<(String, usize)> = Vec::new();

    for captures in ENTRY.captures_iter(source) {
        let digits = &captures[2][2..];
        let Ok(value) = usize::from_str_radix(digits, 16) else { continue };
        if value == 0 {
            continue;
        }
        let name = captures[1].to_string();
        parsed.insert(name.clone(), value); // verbatim names always win
        in_order.push((name, value));
    }

    for (name, value) in in_order {
        let cleaned = clean_prefix(&name);
        if !cleaned.is_empty() && cleaned != name && !parsed.contains_key(&cleaned) {
            parsed.insert(cleaned, value);
        }
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_and_prefix_less_variants() {
        let source = r#"
            namespace FFlags {
                uintptr_t FFlagFoo = 0x1A2B;
                uintptr_t DFIntBar=0x10;
                uintptr_t Plain = 0xFF;
            }
        "#;
        let offsets = parse_offsets_header(source);
        assert_eq!(offsets["FFlagFoo"], 0x1A2B);
        assert_eq!(offsets["Foo"], 0x1A2B);
        assert_eq!(offsets["DFIntBar"], 0x10);
        assert_eq!(offsets["Bar"], 0x10);
        assert_eq!(offsets["Plain"], 0xFF);
        assert_eq!(offsets.len(), 5);
    }

    #[test]
    fn verbatim_names_win_over_cleaned_variants() {
        let offsets = parse_offsets_header("FFlagX = 0x1; X = 0x2;");
        assert_eq!(offsets["X"], 2);
        let offsets = parse_offsets_header("X = 0x2; FFlagX = 0x1;");
        assert_eq!(offsets["X"], 2);
    }

    #[test]
    fn zero_and_garbage_are_ignored() {
        let offsets = parse_offsets_header("Zero = 0x0; Bad = 0xZZ; Huge = 0xFFFFFFFFFFFFFFFFFFFF; Ok = 0x5;");
        assert_eq!(offsets.len(), 1);
        assert_eq!(offsets["Ok"], 5);
        assert!(parse_offsets_header("nothing here").is_empty());
    }
}
