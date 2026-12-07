/// Outcome of applying one flag. The table shows only three states (pending / applied /
/// failed); the individual failure reasons are kept for reports and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlagStatus {
    /// Not applied yet (never applied, or its value was edited since).
    #[default]
    Pending,
    /// Written AND read back with the expected value.
    Applied,
    /// The write reported success but the read-back differs (stale offset?).
    VerifyFailed,
    /// The offsets table has no entry for this flag.
    MissingOffset,
    /// The value is not a bool / 32-bit integer (for example a string).
    InvalidValue,
    /// The write failed or the target address would overflow.
    WriteFailed,
}

/// True for every status that means "tried to apply and it did not work".
pub fn is_failed(status: FlagStatus) -> bool {
    !matches!(status, FlagStatus::Pending | FlagStatus::Applied)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlagResult {
    pub status: FlagStatus,
    /// Short English explanation, useful for logs, tooltips and tests.
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_failures_count_as_failed() {
        assert!(!is_failed(FlagStatus::Pending));
        assert!(!is_failed(FlagStatus::Applied));
        for status in [
            FlagStatus::VerifyFailed,
            FlagStatus::MissingOffset,
            FlagStatus::InvalidValue,
            FlagStatus::WriteFailed,
        ] {
            assert!(is_failed(status));
        }
    }
}
