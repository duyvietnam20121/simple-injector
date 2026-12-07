use super::OffsetMap;
use crate::core::flags::clean_prefix;

/// Finds the offset of a flag: the exact name first, then the name without its type prefix.
pub fn lookup_offset(offsets: &OffsetMap, flag_name: &str) -> Option<usize> {
    let trimmed = flag_name.trim();
    if let Some(&offset) = offsets.get(trimmed) {
        return Some(offset);
    }
    let cleaned = clean_prefix(trimmed);
    if cleaned != trimmed {
        return offsets.get(&cleaned).copied();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_then_prefix_less() {
        let offsets: OffsetMap = [("FFlagA".to_string(), 1), ("B".to_string(), 2)].into();
        assert_eq!(lookup_offset(&offsets, " FFlagA "), Some(1));
        assert_eq!(lookup_offset(&offsets, "DFIntB"), Some(2));
        assert_eq!(lookup_offset(&offsets, "B"), Some(2));
        assert_eq!(lookup_offset(&offsets, "Nope"), None);
        assert_eq!(lookup_offset(&OffsetMap::new(), "B"), None);
    }
}
