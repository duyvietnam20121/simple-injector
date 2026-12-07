//! Writes flags into a process: name -> offset -> address = imageBase + offset -> write an
//! int32, then read it back to confirm. A read-back mismatch usually means the offset is
//! stale, or the game overwrote the value right after the write.

use std::collections::{BTreeMap, HashMap};

use super::memory::ProcessMemory;
use super::status::{FlagResult, FlagStatus};
use crate::core::flags::{clean_prefix, parse_int32_value};
use crate::core::offsets::{OffsetMap, lookup_offset};

/// Result of one Apply run: a per-flag outcome plus convenience counters.
#[derive(Debug, Default)]
pub struct ApplyReport {
    /// Per-flag results, keyed by the flag name exactly as it is in the store.
    pub results: HashMap<String, FlagResult>,
}

impl ApplyReport {
    pub fn count(&self, status: FlagStatus) -> usize {
        self.results.values().filter(|result| result.status == status).count()
    }

    pub fn total(&self) -> usize {
        self.results.len()
    }

    pub fn applied(&self) -> usize {
        self.count(FlagStatus::Applied)
    }

    pub fn failed(&self) -> usize {
        self.total() - self.applied()
    }

    /// One-line summary, e.g. "Applied 2/4 flags · 2 failed".
    pub fn summary(&self) -> String {
        if self.failed() == 0 {
            format!("Applied {0}/{0} flags", self.applied())
        } else {
            format!("Applied {}/{} flags · {} failed", self.applied(), self.total(), self.failed())
        }
    }
}

fn hex(value: usize) -> String {
    format!("0x{value:X}")
}

fn failure(status: FlagStatus, detail: String) -> FlagResult {
    FlagResult { status, detail }
}

fn missing_offset_result(name: &str, offsets: &OffsetMap) -> FlagResult {
    if offsets.is_empty() {
        return failure(FlagStatus::MissingOffset, "The offsets table is empty.".to_string());
    }
    let trimmed = name.trim();
    let cleaned = clean_prefix(trimmed);
    let tried = if cleaned == trimmed {
        format!("\"{trimmed}\"")
    } else {
        format!("\"{trimmed}\" or \"{cleaned}\"")
    };
    failure(
        FlagStatus::MissingOffset,
        format!(
            "The offsets table has no entry for {tried} (renamed, removed, or a different Roblox version)."
        ),
    )
}

fn apply_one(
    name: &str,
    value_text: &str,
    offsets: &OffsetMap,
    image_base: usize,
    memory: &mut dyn ProcessMemory,
) -> FlagResult {
    let Some(offset) = lookup_offset(offsets, name) else {
        return missing_offset_result(name, offsets);
    };

    let Some(expected) = parse_int32_value(value_text) else {
        return failure(
            FlagStatus::InvalidValue,
            format!(
                "The value \"{value_text}\" is not true/false or a 32-bit integer, so it cannot be applied."
            ),
        );
    };

    let Some(address) = image_base.checked_add(offset) else {
        return failure(
            FlagStatus::WriteFailed,
            format!("imageBase + {} overflows; the offset is not valid.", hex(offset)),
        );
    };

    if !memory.write_int32(address, expected) {
        return failure(
            FlagStatus::WriteFailed,
            format!("Writing to {} failed (the memory is not writable or Roblox has exited).", hex(address)),
        );
    }

    match memory.read_int32(address) {
        None => failure(
            FlagStatus::VerifyFailed,
            format!("Wrote {} but could not read it back to confirm.", hex(address)),
        ),
        Some(read_back) if read_back != expected => failure(
            FlagStatus::VerifyFailed,
            format!(
                "Wrote {expected} to {} but read back {read_back}: the offset may be stale or the game overwrote the value.",
                hex(address)
            ),
        ),
        Some(_) => FlagResult {
            status: FlagStatus::Applied,
            detail: format!("Wrote {expected} at {} and read it back correctly.", hex(address)),
        },
    }
}

pub fn apply_flags(
    flags: &BTreeMap<String, String>,
    offsets: &OffsetMap,
    image_base: usize,
    memory: &mut dyn ProcessMemory,
) -> ApplyReport {
    let results = flags
        .iter()
        .map(|(name, value)| (name.clone(), apply_one(name, value, offsets, image_base, memory)))
        .collect();
    ApplyReport { results }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeMemory {
        cells: HashMap<usize, i32>,
        fail_writes: bool,
        fail_reads: bool,
        /// The game "overwrites" every written value with this one.
        overwrite_with: Option<i32>,
        writes: Vec<(usize, i32)>,
    }

    impl ProcessMemory for FakeMemory {
        fn read_int32(&mut self, address: usize) -> Option<i32> {
            if self.fail_reads { None } else { self.cells.get(&address).copied() }
        }

        fn write_int32(&mut self, address: usize, value: i32) -> bool {
            if self.fail_writes {
                return false;
            }
            self.writes.push((address, value));
            self.cells.insert(address, self.overwrite_with.unwrap_or(value));
            true
        }
    }

    fn flags(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn offsets(pairs: &[(&str, usize)]) -> OffsetMap {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn applies_and_verifies() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(
            &flags(&[("A", "true"), ("B", "120"), ("C", "0x10")]),
            &offsets(&[("A", 0x10), ("B", 0x20), ("C", 0x30)]),
            0x1000,
            &mut memory,
        );
        assert_eq!(report.applied(), 3);
        assert_eq!(report.failed(), 0);
        assert_eq!(report.summary(), "Applied 3/3 flags");
        assert_eq!(memory.cells[&0x1010], 1);
        assert_eq!(memory.cells[&0x1020], 120);
        assert_eq!(memory.cells[&0x1030], 16);
    }

    #[test]
    fn matches_offsets_with_or_without_prefix() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(
            &flags(&[("FFlagA", "1")]),
            &offsets(&[("A", 4)]),
            0x100,
            &mut memory,
        );
        assert_eq!(report.applied(), 1);
        assert_eq!(memory.writes, [(0x104, 1)]);
    }

    #[test]
    fn missing_offset_is_reported_with_the_names_tried() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(
            &flags(&[("FFlagMissing", "1")]),
            &offsets(&[("Other", 4)]),
            0x100,
            &mut memory,
        );
        let result = &report.results["FFlagMissing"];
        assert_eq!(result.status, FlagStatus::MissingOffset);
        assert!(result.detail.contains("\"FFlagMissing\" or \"Missing\""), "{}", result.detail);
        assert!(memory.writes.is_empty());
    }

    #[test]
    fn empty_offsets_table_is_reported() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(&flags(&[("A", "1")]), &OffsetMap::new(), 0x100, &mut memory);
        assert_eq!(report.results["A"].detail, "The offsets table is empty.");
    }

    #[test]
    fn invalid_values_are_not_written() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(
            &flags(&[("A", "hello"), ("B", "99999999999")]),
            &offsets(&[("A", 1), ("B", 2)]),
            0x100,
            &mut memory,
        );
        assert_eq!(report.count(FlagStatus::InvalidValue), 2);
        assert!(memory.writes.is_empty());
        assert_eq!(report.summary(), "Applied 0/2 flags · 2 failed");
    }

    #[test]
    fn write_failure_and_address_overflow() {
        let mut memory = FakeMemory { fail_writes: true, ..Default::default() };
        let report = apply_flags(&flags(&[("A", "1")]), &offsets(&[("A", 1)]), 0x100, &mut memory);
        assert_eq!(report.results["A"].status, FlagStatus::WriteFailed);

        let mut memory = FakeMemory::default();
        let report = apply_flags(&flags(&[("A", "1")]), &offsets(&[("A", 2)]), usize::MAX, &mut memory);
        assert_eq!(report.results["A"].status, FlagStatus::WriteFailed);
        assert!(report.results["A"].detail.contains("overflows"));
        assert!(memory.writes.is_empty());
    }

    #[test]
    fn read_back_problems_are_verify_failures() {
        let mut memory = FakeMemory { fail_reads: true, ..Default::default() };
        let report = apply_flags(&flags(&[("A", "1")]), &offsets(&[("A", 1)]), 0x100, &mut memory);
        assert_eq!(report.results["A"].status, FlagStatus::VerifyFailed);

        let mut memory = FakeMemory { overwrite_with: Some(7), ..Default::default() };
        let report = apply_flags(&flags(&[("A", "1")]), &offsets(&[("A", 1)]), 0x100, &mut memory);
        assert_eq!(report.results["A"].status, FlagStatus::VerifyFailed);
        assert!(report.results["A"].detail.contains("read back 7"));
    }

    #[test]
    fn mixed_run_summary() {
        let mut memory = FakeMemory::default();
        let report = apply_flags(
            &flags(&[("A", "1"), ("B", "1"), ("C", "x"), ("D", "1")]),
            &offsets(&[("A", 1), ("C", 2), ("D", 3)]),
            0x100,
            &mut memory,
        );
        assert_eq!(report.summary(), "Applied 2/4 flags · 2 failed");
    }
}
