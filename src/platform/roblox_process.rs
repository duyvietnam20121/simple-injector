//! The real Roblox process (Windows APIs). On other systems every call reports `Unsupported`.

use super::probe::{ProcessProbe, ProcessStatus};
use crate::core::apply::ProcessMemory;

#[cfg(windows)]
pub use windows_impl::RobloxProcess;

#[cfg(not(windows))]
pub use fallback::RobloxProcess;

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
        Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
        PROCESS_VM_WRITE, QueryFullProcessImageNameW, WaitForSingleObject,
    };

    use super::{ProcessMemory, ProcessProbe, ProcessStatus};
    use crate::core::offsets::version_from_image_path;
    use crate::platform::probe::ProcessState;

    const PROCESS_NAME: &str = "RobloxPlayerBeta.exe";

    fn wide_to_string(buffer: &[u16]) -> String {
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    }

    /// Closes the wrapped handle when dropped (snapshots and the process handle).
    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle was returned by a successful Win32 call and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn find_process_id() -> Option<u32> {
        // SAFETY: plain Win32 calls; `entry` is a properly sized, initialised PROCESSENTRY32W.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return None;
            }
            let snapshot = Handle(snapshot);

            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot.0, &mut entry) == 0 {
                return None;
            }
            loop {
                if wide_to_string(&entry.szExeFile).eq_ignore_ascii_case(PROCESS_NAME) {
                    return Some(entry.th32ProcessID);
                }
                if Process32NextW(snapshot.0, &mut entry) == 0 {
                    return None;
                }
            }
        }
    }

    fn find_main_module_base(pid: u32) -> usize {
        // SAFETY: plain Win32 calls; `module` is a properly sized, initialised MODULEENTRY32W.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snapshot == INVALID_HANDLE_VALUE {
                return 0;
            }
            let snapshot = Handle(snapshot);

            let mut module: MODULEENTRY32W = std::mem::zeroed();
            module.dwSize = size_of::<MODULEENTRY32W>() as u32;
            if Module32FirstW(snapshot.0, &mut module) == 0 {
                return 0;
            }
            loop {
                if wide_to_string(&module.szModule).eq_ignore_ascii_case(PROCESS_NAME) {
                    return module.modBaseAddr as usize;
                }
                if Module32NextW(snapshot.0, &mut module) == 0 {
                    return 0;
                }
            }
        }
    }

    fn image_path_of(process: HANDLE) -> String {
        let mut buffer = [0u16; 260 * 4];
        let mut size = buffer.len() as u32;
        // SAFETY: `buffer` is valid for `size` u16s; `size` is updated with the length written.
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..size as usize])
    }

    /// Attached Roblox client. Dropping it closes the process handle.
    #[derive(Default)]
    pub struct RobloxProcess {
        handle: Option<Handle>,
        pid: u32,
        image_base: usize,
        version: String,
    }

    impl RobloxProcess {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn image_base(&self) -> usize {
            self.image_base
        }

        fn connected_status(&self) -> ProcessStatus {
            ProcessStatus {
                state: ProcessState::Connected,
                pid: self.pid,
                image_base: self.image_base,
                error_code: 0,
                version: self.version.clone(),
            }
        }

        fn detach_inner(&mut self) {
            self.handle = None; // closes the handle
            self.pid = 0;
            self.image_base = 0;
            self.version.clear();
        }
    }

    impl ProcessProbe for RobloxProcess {
        fn refresh(&mut self) -> ProcessStatus {
            // While attached, a non-signaled process handle means the process is still alive, so
            // there is no need to walk the whole process list on every check.
            if let Some(handle) = &self.handle {
                // SAFETY: the handle is a valid process handle owned by `self`.
                if unsafe { WaitForSingleObject(handle.0, 0) } == WAIT_TIMEOUT {
                    return self.connected_status();
                }
                self.detach_inner();
            }

            let Some(pid) = find_process_id() else {
                return ProcessStatus::with_state(ProcessState::NotRunning);
            };

            // SAFETY: plain Win32 call.
            let raw = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION
                        | PROCESS_VM_READ
                        | PROCESS_VM_WRITE
                        | PROCESS_VM_OPERATION
                        | SYNCHRONIZE,
                    0,
                    pid,
                )
            };
            if raw.is_null() {
                // SAFETY: plain Win32 call.
                let error_code = unsafe { GetLastError() };
                return ProcessStatus { state: ProcessState::AccessDenied, pid, error_code, ..Default::default() };
            }
            let handle = Handle(raw);

            let base = find_main_module_base(pid);
            if base == 0 {
                return ProcessStatus { state: ProcessState::NoModuleBase, pid, ..Default::default() };
            }

            self.version = version_from_image_path(&image_path_of(handle.0));
            self.handle = Some(handle);
            self.pid = pid;
            self.image_base = base;
            self.connected_status()
        }

        fn detach(&mut self) {
            self.detach_inner();
        }
    }

    impl ProcessMemory for RobloxProcess {
        fn read_int32(&mut self, address: usize) -> Option<i32> {
            let handle = self.handle.as_ref()?;
            let mut value = 0i32;
            let mut bytes_read = 0usize;
            // SAFETY: `value` is valid for 4 bytes; the target address is only read by the OS.
            let ok = unsafe {
                ReadProcessMemory(
                    handle.0,
                    address as *const c_void,
                    (&mut value as *mut i32).cast::<c_void>(),
                    size_of::<i32>(),
                    &mut bytes_read,
                )
            };
            (ok != 0 && bytes_read == size_of::<i32>()).then_some(value)
        }

        fn write_int32(&mut self, address: usize, value: i32) -> bool {
            let Some(handle) = self.handle.as_ref() else { return false };
            let mut bytes_written = 0usize;
            // SAFETY: `value` is valid for 4 bytes; the target address is only written by the OS.
            let ok = unsafe {
                WriteProcessMemory(
                    handle.0,
                    address as *const c_void,
                    (&value as *const i32).cast::<c_void>(),
                    size_of::<i32>(),
                    &mut bytes_written,
                )
            };
            ok != 0 && bytes_written == size_of::<i32>()
        }
    }
}

#[cfg(not(windows))]
mod fallback {
    use super::{ProcessMemory, ProcessProbe, ProcessStatus};
    use crate::platform::probe::ProcessState;

    /// Writing process memory is supported on Windows only.
    #[derive(Default)]
    pub struct RobloxProcess;

    impl RobloxProcess {
        pub fn new() -> Self {
            Self
        }

        pub fn image_base(&self) -> usize {
            0
        }
    }

    impl ProcessProbe for RobloxProcess {
        fn refresh(&mut self) -> ProcessStatus {
            ProcessStatus::with_state(ProcessState::Unsupported)
        }

        fn detach(&mut self) {}
    }

    impl ProcessMemory for RobloxProcess {
        fn read_int32(&mut self, _address: usize) -> Option<i32> {
            None
        }

        fn write_int32(&mut self, _address: usize, _value: i32) -> bool {
            false
        }
    }
}
