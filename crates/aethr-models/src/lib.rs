//! # aethr-models
//!
//! First-run model download and offline model state.
//!
//! Everything Aethr needs to dictate is fetched **once** over HTTPS, verified
//! with SHA-256, and then never touched again. This crate is the only place in
//! the product that is allowed to open a socket (PLAN G4), and it is driven
//! explicitly by the user from Settings → Models.
//!
//! ## The offline contract (PLAN D6 / G4)
//!
//! The installer stays small; models are fetched on first run with SHA-256
//! verification and resume. After [`install`] (or [`install_cancellable`])
//! returns, nothing in the product calls into [`HttpDownloader`] again — the
//! rest of the app only ever reads files from the model directory. There is no
//! background check, no polling and no telemetry here.
//!
//! ## Checksums
//!
//! Every installable entry in [`manifest`] carries the upstream SHA-256, so a
//! finished download is hashed before it is published onto its final path.
//! Parakeet has no URL yet (`ModelError::Unavailable`) and is therefore neither
//! downloadable nor verifiable; the UI renders it as not yet available. An
//! empty [`ModelSpec::sha256`] would mean "unpinned", but no shipping spec uses
//! that escape hatch anymore.
//!
//! ## Resume strategy
//!
//! [`Downloader::open`] returns only a body stream — the frozen trait has no
//! way to report the HTTP status or `Content-Length`. Resume therefore uses a
//! **prefix probe**: when a `.part` file exists, the caller reads the first
//! (≤64) bytes of the response and compares them with the first bytes of the
//! `.part`. A server that honoured `Range: bytes=<from>-` starts at `<from>`,
//! so its bytes normally differ from the file's first bytes and are appended.
//! A server that ignored the header starts at `0`, so the probe is identical
//! to the `.part` prefix: the file is truncated and restarted from those
//! probed bytes. If the two happen to match (a pathological, periodic file
//! body) the download simply restarts from zero — correct, just slower. The
//! probe can never produce a *false* "range honoured" result.
//!
//! ## `.part` files and cancellation
//!
//! Downloads are streamed into `<filename>.part` and only renamed onto the
//! final path after the checksum (or the declared size, when unpinned) has
//! been satisfied. A dropped connection, an I/O error or a cancel therefore
//! never leaves a half-written *final* model file; the `.part` is kept so the
//! next attempt resumes, and is only deleted after a checksum mismatch on a
//! complete body.

#![deny(clippy::todo)]
#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Streaming chunk size. Progress is reported at most once per chunk.
const CHUNK: usize = 64 * 1024;

/// Bytes read from the head of a resumed response to decide whether the server
/// honoured the `Range` header. See the crate docs.
const PREFIX_PROBE: usize = 64;

/// One downloadable model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    /// Stable identifier used in settings and status payloads.
    pub id: &'static str,
    /// Human-readable name shown in Settings → Models.
    pub label: &'static str,
    /// File name inside the model directory. Must be a single path component.
    pub filename: &'static str,
    /// HTTPS source. Empty when the artifact is not hosted yet.
    pub url: &'static str,
    /// Lower-case hex SHA-256 of the finished file. Empty means *unpinned*:
    /// verification is skipped and [`ModelStatus::verified`] reports `false`.
    /// Pinning these is a release task.
    pub sha256: &'static str,
    /// Declared size in bytes. Used for progress and as the completeness
    /// lower bound when resuming; `0` means unknown.
    pub size_bytes: u64,
    /// Whether the product cannot run without this model.
    pub required: bool,
}

/// The shipping manifest.
///
/// `whisper-tiny.en` is the 0.1.0 default and the only ASR artifact that is
/// currently hosted. Parakeet's ONNX export is not published yet, so its spec
/// has no URL and is marked optional.
pub fn manifest() -> Vec<ModelSpec> {
    vec![
        // The recogniser itself. whisper.cpp ships a Windows zip containing
        // whisper-cli.exe and its DLLs; unpacking it next to the model is what
        // makes the in-app install a single click.
        // Pinned on purpose: `releases/latest` currently points at a tag with
        // no Windows assets. v1.9.2 ships whisper-cli.exe + its DLLs under
        // `Release/`, which `install_zip` flattens into the model folder.
        ModelSpec {
            id: "whisper-runtime",
            label: "Whisper engine",
            filename: "whisper-bin-x64.zip",
            url: "https://github.com/ggerganov/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip",
            // GitHub's published asset digest for the v1.9.2 zip.
            sha256: "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a",
            size_bytes: 8_194_445,
            required: true,
        },
        // base.en is the quality/speed sweet spot; tiny is unusably rough for
        // dictation, which is exactly the complaint that produced this change.
        ModelSpec {
            id: "whisper-base.en",
            label: "Whisper Base (English)",
            filename: "ggml-base.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
            // Hugging Face LFS object id, i.e. SHA-256 of the file.
            sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
            size_bytes: 147_964_211,
            required: true,
        },
        ModelSpec {
            id: "whisper-small.en",
            label: "Whisper Small (English)",
            filename: "ggml-small.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
            sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
            size_bytes: 487_614_201,
            required: false,
        },
        ModelSpec {
            id: "whisper-tiny.en",
            label: "Whisper Tiny (English)",
            filename: "ggml-tiny.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin",
            sha256: "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f",
            size_bytes: 77_704_715,
            required: false,
        },
        // The ONNX export is not hosted anywhere stable yet, so this spec has
        // no URL. Whisper is the 0.1.0 default ASR path; Parakeet stays
        // optional until the export ships and its hash can be pinned.
        ModelSpec {
            id: "parakeet-tdt-0.6b-v2",
            label: "Parakeet TDT 0.6B v2",
            filename: "parakeet-tdt-0.6b-v2-int8.onnx",
            url: "",
            // TODO: pin after first verified download
            sha256: "",
            size_bytes: 631_000_000,
            required: false,
        },
    ]
}

/// Opens an HTTP response body for a model download.
///
/// Implementations must send `Range: bytes=<from>-` when `from > 0` and must
/// **not** fail when the server ignores it; the caller detects that case from
/// the body itself (see the crate docs) and restarts cleanly.
pub trait Downloader {
    /// Open a response body starting at byte `from`.
    fn open(&self, url: &str, from: u64) -> Result<Box<dyn Read>, ModelError>;
}

/// The only network-capable type in the product (PLAN G4).
///
/// Three-second-of-truth rules apply: a connect timeout, redirects followed by
/// `ureq`, and non-2xx responses surfaced as [`ModelError::HttpStatus`].
pub struct HttpDownloader;

impl Downloader for HttpDownloader {
    fn open(&self, url: &str, from: u64) -> Result<Box<dyn Read>, ModelError> {
        if url.is_empty() {
            return Err(ModelError::InvalidSpec {
                id: "unknown",
                reason: "empty download url",
            });
        }

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(30))
            .timeout_read(Duration::from_secs(60))
            .build();

        let mut request = agent.get(url).set(
            "User-Agent",
            concat!("AethrFlow/", env!("CARGO_PKG_VERSION")),
        );
        if from > 0 {
            request = request.set("Range", &format!("bytes={from}-"));
        }

        match request.call() {
            Ok(response) => Ok(response.into_reader()),
            Err(ureq::Error::Status(code, _)) => Err(ModelError::HttpStatus {
                url: url.to_string(),
                code,
            }),
            Err(ureq::Error::Transport(transport)) => Err(ModelError::Http {
                url: url.to_string(),
                detail: transport.to_string(),
            }),
        }
    }
}

/// Byte progress for one download.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes already on disk for this model (including resumed bytes).
    pub downloaded: u64,
    /// Expected total. Never smaller than `downloaded`.
    pub total: u64,
}

/// Installed/verifiable state of one manifest entry, serialised for the UI.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub id: String,
    pub label: String,
    pub filename: String,
    /// The final file exists.
    pub installed: bool,
    /// The final file matches a *pinned* checksum. Always `false` when the
    /// spec's `sha256` is empty (unpinned).
    pub verified: bool,
    /// Size of the final file, or of the `.part` file when only a partial
    /// download exists. `0` when nothing is on disk.
    pub bytes: u64,
    pub expected_bytes: u64,
    pub required: bool,
}

/// Typed failures for everything in this crate. Nothing panics.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// The spec cannot be used safely (bad filename, empty id, …).
    #[error("invalid model spec for '{id}': {reason}")]
    InvalidSpec {
        id: &'static str,
        reason: &'static str,
    },
    /// The model has no download URL yet (not hosted).
    #[error("model '{id}' is not available for download yet")]
    Unavailable { id: &'static str },
    /// The HTTP request could not be made at all (DNS, TLS, connect, …).
    #[error("request for {url} failed: {detail}")]
    Http { url: String, detail: String },
    /// The server answered with a non-success status.
    #[error("request for {url} returned HTTP {code}")]
    HttpStatus { url: String, code: u16 },
    /// Reading the response body failed (reset, TLS truncation, …). The
    /// `.part` file is retained for resume.
    #[error("download from {url} failed: {source}")]
    Transfer {
        url: String,
        #[source]
        source: io::Error,
    },
    /// A downloaded archive could not be unpacked.
    #[error("could not unpack {path}: {detail}")]
    Archive { path: String, detail: String },
    /// A local filesystem operation failed.
    #[error("i/o error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The body ended before the declared size was reached. The `.part` file
    /// is retained for resume.
    #[error("download incomplete: expected at least {expected} bytes, got {actual}")]
    Incomplete { expected: u64, actual: u64 },
    /// The finished body did not match the pinned hash. The `.part` file has
    /// been deleted.
    #[error("checksum mismatch for {path}: expected {expected}, got {actual}")]
    Checksum {
        path: PathBuf,
        expected: String,
        actual: String,
    },
    /// Cancelled by the caller. `.part` is retained.
    #[error("download cancelled")]
    Cancelled,
}

/// Hash and state of every manifest entry inside `dir`.
///
/// `dir` does not need to exist: every model is then reported as not
/// installed. Hashing a large installed file is a full read; callers should
/// cache the result rather than polling this on a timer.
pub fn status(dir: &Path) -> Vec<ModelStatus> {
    status_for(manifest(), dir)
}

fn status_for(specs: impl IntoIterator<Item = ModelSpec>, dir: &Path) -> Vec<ModelStatus> {
    specs
        .into_iter()
        .map(|spec| {
            let path = dir.join(spec.filename);
            let part = part_path(dir, spec.filename);

            let installed_len = fs::metadata(&path).ok().map(|meta| meta.len());
            let part_len = fs::metadata(&part).ok().map(|meta| meta.len()).unwrap_or(0);

            let installed = installed_len.is_some();
            let verified = installed
                && !spec.sha256.is_empty()
                && verify_file(&path, spec.sha256).unwrap_or(false);

            ModelStatus {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                filename: spec.filename.to_string(),
                installed,
                verified,
                bytes: installed_len.unwrap_or(part_len),
                expected_bytes: spec.size_bytes,
                required: spec.required,
            }
        })
        .collect()
}

/// Whether `path` matches the pinned lower-case hex `sha256`.
///
/// An empty hash means unpinned: this returns `Ok(true)` because there is
/// nothing to compare, but callers that need a real verdict (including
/// [`status`]) must treat an empty pin as unverified.
pub fn verify_file(path: &Path, sha256: &str) -> Result<bool, ModelError> {
    let expected = sha256.trim();
    if expected.is_empty() {
        return Ok(true);
    }
    let actual = hash_file(path)?;
    Ok(actual.eq_ignore_ascii_case(expected))
}

/// Bytes occupied by installed manifest files inside `dir`.
///
/// `.part` files are ignored; this is what Settings shows as disk usage.
/// Download a zip and unpack its **files** into `dir`, flattening one level of
/// directory structure.
///
/// whisper.cpp's release archive nests everything under `whisper-bin-x64/`,
/// but the app looks for `whisper-cli.exe` directly in the model folder. Rather
/// than teach the loader to search, normalise on install.
///
/// Archive paths are sanitised by `enclosed_name`, so a malicious zip cannot
/// escape `dir`.
pub fn install_zip(
    spec: &ModelSpec,
    dir: &Path,
    downloader: &dyn Downloader,
    progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, ModelError> {
    let archive_path = install(spec, dir, downloader, progress)?;

    let file = std::fs::File::open(&archive_path).map_err(|e| ModelError::Archive {
        path: archive_path.display().to_string(),
        detail: e.to_string(),
    })?;

    let mut archive = zip::ZipArchive::new(file).map_err(|e| ModelError::Archive {
        path: archive_path.display().to_string(),
        detail: e.to_string(),
    })?;

    for index in 0..archive.len() {
        let mut entry = match archive.by_index(index) {
            Ok(e) => e,
            Err(e) => {
                return Err(ModelError::Archive {
                    path: archive_path.display().to_string(),
                    detail: e.to_string(),
                })
            }
        };
        if entry.is_dir() {
            continue;
        }
        // `enclosed_name` returns None for traversal attempts; skipping is the
        // safe outcome, not an error we should surface.
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let Some(name) = relative.file_name() else {
            continue;
        };
        // Debug symbols are large and useless at runtime.
        if name.to_string_lossy().to_lowercase().ends_with(".pdb") {
            continue;
        }

        let target = dir.join(name);
        let mut out = std::fs::File::create(&target).map_err(|e| ModelError::Archive {
            path: target.display().to_string(),
            detail: e.to_string(),
        })?;
        std::io::copy(&mut entry, &mut out).map_err(|e| ModelError::Archive {
            path: target.display().to_string(),
            detail: e.to_string(),
        })?;
    }

    // Keep the archive: it is a few MB and makes the Models list show this
    // component as installed instead of "not downloaded".
    Ok(dir.to_path_buf())
}

pub fn total_installed_bytes(dir: &Path) -> u64 {
    manifest()
        .into_iter()
        .filter_map(|spec| fs::metadata(dir.join(spec.filename)).ok())
        .map(|meta| meta.len())
        .fold(0u64, u64::saturating_add)
}

/// Download `spec` into `dir`, resuming a partial `.part` when possible.
///
/// Returns the final path. See the crate docs for the resume and checksum
/// rules. The progress callback cannot cancel; use [`install_cancellable`] for
/// that.
pub fn install(
    spec: &ModelSpec,
    dir: &Path,
    downloader: &dyn Downloader,
    progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, ModelError> {
    match install_inner(spec, dir, downloader, progress, None)? {
        Outcome::Done(path) => Ok(path),
        // Unreachable without a cancellation flag, but model it explicitly
        // rather than panicking.
        Outcome::Cancelled => Err(ModelError::Cancelled),
    }
}

/// Like [`install`], but returns `Ok(None)` when `cancel` is set.
///
/// Cancellation is checked before the socket is opened and between chunks. The
/// `.part` file is **not** deleted, so a later call resumes where this one
/// stopped.
pub fn install_cancellable(
    spec: &ModelSpec,
    dir: &Path,
    downloader: &dyn Downloader,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<Option<PathBuf>, ModelError> {
    match install_inner(spec, dir, downloader, progress, Some(cancel))? {
        Outcome::Done(path) => Ok(Some(path)),
        Outcome::Cancelled => Ok(None),
    }
}

enum Outcome {
    Done(PathBuf),
    Cancelled,
}

fn install_inner(
    spec: &ModelSpec,
    dir: &Path,
    downloader: &dyn Downloader,
    progress: &mut dyn FnMut(Progress),
    cancel: Option<&AtomicBool>,
) -> Result<Outcome, ModelError> {
    validate_spec(spec)?;
    if spec.url.is_empty() {
        return Err(ModelError::Unavailable { id: spec.id });
    }

    fs::create_dir_all(dir).map_err(|source| ModelError::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    let target = dir.join(spec.filename);
    let part = part_path(dir, spec.filename);

    // 1. Already installed? An unpinned model cannot be re-verified, so its
    //    presence is all we can check. A pinned model that does not match is
    //    corrupt or stale: remove it so we never keep a bad final file.
    if target.is_file() {
        if spec.sha256.is_empty() || verify_file(&target, spec.sha256)? {
            return Ok(Outcome::Done(target));
        }
        fs::remove_file(&target).map_err(|source| ModelError::Io {
            path: target.clone(),
            source,
        })?;
    }

    // 2. A complete `.part` from an interrupted run may be finalized without
    //    any network traffic (crash between verify and rename).
    if let Ok(meta) = fs::metadata(&part) {
        let len = meta.len();
        let declared = spec.size_bytes;
        let complete = declared > 0 && len == declared;

        if spec.sha256.is_empty() {
            if complete {
                fs::rename(&part, &target).map_err(|source| ModelError::Io {
                    path: target.clone(),
                    source,
                })?;
                return Ok(Outcome::Done(target));
            }
            if declared > 0 && len > declared {
                // Larger than the declared artifact and unpinned: cannot be
                // ours. Start over rather than resume garbage.
                fs::remove_file(&part).map_err(|source| ModelError::Io {
                    path: part.clone(),
                    source,
                })?;
            }
        } else if declared > 0 && len >= declared {
            // A short pinned part cannot verify; only a full-length one is
            // worth hashing before deciding.
            if verify_file(&part, spec.sha256)? {
                fs::rename(&part, &target).map_err(|source| ModelError::Io {
                    path: target.clone(),
                    source,
                })?;
                return Ok(Outcome::Done(target));
            }
            fs::remove_file(&part).map_err(|source| ModelError::Io {
                path: part.clone(),
                source,
            })?;
        }
    }

    // 3. Resume point.
    let resume_from = match fs::metadata(&part) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == io::ErrorKind::NotFound => 0,
        Err(source) => {
            return Err(ModelError::Io {
                path: part.clone(),
                source,
            })
        }
    };

    if is_cancelled(cancel) {
        return Ok(Outcome::Cancelled);
    }

    // 4. Open the body and decide whether the server honoured the Range.
    let mut reader = downloader.open(spec.url, resume_from)?;

    let mut probe = [0u8; PREFIX_PROBE];
    let mut probe_len = 0usize;
    let mut restart = resume_from == 0;

    if resume_from > 0 {
        probe_len = read_probe(&mut *reader, &mut probe, spec.url)?;
        if probe_len > 0 {
            let compare = probe_len.min(resume_from as usize);
            let honoured = match read_file_prefix(&part, compare) {
                // Different bytes at offset 0 mean the body starts at
                // `resume_from`. Identical bytes mean the server ignored the
                // Range header and served from 0.
                Ok(head) => head.len() == compare && head != probe[..compare],
                Err(_) => false,
            };
            restart = !honoured;
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&part)
        .map_err(|source| ModelError::Io {
            path: part.clone(),
            source,
        })?;

    let mut part_len;
    if restart {
        file.set_len(0).map_err(|source| ModelError::Io {
            path: part.clone(),
            source,
        })?;
        file.seek(SeekFrom::Start(0))
            .map_err(|source| ModelError::Io {
                path: part.clone(),
                source,
            })?;
        part_len = 0;
    } else {
        part_len = resume_from;
        file.seek(SeekFrom::Start(part_len))
            .map_err(|source| ModelError::Io {
                path: part.clone(),
                source,
            })?;
    }

    if probe_len > 0 {
        file.write_all(&probe[..probe_len])
            .map_err(|source| ModelError::Io {
                path: part.clone(),
                source,
            })?;
        part_len = part_len.saturating_add(probe_len as u64);
    }

    let mut total = spec.size_bytes.max(part_len);
    progress(Progress {
        downloaded: part_len,
        total,
    });

    // 5. Stream in 64 KiB chunks, reporting at most once per chunk.
    let mut buf = vec![0u8; CHUNK];
    let mut unreported = 0usize;
    loop {
        if is_cancelled(cancel) {
            emit(&mut file, &part)?;
            return Ok(Outcome::Cancelled);
        }

        let read = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(ModelError::Transfer {
                    url: spec.url.to_string(),
                    source,
                })
            }
        };

        file.write_all(&buf[..read])
            .map_err(|source| ModelError::Io {
                path: part.clone(),
                source,
            })?;
        part_len = part_len.saturating_add(read as u64);
        total = total.max(part_len);
        unreported += read;

        if unreported >= CHUNK {
            unreported = 0;
            progress(Progress {
                downloaded: part_len,
                total,
            });
        }
    }

    emit(&mut file, &part)?;
    drop(file);

    // A clean EOF short of the declared size is an interrupted transfer, not a
    // finished one: keep the `.part` so the next run resumes.
    if spec.size_bytes > 0 && part_len < spec.size_bytes {
        return Err(ModelError::Incomplete {
            expected: spec.size_bytes,
            actual: part_len,
        });
    }

    progress(Progress {
        downloaded: part_len,
        total: total.max(part_len),
    });

    // 6. Verify before publishing. Only a full body is hashed: a short body is
    //    resumable and must not lose its `.part` to a checksum failure.
    if !spec.sha256.is_empty() {
        let actual = hash_file(&part)?;
        if !actual.eq_ignore_ascii_case(spec.sha256.trim()) {
            let _ = fs::remove_file(&part);
            return Err(ModelError::Checksum {
                path: part,
                expected: spec.sha256.to_string(),
                actual,
            });
        }
    }

    // 7. Atomic publish: the final path only ever appears complete.
    fs::rename(&part, &target).map_err(|source| ModelError::Io {
        path: target.clone(),
        source,
    })?;

    Ok(Outcome::Done(target))
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel
        .map(|flag| flag.load(Ordering::Acquire))
        .unwrap_or(false)
}

fn emit(file: &mut File, path: &Path) -> Result<(), ModelError> {
    file.flush().map_err(|source| ModelError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn part_path(dir: &Path, filename: &str) -> PathBuf {
    dir.join(format!("{filename}.part"))
}

fn hash_file(path: &Path) -> Result<String, ModelError> {
    let mut file = File::open(path).map_err(|source| ModelError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; CHUNK];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(ModelError::Io {
                    path: path.to_path_buf(),
                    source,
                })
            }
        }
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn read_probe(reader: &mut dyn Read, buf: &mut [u8], url: &str) -> Result<usize, ModelError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(ModelError::Transfer {
                    url: url.to_string(),
                    source,
                })
            }
        }
    }
    Ok(filled)
}

fn read_file_prefix(path: &Path, len: usize) -> Result<Vec<u8>, ModelError> {
    let mut file = File::open(path).map_err(|source| ModelError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut buf = vec![0u8; len];
    let mut filled = 0usize;
    while filled < len {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(ModelError::Io {
                    path: path.to_path_buf(),
                    source,
                })
            }
        }
    }
    buf.truncate(filled);
    Ok(buf)
}

/// A spec is only usable if its filename is exactly one ordinary path
/// component. This is the traversal guard: `..`, `/`, `\`, drive letters and
/// alternate-data-stream separators are rejected before any path is built.
fn validate_spec(spec: &ModelSpec) -> Result<(), ModelError> {
    let reason = if spec.id.is_empty() {
        Some("empty id")
    } else if spec.filename.is_empty() {
        Some("empty filename")
    } else if spec.filename.contains("..")
        || spec.filename.contains('/')
        || spec.filename.contains('\\')
        || spec.filename.contains(':')
        || spec.filename == "."
    {
        Some("filename must be a single path component")
    } else {
        let mut components = Path::new(spec.filename).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(_)), None) => None,
            _ => Some("filename must be a single path component"),
        }
    };

    match reason {
        Some(reason) => Err(ModelError::InvalidSpec {
            id: spec.id,
            reason,
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_ids_are_unique_and_well_formed() {
        let specs = manifest();
        assert!(
            specs.len() >= 4,
            "manifest should carry every installable part"
        );
        assert!(
            specs.iter().any(|s| s.required),
            "at least one part is required"
        );

        let mut seen = std::collections::HashSet::new();
        for spec in &specs {
            assert!(seen.insert(spec.id), "duplicate id {}", spec.id);
            validate_spec(spec).expect("manifest spec must validate");
        }

        for id in ["whisper-runtime", "whisper-base.en"] {
            let spec = specs
                .iter()
                .find(|spec| spec.id == id)
                .unwrap_or_else(|| panic!("{id} is present"));
            assert!(spec.required, "{id} must be required");
            assert!(spec.url.starts_with("https://"), "{id} must have a URL");
        }
    }

    #[test]
    fn rejects_traversal_and_separators() {
        for filename in ["../evil.bin", "sub/evil.bin", "sub\\evil.bin", "..", "."] {
            let spec = ModelSpec {
                id: "bad",
                label: "Bad",
                filename,
                url: "https://example.invalid/x",
                sha256: "",
                size_bytes: 1,
                required: false,
            };
            assert!(
                matches!(validate_spec(&spec), Err(ModelError::InvalidSpec { .. })),
                "filename {filename:?} must be rejected"
            );
        }
    }

    #[test]
    fn hex_is_lower_case() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    }

    #[test]
    fn status_verifies_pinned_models_and_reports_partial_bytes() {
        let dir =
            std::env::temp_dir().join(format!("aethr-models-unit-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");

        let data = b"pinned model bytes";
        fs::write(dir.join("pinned.bin"), data).expect("seed file");
        let sha = hex(&Sha256::digest(data));
        let pinned: &'static str = Box::leak(sha.into_boxed_str());

        let pinned_spec = ModelSpec {
            id: "pinned",
            label: "Pinned",
            filename: "pinned.bin",
            url: "https://example.invalid/pinned.bin",
            sha256: pinned,
            size_bytes: data.len() as u64,
            required: true,
        };
        let missing_spec = ModelSpec {
            id: "missing",
            label: "Missing",
            filename: "missing.bin",
            url: "https://example.invalid/missing.bin",
            sha256: "",
            size_bytes: 10,
            required: false,
        };

        fs::write(dir.join("missing.bin.part"), b"12345").expect("seed part");

        let reported = status_for(vec![pinned_spec, missing_spec], &dir);
        assert!(reported[0].installed);
        assert!(reported[0].verified, "pinned hash must verify");
        assert_eq!(reported[0].bytes, data.len() as u64);

        assert!(!reported[1].installed);
        assert!(!reported[1].verified);
        assert_eq!(reported[1].bytes, 5, ".part length is resume progress");

        let _ = fs::remove_dir_all(&dir);
    }
}
