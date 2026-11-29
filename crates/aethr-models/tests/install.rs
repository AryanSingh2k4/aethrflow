//! Offline tests for the model download/verify path. No test in this file
//! touches the network: every download goes through [`FakeDownloader`].

use std::cell::RefCell;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use aethr_models::{
    install, install_cancellable, manifest, status, total_installed_bytes, verify_file, Downloader,
    ModelError, ModelSpec, Progress,
};
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------------------
// Fakes
// ---------------------------------------------------------------------------

struct FakeReader {
    data: Vec<u8>,
    pos: usize,
    sent: usize,
    /// Fail after this many bytes, simulating a dropped connection.
    fail_after: Option<usize>,
}

impl Read for FakeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(limit) = self.fail_after {
            if self.sent >= limit {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "fake connection dropped",
                ));
            }
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }

        let mut len = (self.data.len() - self.pos).min(buf.len());
        if let Some(limit) = self.fail_after {
            len = len.min(limit.saturating_sub(self.sent));
        }
        buf[..len].copy_from_slice(&self.data[self.pos..self.pos + len]);
        self.pos += len;
        self.sent += len;
        Ok(len)
    }
}

struct FakeDownloader {
    body: Vec<u8>,
    range_supported: bool,
    fail_after: Option<usize>,
    requests: RefCell<Vec<u64>>,
}

impl FakeDownloader {
    fn new(body: Vec<u8>) -> Self {
        Self {
            body,
            range_supported: true,
            fail_after: None,
            requests: RefCell::new(Vec::new()),
        }
    }

    fn without_range(body: Vec<u8>) -> Self {
        Self {
            range_supported: false,
            ..Self::new(body)
        }
    }

    fn fail_after(mut self, bytes: usize) -> Self {
        self.fail_after = Some(bytes);
        self
    }

    fn requests(&self) -> Vec<u64> {
        self.requests.borrow().clone()
    }

    fn request_count(&self) -> usize {
        self.requests.borrow().len()
    }
}

impl Downloader for FakeDownloader {
    fn open(&self, _url: &str, from: u64) -> Result<Box<dyn Read>, ModelError> {
        self.requests.borrow_mut().push(from);
        let start = if self.range_supported {
            (from as usize).min(self.body.len())
        } else {
            0
        };
        Ok(Box::new(FakeReader {
            data: self.body[start..].to_vec(),
            pos: 0,
            sent: 0,
            fail_after: self.fail_after,
        }))
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn temp_dir(name: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "aethr-models-{}-{}-{}",
        std::process::id(),
        name,
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("create temp dir");
    path
}

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// `ModelSpec` borrows `&'static str`, so test hashes are leaked once.
fn leak_sha(bytes: &[u8]) -> &'static str {
    Box::leak(sha_hex(bytes).into_boxed_str())
}

fn spec(filename: &'static str, sha256: &'static str, size_bytes: u64) -> ModelSpec {
    ModelSpec {
        id: "test-model",
        label: "Test Model",
        filename,
        url: "https://example.invalid/test-model.bin",
        sha256,
        size_bytes,
        required: true,
    }
}

fn body(len: usize) -> Vec<u8> {
    // Non-repeating-ish binary payload so the resume prefix probe has
    // something to compare against.
    (0..len).map(|i| ((i * 31 + i / 7) % 251) as u8).collect()
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).expect("read file")
}

fn assert_clean_install(dir: &Path, filename: &str, expected: &[u8]) {
    let target = dir.join(filename);
    assert!(target.is_file(), "final file must exist");
    assert_eq!(read(&target), expected, "final bytes must match");
    assert!(
        !dir.join(format!("{filename}.part")).exists(),
        ".part must be removed after a successful install"
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn full_download_installs_and_removes_part() {
    let dir = temp_dir("full");
    let _cleanup = Cleanup(dir.clone());

    let data = body(300_000);
    let downloader = FakeDownloader::new(data.clone());
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);

    let mut progress_calls = 0usize;
    let mut last = Progress::default();
    let mut progress = |p: Progress| {
        progress_calls += 1;
        last = p;
    };

    let path = install(&spec, &dir, &downloader, &mut progress).expect("install");

    assert_eq!(path, dir.join("model.bin"));
    assert_clean_install(&dir, "model.bin", &data);
    assert_eq!(downloader.requests(), vec![0], "fresh download starts at 0");
    assert!(progress_calls >= 4, "progress reported per 64 KiB chunk");
    assert_eq!(last.downloaded, data.len() as u64);
    assert_eq!(last.total, data.len() as u64);
}

#[test]
fn existing_verified_model_skips_the_downloader() {
    let dir = temp_dir("idempotent");
    let _cleanup = Cleanup(dir.clone());

    let data = body(4096);
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);
    fs::write(dir.join("model.bin"), &data).expect("seed model");

    let downloader = FakeDownloader::new(data.clone());
    let path = install(&spec, &dir, &downloader, &mut |_| {}).expect("install");

    assert_eq!(path, dir.join("model.bin"));
    assert_eq!(downloader.request_count(), 0, "verified file is reused");
}

#[test]
fn dropped_download_keeps_part_and_resumes() {
    let dir = temp_dir("resume");
    let _cleanup = Cleanup(dir.clone());

    let data = body(400_000);
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);
    let fail_at = 150_000usize;

    let downloader = FakeDownloader::new(data.clone()).fail_after(fail_at);
    let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("drop must fail");

    assert!(matches!(err, ModelError::Transfer { .. }), "got {err:?}");
    let part = dir.join("model.bin.part");
    assert!(part.is_file(), ".part must be retained");
    assert_eq!(
        fs::metadata(&part).expect("part metadata").len(),
        fail_at as u64
    );
    assert!(
        !dir.join("model.bin").exists(),
        "no half-written final file"
    );

    let downloader = FakeDownloader::new(data.clone());
    install(&spec, &dir, &downloader, &mut |_| {}).expect("resume install");

    assert_eq!(
        downloader.requests(),
        vec![fail_at as u64],
        "resume must ask the server for the remaining bytes"
    );
    assert_clean_install(&dir, "model.bin", &data);
}

#[test]
fn server_ignoring_range_restarts_cleanly() {
    let dir = temp_dir("no-range");
    let _cleanup = Cleanup(dir.clone());

    let data = body(400_000);
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);
    let fail_at = 150_000usize;

    let downloader = FakeDownloader::without_range(data.clone()).fail_after(fail_at);
    let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("drop must fail");
    assert!(matches!(err, ModelError::Transfer { .. }), "got {err:?}");
    assert_eq!(
        fs::metadata(dir.join("model.bin.part"))
            .expect("part metadata")
            .len(),
        fail_at as u64
    );

    // This server now serves the whole body from 0, ignoring Range.
    let downloader = FakeDownloader::without_range(data.clone());
    install(&spec, &dir, &downloader, &mut |_| {}).expect("restart install");

    assert_eq!(
        downloader.requests(),
        vec![fail_at as u64],
        "the resume request is attempted first"
    );
    assert_clean_install(&dir, "model.bin", &data);
}

#[test]
fn checksum_mismatch_errors_and_deletes_part() {
    let dir = temp_dir("checksum");
    let _cleanup = Cleanup(dir.clone());

    let data = body(200_000);
    let wrong = leak_sha(b"definitely not the model");
    let spec = spec("model.bin", wrong, data.len() as u64);
    let downloader = FakeDownloader::new(data.clone());

    let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("checksum must fail");

    match err {
        ModelError::Checksum {
            expected, actual, ..
        } => {
            assert_eq!(expected, wrong);
            assert_eq!(actual, sha_hex(&data));
        }
        other => panic!("expected Checksum, got {other:?}"),
    }
    assert!(
        !dir.join("model.bin.part").exists(),
        ".part must be deleted"
    );
    assert!(
        !dir.join("model.bin").exists(),
        "no final file is published"
    );
}

#[test]
fn unpinned_sha_succeeds_but_reports_unverified() {
    let dir = temp_dir("unpinned");
    let _cleanup = Cleanup(dir.clone());

    let data = body(100_000);
    // Land the artifact at the real manifest filename so `status()` sees it.
    let spec = spec("ggml-tiny.en.bin", "", data.len() as u64);
    let downloader = FakeDownloader::new(data.clone());

    install(&spec, &dir, &downloader, &mut |_| {}).expect("unpinned install");
    assert_clean_install(&dir, "ggml-tiny.en.bin", &data);

    let reported = status(&dir);
    let entry = reported
        .iter()
        .find(|m| m.id == "whisper-tiny.en")
        .expect("manifest entry");
    assert!(entry.installed);
    assert!(!entry.verified, "empty sha256 can never verify");
    assert_eq!(entry.bytes, data.len() as u64);

    assert!(
        verify_file(&dir.join("ggml-tiny.en.bin"), "").expect("empty pin never fails"),
        "empty pin is trivially matching"
    );
}

#[test]
fn status_reports_installed_verified_and_bytes() {
    let dir = temp_dir("status");
    let _cleanup = Cleanup(dir.clone());

    // Whisper: installed (the shipping manifest is still unpinned).
    let whisper = manifest()
        .into_iter()
        .find(|spec| spec.id == "whisper-tiny.en")
        .expect("whisper");
    fs::write(dir.join(whisper.filename), body(50_000)).expect("seed whisper");

    // Silero: installed with a different size.
    let silero = manifest()
        .into_iter()
        .find(|spec| spec.id == "silero-vad")
        .expect("silero");
    fs::write(dir.join(silero.filename), body(12_345)).expect("seed silero");

    // Parakeet: absent, only a stale .part from an earlier attempt.
    fs::write(dir.join("parakeet-tdt-0.6b-v2-int8.onnx.part"), body(999)).expect("seed part");

    let reported = status(&dir);
    assert_eq!(reported.len(), manifest().len());

    let whisper_status = reported
        .iter()
        .find(|m| m.id == "whisper-tiny.en")
        .expect("whisper status");
    assert!(whisper_status.installed);
    assert_eq!(whisper_status.bytes, 50_000);
    assert_eq!(whisper_status.expected_bytes, whisper.size_bytes);
    assert!(
        !whisper_status.verified,
        "unpinned models are never verified"
    );

    let silero_status = reported
        .iter()
        .find(|m| m.id == "silero-vad")
        .expect("silero status");
    assert!(silero_status.installed);
    assert_eq!(silero_status.bytes, 12_345);
    assert_eq!(silero_status.expected_bytes, silero.size_bytes);

    let parakeet = reported
        .iter()
        .find(|m| m.id == "parakeet-tdt-0.6b-v2")
        .expect("parakeet status");
    assert!(!parakeet.installed);
    assert_eq!(parakeet.bytes, 999, "partial bytes are reported for resume");
    assert!(!parakeet.required);

    // The JSON shape the UI consumes is camelCase.
    let json = serde_json::to_string(&reported).expect("serialise status");
    assert!(json.contains("\"expectedBytes\""));
    assert!(json.contains("\"id\""));
}

#[test]
fn total_installed_bytes_ignores_part_files() {
    let dir = temp_dir("total");
    let _cleanup = Cleanup(dir.clone());

    let specs = manifest();
    let whisper = &specs[0];
    let silero = &specs[1];

    fs::write(dir.join(whisper.filename), vec![0u8; 1234]).expect("seed whisper");
    fs::write(dir.join(silero.filename), vec![0u8; 2000]).expect("seed silero");
    fs::write(
        dir.join(format!("{}.part", whisper.filename)),
        vec![0u8; 9999],
    )
    .expect("seed part");

    assert_eq!(total_installed_bytes(&dir), 3234);
    assert_eq!(total_installed_bytes(&dir.join("missing")), 0);
}

#[test]
fn rejects_path_traversal_filenames() {
    let dir = temp_dir("traversal");
    let _cleanup = Cleanup(dir.clone());

    for filename in [
        "../escape.bin",
        "nested/escape.bin",
        "nested\\escape.bin",
        "..",
    ] {
        let spec = spec(filename, "", 10);
        let downloader = FakeDownloader::new(vec![0u8; 10]);
        let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("must reject");

        assert!(
            matches!(err, ModelError::InvalidSpec { .. }),
            "filename {filename:?} must be InvalidSpec, got {err:?}"
        );
        assert_eq!(downloader.request_count(), 0, "no network for a bad spec");
    }

    assert!(
        !dir.parent().expect("parent").join("escape.bin").exists(),
        "nothing may be written outside the model directory"
    );
}

#[test]
fn model_without_url_is_reported_as_unavailable() {
    let dir = temp_dir("unavailable");
    let _cleanup = Cleanup(dir.clone());

    let spec = ModelSpec {
        url: "",
        ..spec("model.onnx", "", 100)
    };
    let downloader = FakeDownloader::new(vec![0u8; 100]);
    let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("no url");

    assert!(matches!(err, ModelError::Unavailable { .. }), "got {err:?}");
    assert_eq!(downloader.request_count(), 0);
}

#[test]
fn cancellation_keeps_part_and_returns_none() {
    let dir = temp_dir("cancel");
    let _cleanup = Cleanup(dir.clone());

    let data = body(200_000);
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);
    let part = dir.join("model.bin.part");
    fs::write(&part, &data[..5000]).expect("seed partial download");

    let downloader = FakeDownloader::new(data.clone());
    let cancel = AtomicBool::new(true);
    let outcome = install_cancellable(&spec, &dir, &downloader, &mut |_| {}, &cancel)
        .expect("cancel is not an error");

    assert!(outcome.is_none(), "cancel reports Ok(None)");
    assert_eq!(
        downloader.request_count(),
        0,
        "no socket when already cancelled"
    );
    assert_eq!(fs::metadata(&part).expect("part metadata").len(), 5000);
    assert!(!dir.join("model.bin").exists());
}

#[test]
fn cancellation_mid_stream_keeps_bytes_for_resume() {
    let dir = temp_dir("cancel-mid");
    let _cleanup = Cleanup(dir.clone());

    let data = body(500_000);
    let spec = spec("model.bin", leak_sha(&data), data.len() as u64);
    let downloader = FakeDownloader::new(data.clone());
    let cancel = AtomicBool::new(false);

    let mut seen = 0u64;
    let mut progress = |p: Progress| {
        seen = p.downloaded;
        if p.downloaded >= 2 * 65_536 {
            cancel.store(true, Ordering::Release);
        }
    };

    let outcome = install_cancellable(&spec, &dir, &downloader, &mut progress, &cancel)
        .expect("mid-stream cancel");
    assert!(outcome.is_none());
    assert!(seen >= 2 * 65_536);

    let part = dir.join("model.bin.part");
    let part_len = fs::metadata(&part).expect("part metadata").len();
    assert!(part_len >= seen, "bytes written before cancel are kept");
    assert!(part_len < data.len() as u64);
    assert!(!dir.join("model.bin").exists());

    // Resume with cancellation cleared.
    cancel.store(false, Ordering::Release);
    let downloader = FakeDownloader::new(data.clone());
    install_cancellable(&spec, &dir, &downloader, &mut |_| {}, &cancel)
        .expect("resume")
        .expect("completed after resume");
    assert_eq!(downloader.requests(), vec![part_len]);
    assert_clean_install(&dir, "model.bin", &data);
}

#[test]
fn verify_file_matches_and_mismatches() {
    let dir = temp_dir("verify");
    let _cleanup = Cleanup(dir.clone());

    let data = body(1000);
    let path = dir.join("model.bin");
    fs::write(&path, &data).expect("seed file");

    assert!(verify_file(&path, &sha_hex(&data)).expect("verify"));
    assert!(verify_file(&path, &sha_hex(&data).to_uppercase()).expect("verify case-insensitive"));
    assert!(!verify_file(&path, &sha_hex(b"other")).expect("verify mismatch"));
    assert!(verify_file(&path, "").expect("empty pin"));
    assert!(matches!(
        verify_file(&dir.join("missing.bin"), &sha_hex(&data)),
        Err(ModelError::Io { .. })
    ));
}

#[test]
fn short_body_without_checksum_is_treated_as_incomplete() {
    let dir = temp_dir("short");
    let _cleanup = Cleanup(dir.clone());

    let data = body(10_000);
    // Declared size is larger than the body: a truncated transfer.
    let spec = spec("model.bin", "", 20_000);
    let downloader = FakeDownloader::new(data);

    let err = install(&spec, &dir, &downloader, &mut |_| {}).expect_err("incomplete");
    assert!(
        matches!(
            err,
            ModelError::Incomplete {
                expected: 20_000,
                actual: 10_000
            }
        ),
        "got {err:?}"
    );
    assert_eq!(
        fs::metadata(dir.join("model.bin.part"))
            .expect("part metadata")
            .len(),
        10_000
    );
    assert!(!dir.join("model.bin").exists());
}
