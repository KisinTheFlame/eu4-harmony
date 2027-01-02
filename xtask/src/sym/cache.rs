//! Local compressed cache and Steam depot discovery for the optional official
//! 1.37.5 Linux `eu4` symbol companion.
use crate::decompile::config::{self as ghidra_cfg, NamedMutex};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Current on-disk cache schema version.
pub const CACHE_VERSION: u32 = 1;
/// Official Steam 1.37.5 Linux `eu4` depot manifest (`depot 236854`).
pub const EXPECTED_LINUX_MANIFEST: &str = "3592972945336766005";
/// SHA-256 of the official Steam 1.37.5 Linux `eu4` binary from `depot 236854`.
pub const EXPECTED_LINUX_SHA256: &str = "af115d3b0e54a05eca0198ed569db90ca225728afda03b5ac4ded251520a7ce3";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Medium,
    High,
}

impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "med",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinuxSymbolEntry {
    pub va: u64,
    pub size: u64,
    pub mangled: String,
    pub class_name: String,
    pub method_name: String,
    pub display_name: String,
    pub src_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignedFunc {
    pub win_rva: u64,
    pub win_size: u64,
    pub linux_idx: usize,
    pub confidence: Confidence,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignedVtable {
    pub win_vtable_rva: u64,
    pub linux_vtable_va: u64,
    pub class_name: String,
    pub votes: usize,
    /// `(win_func_rva, linux_symbol_idx)` in MSVC slot order.
    pub slots: Vec<(u64, usize)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetterOffset {
    pub class_name: String,
    pub method_name: String,
    pub offset: u32,
    pub kind: String,
    pub win_rva: u64,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentCache {
    pub version: u32,
    pub win_sha256: String,
    pub linux_sha256: String,
    pub win_func_count: usize,
    pub linux_symbols: Vec<LinuxSymbolEntry>,
    pub aligned: Vec<AlignedFunc>,
    pub vtables: Vec<AlignedVtable>,
    pub getters: Vec<GetterOffset>,
}

/// In-memory indexed view of [`AlignmentCache`] for O(1) RVA and symbol queries.
pub struct SymbolStore {
    pub cache: AlignmentCache,
    pub by_win_rva: HashMap<u64, usize>,
    pub by_linux_idx: HashMap<usize, usize>,
}

impl SymbolStore {
    pub fn from_cache(cache: AlignmentCache) -> Self {
        let mut by_win_rva = HashMap::with_capacity(cache.aligned.len());
        let mut by_linux_idx = HashMap::with_capacity(cache.aligned.len());
        for (i, entry) in cache.aligned.iter().enumerate() {
            by_win_rva.insert(entry.win_rva, i);
            by_linux_idx.insert(entry.linux_idx, i);
        }
        Self { cache, by_win_rva, by_linux_idx }
    }

    /// Looks up a Windows `eu4.exe` function RVA in the aligned map.
    pub fn lookup_win(&self, rva: u64) -> Option<(&AlignedFunc, &LinuxSymbolEntry)> {
        let &idx = self.by_win_rva.get(&rva)?;
        let aligned = self.cache.aligned.get(idx)?;
        let sym = self.cache.linux_symbols.get(aligned.linux_idx)?;
        Some((aligned, sym))
    }

    /// Looks up the aligned Windows entry for a Linux symbol index.
    pub fn win_for_linux(&self, linux_idx: usize) -> Option<&AlignedFunc> {
        let &idx = self.by_linux_idx.get(&linux_idx)?;
        self.cache.aligned.get(idx)
    }

    /// Short display label suitable for inline annotations in `decompile`.
    pub fn short_label(&self, rva: u64, min_confidence: Confidence) -> Option<String> {
        let (aligned, sym) = self.lookup_win(rva)?;
        if aligned.confidence < min_confidence {
            return None;
        }
        if !sym.class_name.is_empty() {
            Some(format!("{}::{}", sym.class_name, sym.method_name))
        } else {
            Some(sym.method_name.clone())
        }
    }
}

/// Resolves the optional official 1.37.5 Linux `eu4` binary path:
/// 1. `EU4_LINUX_BINARY` environment variable
/// 2. `linux_binary` in `%LOCALAPPDATA%\eu4-harmony-dev\ghidra.toml`
/// 3. `<steam_library>\steamapps\content\app_236850\depot_236854\eu4`
pub fn discover_linux_binary(dev_dir: &Path) -> Option<PathBuf> {
    if let Ok(env) = std::env::var("EU4_LINUX_BINARY") {
        let trimmed = env.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let cfg_path = ghidra_cfg::config_path(dev_dir);
    if let Ok(cfg) = ghidra_cfg::load_ghidra_toml(&cfg_path) {
        if let Some(p) = cfg.linux_binary {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for lib in eu4_harmony_folders::steam_libraries() {
        let candidate = lib.join("steamapps").join("content").join("app_236850").join("depot_236854").join("eu4");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Human-readable setup guide printed when a user explicitly invokes `sym` or
/// `decompile --linux` without the optional Linux 1.37.5 depot installed.
pub fn missing_linux_binary_guide(dev_dir: &Path) -> String {
    let cfg_path = ghidra_cfg::config_path(dev_dir);
    format!(
        "Optional official 1.37.5 Linux `eu4` symbol companion not found.\n\
         To enable cross-platform 1.37.5 symbols using your Steam copy of EU4:\n\
         1. Open the Steam console by visiting `steam://open/console` in your browser.\n\
         2. Run:\n\
            download_depot 236850 236854 {EXPECTED_LINUX_MANIFEST}\n\
         3. Re-run `cargo xtask sym status` (Steam's `steamapps\\content\\app_236850\\depot_236854\\eu4` is detected automatically).\n\
         Or point to a custom path via `EU4_LINUX_BINARY` or `linux_binary = \"...\"` in {}.",
        cfg_path.display()
    )
}

pub fn cache_path(dev_dir: &Path, win_sha256: &str, lin_sha256: &str) -> PathBuf {
    let w = &win_sha256[..16.min(win_sha256.len())];
    let l = &lin_sha256[..16.min(lin_sha256.len())];
    dev_dir.join("symbols").join(format!("align-v{CACHE_VERSION}-{w}-{l}.json.z"))
}

pub fn load_or_build(dev_dir: &Path, win_path: &Path, lin_path: &Path, force_rebuild: bool) -> Result<(SymbolStore, PathBuf, bool)> {
    let win_sha = ghidra_cfg::resolve_cached_sha256(dev_dir, win_path)?;
    let lin_sha = ghidra_cfg::resolve_cached_sha256(dev_dir, lin_path)?;
    let path = cache_path(dev_dir, &win_sha, &lin_sha);

    if !force_rebuild && path.is_file() {
        if let Ok(cache) = read_compressed_cache(&path) {
            if cache.version == CACHE_VERSION && cache.win_sha256 == win_sha && cache.linux_sha256 == lin_sha {
                return Ok((SymbolStore::from_cache(cache), path, false));
            }
        }
    }

    let _guard = NamedMutex::lock("Local\\eu4-harmony-dev-sym-cache")?;
    if !force_rebuild && path.is_file() {
        if let Ok(cache) = read_compressed_cache(&path) {
            if cache.version == CACHE_VERSION && cache.win_sha256 == win_sha && cache.linux_sha256 == lin_sha {
                return Ok((SymbolStore::from_cache(cache), path, false));
            }
        }
    }

    let cache = super::align::build_alignment(win_path, &win_sha, lin_path, &lin_sha)?;
    write_compressed_cache(&path, &cache)?;
    Ok((SymbolStore::from_cache(cache), path, true))
}

fn read_compressed_cache(path: &Path) -> Result<AlignmentCache> {
    let compressed = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let json = miniz_oxide::inflate::decompress_to_vec(&compressed).map_err(|e| format!("cannot decompress {}: {e:?}", path.display()))?;
    serde_json::from_slice(&json).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

fn write_compressed_cache(path: &Path, cache: &AlignmentCache) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_vec(cache).map_err(|e| format!("cannot serialize symbol cache: {e}"))?;
    let compressed = miniz_oxide::deflate::compress_to_vec(&json, 4);
    let tmp = path.with_file_name(format!("align.{}.tmp", std::process::id()));
    if let Err(e) = fs::write(&tmp, compressed) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot move {} to {}: {e}", tmp.display(), path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_cache_round_trips() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("eu4h-sym-cache-{stamp}"));
        let path = dir.join("test.json.z");
        let cache = AlignmentCache {
            version: CACHE_VERSION,
            win_sha256: "win123".into(),
            linux_sha256: "lin456".into(),
            win_func_count: 100,
            linux_symbols: vec![LinuxSymbolEntry {
                va: 0x1018774,
                size: 286,
                mangled: "_ZNK8CCountry19GetMaximumBankLoansEv".into(),
                class_name: "CCountry".into(),
                method_name: "GetMaximumBankLoans".into(),
                display_name: "CCountry::GetMaximumBankLoans() const".into(),
                src_file: "country.cpp".into(),
            }],
            aligned: vec![AlignedFunc { win_rva: 0x1a2280, win_size: 256, linux_idx: 0, confidence: Confidence::High, source: "ustr".into() }],
            vtables: Vec::new(),
            getters: Vec::new(),
        };
        write_compressed_cache(&path, &cache).unwrap();
        let loaded = read_compressed_cache(&path).unwrap();
        assert_eq!(loaded.win_sha256, "win123");
        assert_eq!(loaded.aligned.len(), 1);
        let store = SymbolStore::from_cache(loaded);
        assert_eq!(store.short_label(0x1a2280, Confidence::High).as_deref(), Some("CCountry::GetMaximumBankLoans"));
        let _ = fs::remove_dir_all(&dir);
    }
}
