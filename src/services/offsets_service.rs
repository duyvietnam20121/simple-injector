//! Owns the offsets table: loads the local cache, downloads a fresh copy in the background
//! (manually or periodically), detects which Roblox version the table was generated for, and
//! writes the cache back.
//!
//! There is no event loop here: a download runs on a worker thread and the UI calls
//! [`OffsetsService::poll`] (cheap) every frame to collect the result.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

use crate::core::offsets::{
    OffsetMap, load_offsets_cache, parse_offsets_header, parse_offsets_version, save_offsets_cache,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Downloaded and parsed successfully; the cache was updated.
    Updated,
    /// Network / HTTP error or timeout; the existing offsets are kept.
    NetworkError,
    /// Downloaded, but no valid entries; the existing offsets are kept.
    EmptyResult,
    /// The response exceeded the size limit and was rejected.
    TooLarge,
}

/// Where the current table came from, so users can tell fresh data from stale data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// No data yet.
    None,
    /// Loaded from the cache file on disk (may be stale).
    Cache,
    /// Just downloaded from the online source.
    Network,
}

enum FetchError {
    TooLarge(String),
    Network(String),
}

pub struct OffsetsService {
    source_url: String,
    cache_path: PathBuf,
    offsets: OffsetMap,
    version: String,
    source: Source,
    loaded_at: Option<DateTime<Local>>,
    last_error: String,
    auto_interval: Option<Duration>,
    last_auto: Instant,
    max_body_bytes: u64,
    timeout: Duration,
    in_flight: Option<Receiver<Result<String, FetchError>>>,
}

fn fetch(url: &str, timeout: Duration, max_body_bytes: u64) -> Result<String, FetchError> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into();
    let mut response = agent.get(url).call().map_err(|e| FetchError::Network(e.to_string()))?;

    let too_large = || {
        FetchError::TooLarge(format!("The response is over the {max_body_bytes}-byte limit"))
    };
    let body = match response.body_mut().with_config().limit(max_body_bytes + 1).read_to_vec() {
        Ok(body) => body,
        Err(ureq::Error::BodyExceedsLimit(_)) => return Err(too_large()),
        Err(error) => return Err(FetchError::Network(error.to_string())),
    };
    if body.len() as u64 > max_body_bytes {
        return Err(FetchError::TooLarge(format!(
            "The response is {} bytes, over the {max_body_bytes}-byte limit",
            body.len()
        )));
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

impl OffsetsService {
    pub fn new(source_url: impl Into<String>, cache_path: PathBuf) -> Self {
        Self {
            source_url: source_url.into(),
            cache_path,
            offsets: OffsetMap::new(),
            version: String::new(),
            source: Source::None,
            loaded_at: None,
            last_error: String::new(),
            auto_interval: None,
            last_auto: Instant::now(),
            max_body_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(10),
            in_flight: None,
        }
    }

    /// Loads the cache (offsets + version) from disk; call once at startup.
    pub fn load_cache(&mut self) {
        let (offsets, version) = load_offsets_cache(&self.cache_path);
        self.source = if offsets.is_empty() { Source::None } else { Source::Cache };
        self.loaded_at = if offsets.is_empty() {
            None
        } else {
            std::fs::metadata(&self.cache_path).and_then(|m| m.modified()).ok().map(DateTime::<Local>::from)
        };
        self.offsets = offsets;
        self.version = version;
    }

    /// Starts a download on a worker thread; ignored while another one is running.
    /// Returns true when a download was started.
    pub fn refresh(&mut self) -> bool {
        if self.in_flight.is_some() {
            return false;
        }
        let (sender, receiver) = mpsc::channel();
        let (url, timeout, max) = (self.source_url.clone(), self.timeout, self.max_body_bytes);
        thread::spawn(move || {
            let _ = sender.send(fetch(&url, timeout, max));
        });
        self.in_flight = Some(receiver);
        true
    }

    /// Refreshes every `interval`; call [`tick`](Self::tick) regularly.
    pub fn start_auto_refresh(&mut self, interval: Duration) {
        self.auto_interval = Some(interval);
        self.last_auto = Instant::now();
    }

    pub fn stop_auto_refresh(&mut self) {
        self.auto_interval = None;
    }

    pub fn is_auto_refreshing(&self) -> bool {
        self.auto_interval.is_some()
    }

    /// Starts the periodic download when it is due. Returns true when one was started.
    pub fn tick(&mut self) -> bool {
        match self.auto_interval {
            Some(interval) if self.last_auto.elapsed() >= interval => {
                self.last_auto = Instant::now();
                self.refresh()
            }
            _ => false,
        }
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub fn set_max_body_bytes(&mut self, bytes: u64) {
        self.max_body_bytes = bytes;
    }

    pub fn offsets(&self) -> &OffsetMap {
        &self.offsets
    }

    /// Roblox version the current offsets belong to (empty if unknown).
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// When the current data was downloaded (network) or saved (cache).
    pub fn loaded_at(&self) -> Option<DateTime<Local>> {
        self.loaded_at
    }

    /// Error of the most recent download; empty if it succeeded (or none has run).
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    pub fn is_refreshing(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Collects the result of a finished download, if any. The second value describes the
    /// error when the outcome is not `Updated`.
    pub fn poll(&mut self) -> Option<(Outcome, String)> {
        let message = match self.in_flight.as_ref()?.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(FetchError::Network("the download thread stopped".into())),
        };
        self.in_flight = None;
        Some(self.finish(message))
    }

    fn finish(&mut self, message: Result<String, FetchError>) -> (Outcome, String) {
        let source = match message {
            Ok(source) => source,
            Err(FetchError::Network(error)) => {
                self.last_error = error.clone();
                return (Outcome::NetworkError, error);
            }
            Err(FetchError::TooLarge(error)) => {
                self.last_error = error.clone();
                return (Outcome::TooLarge, error);
            }
        };

        let parsed = parse_offsets_header(&source);
        if parsed.is_empty() {
            self.last_error = "The source contains no valid offset entries".to_string();
            return (Outcome::EmptyResult, self.last_error.clone());
        }

        self.offsets = parsed;
        self.version = parse_offsets_version(&source);
        self.source = Source::Network;
        self.loaded_at = Some(Local::now());
        self.last_error.clear();

        if let Err(error) = save_offsets_cache(&self.cache_path, &self.offsets, &self.version) {
            eprintln!("Could not save the offsets cache: {error}");
        }
        (Outcome::Updated, String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves one HTTP response per entry, then stops.
    fn serve(responses: Vec<(u16, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/FFlags.hpp", listener.local_addr().unwrap());
        thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        url
    }

    fn wait(service: &mut OffsetsService) -> (Outcome, String) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if let Some(result) = service.poll() {
                return result;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the refresh did not finish");
    }

    fn service(url: String) -> (OffsetsService, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let service = OffsetsService::new(url, dir.path().join("offsets.json"));
        (service, dir)
    }

    const HEADER: &str = r#"constexpr auto ClientVersion = "version-0123456789abcdef";
        uintptr_t FFlagFoo = 0x10; uintptr_t DFIntBar = 0x20;"#;

    #[test]
    fn downloads_parses_and_caches() {
        let (mut service, dir) = service(serve(vec![(200, HEADER.as_bytes().to_vec())]));
        assert!(service.is_empty());
        assert!(service.refresh());
        assert!(service.is_refreshing());
        assert!(!service.refresh(), "a second refresh while one is running is ignored");

        let (outcome, detail) = wait(&mut service);
        assert_eq!((outcome, detail.as_str()), (Outcome::Updated, ""));
        assert!(!service.is_refreshing());
        assert_eq!(service.source(), Source::Network);
        assert_eq!(service.version(), "version-0123456789abcdef");
        assert_eq!(service.offsets()["Foo"], 0x10);
        assert!(service.loaded_at().is_some());
        assert!(service.last_error().is_empty());

        // a new service picks the data up from the cache
        let mut cached = OffsetsService::new("http://127.0.0.1:1/unused", dir.path().join("offsets.json"));
        cached.load_cache();
        assert_eq!(cached.source(), Source::Cache);
        assert_eq!(cached.version(), "version-0123456789abcdef");
        assert_eq!(cached.offsets().len(), service.offsets().len());
    }

    #[test]
    fn http_errors_keep_the_existing_offsets() {
        let (mut service, _dir) = service(serve(vec![(200, HEADER.as_bytes().to_vec()), (404, b"nope".to_vec())]));
        service.refresh();
        assert_eq!(wait(&mut service).0, Outcome::Updated);
        let before = service.offsets().len();

        service.refresh();
        let (outcome, detail) = wait(&mut service);
        assert_eq!(outcome, Outcome::NetworkError);
        assert!(!detail.is_empty());
        assert_eq!(service.last_error(), detail);
        assert_eq!(service.offsets().len(), before);
        assert_eq!(service.source(), Source::Network);
    }

    #[test]
    fn unreachable_server_is_a_network_error() {
        let (mut service, _dir) = service("http://127.0.0.1:1/FFlags.hpp".to_string());
        service.set_timeout(Duration::from_secs(3));
        service.refresh();
        assert_eq!(wait(&mut service).0, Outcome::NetworkError);
    }

    #[test]
    fn empty_and_oversized_bodies_are_rejected() {
        let (mut service, _dir) = service(serve(vec![(200, b"no offsets here".to_vec()), (200, vec![b'x'; 5000])]));
        service.set_max_body_bytes(1000);

        service.refresh();
        let (outcome, _) = wait(&mut service);
        assert_eq!(outcome, Outcome::EmptyResult);
        assert!(service.is_empty());

        service.refresh();
        let (outcome, detail) = wait(&mut service);
        assert_eq!(outcome, Outcome::TooLarge);
        assert!(detail.contains("1000"), "{detail}");
        assert!(service.is_empty());
    }

    #[test]
    fn auto_refresh_fires_when_due() {
        let (mut service, _dir) = service(serve(vec![(200, HEADER.as_bytes().to_vec())]));
        assert!(!service.is_auto_refreshing());
        assert!(!service.tick());

        service.start_auto_refresh(Duration::from_millis(30));
        assert!(service.is_auto_refreshing());
        assert!(!service.tick(), "not due yet");
        thread::sleep(Duration::from_millis(60));
        assert!(service.tick());
        assert_eq!(wait(&mut service).0, Outcome::Updated);

        service.stop_auto_refresh();
        thread::sleep(Duration::from_millis(60));
        assert!(!service.tick());
    }

    #[test]
    fn missing_cache_leaves_the_service_empty() {
        let (mut service, _dir) = service("http://127.0.0.1:1/x".to_string());
        service.load_cache();
        assert_eq!(service.source(), Source::None);
        assert!(service.loaded_at().is_none());
        assert!(service.is_empty());
    }
}
