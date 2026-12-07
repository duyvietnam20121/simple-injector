use super::probe::{ProcessProbe, ProcessState, ProcessStatus};

/// What one check of the process found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MonitorEvents {
    /// The status differs from the previous check (always true on the first check).
    pub status_changed: bool,
    /// A (new) process was just attached.
    pub attached: bool,
}

/// Polls a probe and reports changes. The owner decides when to call `check_now` (the UI does
/// it on a timer), so the monitor itself has no threads or timers and is trivial to test.
pub struct ProcessMonitor<P: ProcessProbe> {
    probe: P,
    status: ProcessStatus,
    first_check: bool,
}

impl<P: ProcessProbe> ProcessMonitor<P> {
    pub fn new(probe: P) -> Self {
        Self { probe, status: ProcessStatus::default(), first_check: true }
    }

    pub fn status(&self) -> &ProcessStatus {
        &self.status
    }

    pub fn is_connected(&self) -> bool {
        self.status.state == ProcessState::Connected
    }

    /// The probe itself (the real one is also the memory writer).
    pub fn probe_mut(&mut self) -> &mut P {
        &mut self.probe
    }

    pub fn check_now(&mut self) -> MonitorEvents {
        let next = self.probe.refresh();
        if !self.first_check && next == self.status {
            return MonitorEvents::default();
        }

        let was_connected = !self.first_check && self.is_connected();
        let same_pid = was_connected && self.status.pid == next.pid;
        self.first_check = false;
        self.status = next;

        MonitorEvents { status_changed: true, attached: self.is_connected() && !same_pid }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct FakeProbe {
        script: VecDeque<ProcessStatus>,
        last: ProcessStatus,
        detached: bool,
    }

    impl FakeProbe {
        fn new(script: Vec<ProcessStatus>) -> Self {
            Self { script: script.into(), last: ProcessStatus::default(), detached: false }
        }
    }

    impl ProcessProbe for FakeProbe {
        fn refresh(&mut self) -> ProcessStatus {
            if let Some(next) = self.script.pop_front() {
                self.last = next;
            }
            self.last.clone()
        }

        fn detach(&mut self) {
            self.detached = true;
        }
    }

    fn connected(pid: u32) -> ProcessStatus {
        ProcessStatus { state: ProcessState::Connected, pid, image_base: 0x1000, ..Default::default() }
    }

    #[test]
    fn first_check_always_reports() {
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![ProcessStatus::with_state(ProcessState::NotRunning)]));
        let events = monitor.check_now();
        assert!(events.status_changed);
        assert!(!events.attached);
        assert!(!monitor.is_connected());
    }

    #[test]
    fn unchanged_status_is_silent() {
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![connected(1)]));
        assert!(monitor.check_now().attached);
        assert_eq!(monitor.check_now(), MonitorEvents::default());
        assert_eq!(monitor.check_now(), MonitorEvents::default());
    }

    #[test]
    fn attach_detach_and_reattach() {
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![
            ProcessStatus::with_state(ProcessState::NotRunning),
            connected(1),
            ProcessStatus::with_state(ProcessState::NotRunning),
            connected(1),
        ]));
        assert!(!monitor.check_now().attached);
        let attach = monitor.check_now();
        assert!(attach.attached && attach.status_changed);
        let detach = monitor.check_now();
        assert!(detach.status_changed && !detach.attached);
        assert!(monitor.check_now().attached, "same pid after a gap is a new attach");
    }

    #[test]
    fn new_pid_while_connected_is_a_new_attach() {
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![connected(1), connected(2)]));
        assert!(monitor.check_now().attached);
        assert!(monitor.check_now().attached);
        assert_eq!(monitor.status().pid, 2);
    }

    #[test]
    fn version_change_on_the_same_pid_is_not_an_attach() {
        let mut with_version = connected(1);
        with_version.version = "version-abc".to_string();
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![connected(1), with_version]));
        assert!(monitor.check_now().attached);
        let events = monitor.check_now();
        assert!(events.status_changed && !events.attached);
    }

    #[test]
    fn probe_is_reachable() {
        let mut monitor = ProcessMonitor::new(FakeProbe::new(vec![]));
        monitor.probe_mut().detach();
        assert!(monitor.probe_mut().detached);
    }
}
