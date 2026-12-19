//! End-to-end Download Manager for HostCode GUI.
//!
//! Aligns with HostCode's API-first, no-silent-download philosophy:
//! - Every download is explicitly triggered by the user.
//! - Hardware tiering (`host_ai_api::local_tier`, `tier_spec`, `thread_cap`)
//!   recommends local models sized to the user's RAM and CPU cores.
//! - Supports both local Ollama model pulls (`POST http://127.0.0.1:11434/api/pull`)
//!   with live NDJSON progress streaming and direct HTTPS artifact/model downloads
//!   via system `curl` (argv-only, no shell) with progress, cancellation, atomic
//!   `.part` -> final rename, and pure-Rust SHA-256 verification.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use directories::ProjectDirs;
use host_ai_api::agent::{cpu_cores, system_ram_gib};
use host_ai_api::{local_tier, thread_cap, tier_spec, LocalTier};

#[derive(Debug, Clone)]
pub struct HardwareRecommendation {
    pub ram_gib: u32,
    pub cores: usize,
    pub tier: LocalTier,
    pub model_spec: &'static str,
    pub context_tokens: u32,
    pub threads: usize,
    pub recommended_ollama_tag: &'static str,
}

impl HardwareRecommendation {
    pub fn detect() -> Self {
        let ram_gib = system_ram_gib().unwrap_or(0);
        let cores = cpu_cores();
        let tier = local_tier(ram_gib);
        let (model_spec, context_tokens) = tier_spec(tier);
        let threads = thread_cap(cores);
        let recommended_ollama_tag = match tier {
            LocalTier::ApiOnly => "qwen2.5-coder:1.5b",
            LocalTier::Small => "qwen2.5-coder:3b",
            LocalTier::Medium => "qwen2.5-coder:7b",
            LocalTier::Large => "qwen2.5-coder:14b",
        };
        Self {
            ram_gib,
            cores,
            tier,
            model_spec,
            context_tokens,
            threads,
            recommended_ollama_tag,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub size_hint: &'static str,
    pub description: &'static str,
    pub kind: CatalogKind,
}

#[derive(Debug, Clone)]
pub enum CatalogKind {
    OllamaModel { tag: &'static str },
    DirectHttps { url: &'static str, filename: &'static str },
}

pub fn default_catalog() -> Vec<CatalogItem> {
    vec![
        CatalogItem {
            id: "ollama-qwen-1.5b",
            name: "Qwen2.5-Coder 1.5B (Ollama)",
            category: "Local Model · Small",
            size_hint: "~1.0 GB",
            description: "Lightweight local coding fallback for 8 GB laptops (Q4_K_M).",
            kind: CatalogKind::OllamaModel {
                tag: "qwen2.5-coder:1.5b",
            },
        },
        CatalogItem {
            id: "ollama-qwen-3b",
            name: "Qwen2.5-Coder 3B (Ollama)",
            category: "Local Model · Small/Medium",
            size_hint: "~1.9 GB",
            description: "Default HostCode local coding model for 8–15 GB RAM.",
            kind: CatalogKind::OllamaModel {
                tag: "qwen2.5-coder:3b",
            },
        },
        CatalogItem {
            id: "ollama-qwen-7b",
            name: "Qwen2.5-Coder 7B (Ollama)",
            category: "Local Model · Medium",
            size_hint: "~4.7 GB",
            description: "Higher-accuracy local coding model for 16+ GB RAM.",
            kind: CatalogKind::OllamaModel {
                tag: "qwen2.5-coder:7b",
            },
        },
        CatalogItem {
            id: "ollama-qwen-14b",
            name: "Qwen2.5-Coder 14B (Ollama)",
            category: "Local Model · Large",
            size_hint: "~9.0 GB",
            description: "Large local coding model for 32+ GB RAM workstations.",
            kind: CatalogKind::OllamaModel {
                tag: "qwen2.5-coder:14b",
            },
        },
        CatalogItem {
            id: "hostcode-source-main",
            name: "HostCode Main Source Archive",
            category: "Release / Source",
            size_hint: "GitHub Tarball",
            description: "Download latest HostCode repository archive from GitHub.",
            kind: CatalogKind::DirectHttps {
                url: "https://codeload.github.com/xvibaan/hostcode/tar.gz/refs/heads/main",
                filename: "hostcode-main.tar.gz",
            },
        },
    ]
}

#[derive(Debug, Clone)]
pub enum DownloadSpec {
    DirectFile {
        url: String,
        filename: String,
        dest_dir: PathBuf,
        expected_sha256: Option<String>,
    },
    OllamaPull {
        model_tag: String,
        endpoint: String,
    },
}

#[derive(Debug, Clone)]
pub struct DownloadReceipt {
    pub label: String,
    pub saved_path: Option<PathBuf>,
    pub bytes: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DownloadedFileEntry {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Resolve the OS-standard HostCode downloads directory.
pub fn default_download_dir() -> PathBuf {
    ProjectDirs::from("com", "hostcode", "HostCode")
        .map(|d| d.data_local_dir().join("downloads"))
        .unwrap_or_else(|| PathBuf::from(".hostcode-downloads"))
}

/// Validate a download URL fail-closed:
/// - `https://` allowed for remote hosts
/// - `http://` allowed ONLY for loopback (`127.0.0.1`, `localhost`)
/// - Rejects embedded credentials (`@`), control chars, and empty hosts.
pub fn validate_download_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid download URL (empty or contains control characters)".into());
    }
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| "Download URL must include scheme (https://...)".to_string())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("Download URL must have a valid host without embedded credentials".into());
    }
    let host = authority
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(authority)
        .to_ascii_lowercase();
    match scheme {
        "https" => Ok(()),
        "http" if host == "127.0.0.1" || host == "localhost" => Ok(()),
        "http" => Err(format!(
            "Plain HTTP download refused for remote host '{}' (HTTPS required)",
            host
        )),
        other => Err(format!("Unsupported URL scheme '{}'", other)),
    }
}

/// Sanitize a filename so it cannot escape the destination directory.
pub fn sanitize_filename(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Filename cannot be empty".into());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") || trimmed == "." {
        return Err("Filename must not contain path separators or '..'".into());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Filename contains invalid control characters".into());
    }
    Ok(trimmed.to_string())
}

/// Query remote `Content-Length` via `curl -sIL` (best-effort; returns `None` if unavailable).
fn probe_content_length(url: &str) -> Option<u64> {
    let out = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--head",
            "--connect-timeout",
            "10",
            "--max-time",
            "15",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let headers = String::from_utf8_lossy(&out.stdout);
    let mut length = None;
    for line in headers.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(val) = lower.strip_prefix("content-length:") {
            if let Ok(n) = val.trim().parse::<u64>() {
                length = Some(n);
            }
        }
    }
    length
}

/// Download a file via system `curl` (no shell) into `dest_dir/filename` atomically,
/// reporting live byte progress, honoring `cancel`, and verifying SHA-256 if provided.
pub fn download_file_via_curl<F>(
    url: &str,
    filename: &str,
    dest_dir: &Path,
    expected_sha256: Option<&str>,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<DownloadReceipt, String>
where
    F: FnMut(u64, Option<u64>, String),
{
    validate_download_url(url)?;
    let safe_name = sanitize_filename(filename)?;
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create download directory '{}': {}", dest_dir.display(), e))?;

    let final_path = dest_dir.join(&safe_name);
    let part_path = dest_dir.join(format!("{}.part", safe_name));
    let _ = fs::remove_file(&part_path);

    let total_bytes = probe_content_length(url);
    on_progress(0, total_bytes, format!("Connecting to {}...", url));

    if cancel.load(Ordering::SeqCst) {
        return Err("Download cancelled".into());
    }

    let mut child = Command::new("curl")
        .args([
            "--location",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "20",
            "--output",
        ])
        .arg(&part_path)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start curl: {}", e))?;

    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part_path);
            return Err("Download cancelled by user".into());
        }

        let current_bytes = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        on_progress(
            current_bytes,
            total_bytes,
            format!("Downloading {}...", safe_name),
        );

        match child.try_wait() {
            Ok(Some(status)) => {
                let mut err_buf = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err_buf);
                }
                if !status.success() {
                    let _ = fs::remove_file(&part_path);
                    let detail = err_buf.trim();
                    return Err(if detail.is_empty() {
                        format!("curl failed with exit code {:?}", status.code())
                    } else {
                        format!("Download failed: {}", host_agent::redact(detail))
                    });
                }
                break;
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = fs::remove_file(&part_path);
                return Err(format!("Failed monitoring download process: {}", e));
            }
        }
    }

    let bytes = fs::metadata(&part_path)
        .map(|m| m.len())
        .map_err(|e| format!("Downloaded file missing: {}", e))?;

    on_progress(bytes, Some(bytes), "Computing SHA-256 checksum...".into());
    let actual_sha = sha256_file(&part_path)?;

    if let Some(expected) = expected_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !actual_sha.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "SHA-256 mismatch: expected {}, got {}",
                expected.to_ascii_lowercase(),
                actual_sha
            ));
        }
    }

    if let Err(rename_err) = fs::rename(&part_path, &final_path) {
        let _ = fs::remove_file(&final_path);
        fs::rename(&part_path, &final_path).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!(
                "Failed to finalize '{}': {} ({})",
                final_path.display(),
                rename_err,
                e
            )
        })?;
    }

    on_progress(bytes, Some(bytes), "Completed".into());
    Ok(DownloadReceipt {
        label: safe_name,
        saved_path: Some(final_path),
        bytes,
        sha256: Some(actual_sha),
    })
}

/// Pull a local model via a running Ollama daemon on loopback (`http://127.0.0.1:11434/api/pull`),
/// streaming NDJSON progress updates until completion or cancellation.
pub fn pull_ollama_model<F>(
    endpoint: &str,
    model_tag: &str,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<DownloadReceipt, String>
where
    F: FnMut(u64, Option<u64>, String),
{
    let tag = model_tag.trim();
    if tag.is_empty() || tag.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Invalid Ollama model tag".into());
    }
    let base = endpoint.trim_end_matches('/');
    if !host_ai_api::slot::local_endpoint_ok(base) {
        return Err("Ollama endpoint must be loopback (http://127.0.0.1 or http://localhost)".into());
    }
    let url = format!("{}/api/pull", base);
    let body = format!("{{\"name\":\"{}\",\"stream\":true}}", host_agent::json_escape(tag));

    on_progress(0, None, format!("Requesting Ollama pull for {}...", tag));

    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--no-buffer",
            "--connect-timeout",
            "10",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-d",
            &body,
            &url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to invoke curl for Ollama pull: {}", e))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture Ollama pull stream".to_string())?;
    let reader = BufReader::new(stdout);

    let mut last_completed: u64 = 0;
    let mut last_total: Option<u64> = None;
    let mut saw_success = false;

    for line in reader.lines() {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Ollama pull cancelled by user".into());
        }
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Ollama error: {}", err));
            }
            let status = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("pulling")
                .to_string();
            if status == "success" {
                saw_success = true;
            }
            if let Some(c) = val.get("completed").and_then(|v| v.as_u64()) {
                last_completed = c;
            }
            if let Some(t) = val.get("total").and_then(|v| v.as_u64()) {
                last_total = Some(t);
            }
            on_progress(last_completed, last_total, status);
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for Ollama pull: {}", e))?;
    if !status.success() {
        let mut err_buf = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut err_buf);
        }
        let detail = err_buf.trim();
        return Err(if detail.is_empty() {
            "Ollama daemon unreachable on http://127.0.0.1:11434 (start `ollama serve` first)".into()
        } else {
            format!("Ollama pull failed: {}", detail)
        });
    }

    if !saw_success {
        return Err("Ollama stream ended before reporting success".into());
    }

    Ok(DownloadReceipt {
        label: format!("ollama:{}", tag),
        saved_path: None,
        bytes: last_total.unwrap_or(last_completed),
        sha256: None,
    })
}

/// Probe local Ollama (`http://127.0.0.1:11434/api/tags`) to list installed local models.
pub fn list_ollama_models(endpoint: &str) -> Result<Vec<String>, String> {
    let base = endpoint.trim_end_matches('/');
    if !host_ai_api::slot::local_endpoint_ok(base) {
        return Err("Ollama endpoint must be loopback".into());
    }
    let url = format!("{}/api/tags", base);
    let out = Command::new("curl")
        .args(["--silent", "--show-error", "--connect-timeout", "3", "--max-time", "5", &url])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Failed to invoke curl: {}", e))?;

    if !out.status.success() {
        return Err("Ollama daemon not reachable on http://127.0.0.1:11434".into());
    }

    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid Ollama tags JSON: {}", e))?;

    let models = val
        .get("models")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("name").and_then(|n| n.as_str()).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(models)
}

/// Scan the downloads directory and list completed files (excluding `.part` files).
pub fn scan_downloaded_files(dir: &Path) -> Vec<DownloadedFileEntry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in read.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if name.ends_with(".part") {
            continue;
        }
        if let Ok(meta) = item.metadata() {
            if meta.is_file() {
                out.push(DownloadedFileEntry {
                    name,
                    path,
                    bytes: meta.len(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.2} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{} B", bytes)
    }
}

/// Pure-Rust SHA-256 (FIPS 180-4) with zero external crate dependencies.
pub fn sha256_bytes(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{:08x}", word));
    }
    hex
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed reading '{}' for SHA-256: {}", path.display(), e))?;
    Ok(sha256_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn url_validation_fails_closed() {
        assert!(validate_download_url("https://github.com/xvibaan/hostcode").is_ok());
        assert!(validate_download_url("http://127.0.0.1:8080/model.gguf").is_ok());
        assert!(validate_download_url("http://example.com/file.bin").is_err());
        assert!(validate_download_url("https://user:pass@example.com/a").is_err());
        assert!(validate_download_url("ftp://example.com/a").is_err());
    }

    #[test]
    fn filename_sanitization_blocks_traversal() {
        assert!(sanitize_filename("model.gguf").is_ok());
        assert!(sanitize_filename("../evil").is_err());
        assert!(sanitize_filename("a/b").is_err());
        assert!(sanitize_filename("a\\b").is_err());
        assert!(sanitize_filename("").is_err());
    }

    #[test]
    fn loopback_end_to_end_download_and_sha256_check() {
        let payload = b"hostcode-download-verified-payload-v26";
        let expected_sha = sha256_bytes(payload);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            // Serve up to 4 requests (HEAD + GET for valid test, HEAD + GET for mismatch test)
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let is_head = req.starts_with("HEAD ");
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                if !is_head {
                    let _ = stream.write_all(payload);
                }
                let _ = stream.flush();
            }
        });

        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("hostcode-dl-test-{}", nonce));
        let url = format!("http://{}/artifact.bin", addr);
        let cancel = Arc::new(AtomicBool::new(false));
        let mut saw_progress = false;

        let receipt = download_file_via_curl(
            &url,
            "artifact.bin",
            &dir,
            Some(&expected_sha),
            &cancel,
            |_, _, _| {
                saw_progress = true;
            },
        )
        .unwrap();

        assert!(saw_progress);
        assert_eq!(receipt.bytes, payload.len() as u64);
        assert_eq!(receipt.sha256.as_deref(), Some(expected_sha.as_str()));
        let saved = receipt.saved_path.unwrap();
        assert_eq!(fs::read(&saved).unwrap(), payload);

        // Now verify SHA-256 mismatch fails closed and cleans up .part
        let mismatch = download_file_via_curl(
            &url,
            "bad.bin",
            &dir,
            Some("0000000000000000000000000000000000000000000000000000000000000000"),
            &cancel,
            |_, _, _| {},
        );
        assert!(mismatch.is_err());
        assert!(!dir.join("bad.bin").exists());
        assert!(!dir.join("bad.bin.part").exists());

        let _ = server.join();
        let _ = fs::remove_dir_all(&dir);
    }
}
