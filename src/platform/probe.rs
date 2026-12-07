#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessState {
    /// Not running on Windows.
    Unsupported,
    /// The process was not found.
    #[default]
    NotRunning,
    /// The process exists but Windows refused to open it (see `error_code`).
    AccessDenied,
    /// Opened, but the main module's base address could not be read.
    NoModuleBase,
    /// Attached and ready for reads and writes.
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProcessStatus {
    pub state: ProcessState,
    pub pid: u32,
    pub image_base: usize,
    /// `GetLastError()` when access was denied.
    pub error_code: u32,
    /// `version-<hex>` derived from the executable's path (may be empty).
    pub version: String,
}

impl ProcessStatus {
    pub fn with_state(state: ProcessState) -> Self {
        Self { state, ..Self::default() }
    }
}

/// Source of information about the Roblox process. The real implementation uses Windows APIs;
/// tests use a fake that returns a scripted sequence of statuses.
pub trait ProcessProbe {
    /// Re-checks and returns the current status (may attach or detach internally).
    fn refresh(&mut self) -> ProcessStatus;
    fn detach(&mut self);
}
