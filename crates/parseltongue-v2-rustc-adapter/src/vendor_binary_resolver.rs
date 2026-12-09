//! Vendored companion binary resolution (codebase-memory-mcp & rust-analyzer)
//! and third-party license attribution.

use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VendorTool {
    CodebaseMemoryMcp,
    RustAnalyzer,
}

impl VendorTool {
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::CodebaseMemoryMcp => "codebase-memory-mcp",
            Self::RustAnalyzer => "rust-analyzer",
        }
    }

    pub fn env_override_key(self) -> &'static str {
        match self {
            Self::CodebaseMemoryMcp => "PARSELTongue_CBM_BIN",
            Self::RustAnalyzer => "PARSELTongue_RA_BIN",
        }
    }

    pub fn pinned_version(self) -> &'static str {
        match self {
            Self::CodebaseMemoryMcp => "0.12.1",
            Self::RustAnalyzer => "2026-12-07",
        }
    }
}

fn cache_vendor_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".cache")
            .join("parseltongue")
            .join("vendor")
            .join(env!("CARGO_PKG_VERSION"))
    })
}

fn is_executable_working(bin: &PathBuf, probe_arg: &str) -> bool {
    Command::new(bin)
        .arg(probe_arg)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VendorBinarySource {
    Embedded,
    VendorCache,
    LocalBin,
    SystemPath,
    EnvOverride,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedVendorBinary {
    pub path: PathBuf,
    pub source: VendorBinarySource,
}

impl ResolvedVendorBinary {
    pub fn format_provenance_label(&self) -> String {
        match self.source {
            VendorBinarySource::Embedded => "embedded".to_string(),
            VendorBinarySource::VendorCache => format!("cache:{}", self.path.display()),
            VendorBinarySource::LocalBin
            | VendorBinarySource::SystemPath
            | VendorBinarySource::EnvOverride => format!("external:{}", self.path.display()),
        }
    }
}

/// Resolve a companion binary with typed provenance in deterministic order:
/// 1. Explicit env override (`PARSELTongue_CBM_BIN` / `PARSELTongue_RA_BIN`)
/// 2. Cached vendored binary (`~/.cache/parseltongue/vendor/<version>/<tool>`)
/// 3. User-local install (`~/.local/bin/<tool>`)
/// 4. `PATH` lookup (`<tool>`)
pub fn resolve_vendor_binary_detailed(tool: VendorTool) -> Option<ResolvedVendorBinary> {
    let probe = "--version";

    if let Some(override_path) = std::env::var_os(tool.env_override_key()) {
        let p = PathBuf::from(override_path);
        return (!p.as_os_str().is_empty()).then_some(ResolvedVendorBinary {
            path: p,
            source: VendorBinarySource::EnvOverride,
        });
    }

    if let Some(cache_dir) = cache_vendor_dir() {
        let cached = cache_dir.join(tool.binary_name());
        if cached.is_file() && is_executable_working(&cached, probe) {
            return Some(ResolvedVendorBinary {
                path: cached,
                source: VendorBinarySource::VendorCache,
            });
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let local_bin = PathBuf::from(home)
            .join(".local")
            .join("bin")
            .join(tool.binary_name());
        if local_bin.is_file() && is_executable_working(&local_bin, probe) {
            return Some(ResolvedVendorBinary {
                path: local_bin,
                source: VendorBinarySource::LocalBin,
            });
        }
    }

    let path_bin = PathBuf::from(tool.binary_name());
    if is_executable_working(&path_bin, probe) {
        return Some(ResolvedVendorBinary {
            path: path_bin,
            source: VendorBinarySource::SystemPath,
        });
    }

    None
}

pub fn resolve_vendor_binary(tool: VendorTool) -> Option<PathBuf> {
    resolve_vendor_binary_detailed(tool).map(|r| r.path)
}

pub fn third_party_licenses_text() -> &'static str {
    "Parseltongue v2.0.0 — Third-Party Licenses & Companion Attributions

1. Parseltongue
   License: MIT OR Apache-2.0

2. codebase-memory-mcp (pinned companion v0.12.1)
   Upstream: https://github.com/DeusData/codebase-memory-mcp
   Copyright (c) 2025 DeusData
   License: MIT License

3. rust-analyzer (pinned companion 2026-12-07)
   Upstream: https://github.com/rust-lang/rust-analyzer
   License: MIT OR Apache-2.0

4. DuckDB (bundled via duckdb-rs / libduckdb-sys)
   Upstream: https://github.com/duckdb/duckdb
   License: MIT License
"
}
