//! Cross-platform 1.37.5 symbol companion (`cargo xtask sym`).
//!
//! Reads the optional official Steam 1.37.5 Linux `eu4` binary (`depot 236854`)
//! directly from the user's Steam folder, aligns its functions and vtables
//! against the installed Windows 1.37.5 `eu4.exe`, and caches the derived index
//! under `%LOCALAPPDATA%\eu4-harmony-dev\symbols\`.
mod align;
pub mod cache;
pub mod elf;

use crate::Result;
use cache::{Confidence, SymbolStore};
use std::path::{Path, PathBuf};

/// Loads the aligned symbol store when both `eu4.exe` and the optional official
/// 1.37.5 Linux `eu4` binary are available locally; returns `Ok(None)` silently
/// when the optional Linux companion is not installed.
pub fn load_optional(dev_dir: &Path, game_dir: Option<&Path>) -> Option<SymbolStore> {
    let lin_path = cache::discover_linux_binary(dev_dir).ok()??;
    let dir = eu4_harmony_folders::game_dir(game_dir).ok()?;
    let win_path = dir.join("eu4.exe");
    if !win_path.is_file() {
        return None;
    }
    cache::load_or_build(dev_dir, &win_path, &lin_path, false).ok().map(|(store, _, _)| store)
}

/// Resolves one or more Linux target specifications (hex VAs or symbol names)
/// into Linux VAs for `cargo xtask decompile --linux`, loading the symbol cache
/// at most once across the entire batch.
pub fn resolve_linux_targets(dev_dir: &Path, game_dir: Option<&Path>, raws: &[String]) -> Result<Vec<u64>> {
    let mut store_opt: Option<SymbolStore> = None;
    let mut out = Vec::with_capacity(raws.len());
    for raw in raws {
        let trimmed = raw.trim();
        if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
            if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.push(u64::from_str_radix(hex, 16).map_err(|_| format!("invalid Linux VA {raw:?}"))?);
                continue;
            }
        }
        let store = match &store_opt {
            Some(s) => s,
            None => {
                let (loaded, _, _, _) = load_required(dev_dir, game_dir, false)?;
                store_opt.insert(loaded)
            }
        };
        out.push(resolve_linux_symbol_in_store(store, raw)?);
    }
    Ok(out)
}

fn resolve_linux_symbol_in_store(store: &SymbolStore, raw: &str) -> Result<u64> {
    let trimmed = raw.trim();
    // Exact mangled, full display signature, exact `Class::Method`, or free function first.
    let exact: Vec<&cache::LinuxSymbolEntry> = store
        .cache
        .linux_symbols
        .iter()
        .filter(|s| {
            s.mangled == trimmed
                || s.display_name.eq_ignore_ascii_case(trimmed)
                || (!s.class_name.is_empty() && format!("{}::{}", s.class_name, s.method_name).eq_ignore_ascii_case(trimmed))
                || (s.class_name.is_empty() && s.method_name.eq_ignore_ascii_case(trimmed))
        })
        .collect();
    let candidates = if !exact.is_empty() { exact } else { store.cache.linux_symbols.iter().filter(|s| s.method_name.eq_ignore_ascii_case(trimmed)).collect() };
    if candidates.len() == 1 {
        return Ok(candidates[0].va);
    }
    if candidates.len() > 1 {
        let mut msg = format!("multiple Linux symbols match {raw:?} (pass an exact 0xVA or mangled name):\n");
        for sym in candidates.iter().take(15) {
            msg.push_str(&format!("  {:#x}  {}  ({})\n", sym.va, sym.display_name, sym.mangled));
        }
        return Err(msg.trim_end().to_string());
    }
    Err(format!("no Linux 1.37.5 symbol matches {raw:?} (use `cargo xtask sym find {raw}` to search)"))
}

fn load_required(dev_dir: &Path, game_dir: Option<&Path>, force_rebuild: bool) -> Result<(SymbolStore, PathBuf, PathBuf, bool)> {
    let lin_path = cache::discover_linux_binary(dev_dir)?.ok_or_else(|| cache::missing_linux_binary_guide(dev_dir))?;
    let dir = eu4_harmony_folders::game_dir(game_dir)?;
    let win_path = dir.join("eu4.exe");
    if !win_path.is_file() {
        return Err(format!("cannot find {}", win_path.display()));
    }
    let (store, cache_path, rebuilt) = cache::load_or_build(dev_dir, &win_path, &lin_path, force_rebuild)?;
    Ok((store, lin_path, cache_path, rebuilt))
}

pub fn run(raw: &[String]) -> Result<()> {
    let Some((sub, rest)) = raw.split_first() else {
        return Err(usage());
    };
    let dev_dir = crate::dev_dir_path()?;
    let (game_dir, limit, win_only, args) = parse_common_flags(rest)?;

    match sub.as_str() {
        "status" => {
            if !args.is_empty() || win_only {
                return Err(format!("unexpected arguments to `sym status`\n{}", usage()));
            }
            cmd_status(&dev_dir, game_dir.as_deref())
        }
        "rebuild" => {
            if !args.is_empty() || win_only {
                return Err(format!("unexpected arguments to `sym rebuild`\n{}", usage()));
            }
            cmd_rebuild(&dev_dir, game_dir.as_deref())
        }
        "find" => cmd_find(&dev_dir, game_dir.as_deref(), &args, limit, win_only),
        "class" => cmd_class(&dev_dir, game_dir.as_deref(), &args, limit, win_only),
        "file" => cmd_file(&dev_dir, game_dir.as_deref(), &args, limit, win_only),
        "vtable" => {
            if win_only {
                return Err("--win-only is not valid for `sym vtable`".into());
            }
            cmd_vtable(&dev_dir, game_dir.as_deref(), &args, limit)
        }
        "getters" => {
            if win_only || args.len() > 1 {
                return Err(format!("invalid arguments to `sym getters`\n{}", usage()));
            }
            cmd_getters(&dev_dir, game_dir.as_deref(), &args, limit)
        }
        "win" => {
            if win_only {
                return Err("--win-only is not valid for `sym win`".into());
            }
            cmd_win(&dev_dir, game_dir.as_deref(), &args)
        }
        other => Err(format!("unknown sym subcommand {other:?}\n{}", usage())),
    }
}

fn usage() -> String {
    String::from(
        "usage:\n  \
         cargo xtask sym status [--game-dir <dir>]\n  \
         cargo xtask sym rebuild [--game-dir <dir>]\n  \
         cargo xtask sym find [--win-only] [--limit <n>] <terms...>\n  \
         cargo xtask sym class [--win-only] [--limit <n>] <ClassName>\n  \
         cargo xtask sym file [--win-only] [--limit <n>] <file-substring>\n  \
         cargo xtask sym vtable [--limit <n>] <ClassName | 0xWinRva>\n  \
         cargo xtask sym getters [--limit <n>] [ClassName]\n  \
         cargo xtask sym win <0xWinRva>...",
    )
}

fn parse_common_flags(raw: &[String]) -> Result<(Option<PathBuf>, usize, bool, Vec<String>)> {
    let mut game_dir = None;
    let mut limit = 60usize;
    let mut win_only = false;
    let mut pos = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--game-dir" => {
                let val = raw.get(i + 1).ok_or("--game-dir needs a folder path")?;
                game_dir = Some(PathBuf::from(val));
                i += 2;
            }
            "--limit" => {
                let val = raw.get(i + 1).ok_or("--limit needs a number")?;
                limit = val.parse().map_err(|_| format!("invalid --limit {val:?}"))?;
                i += 2;
            }
            "--win-only" => {
                win_only = true;
                i += 1;
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            arg => {
                pos.push(arg.to_string());
                i += 1;
            }
        }
    }
    Ok((game_dir, limit, win_only, pos))
}

fn cmd_status(dev_dir: &Path, game_dir: Option<&Path>) -> Result<()> {
    let Some(lin_path) = cache::discover_linux_binary(dev_dir)? else {
        println!("{}", cache::missing_linux_binary_guide(dev_dir));
        return Ok(());
    };
    let (store, _, cache_path, rebuilt) = load_required(dev_dir, game_dir, false)?;
    print_summary(&lin_path, &cache_path, &store, rebuilt);
    Ok(())
}

fn cmd_rebuild(dev_dir: &Path, game_dir: Option<&Path>) -> Result<()> {
    let (store, lin_path, cache_path, _) = load_required(dev_dir, game_dir, true)?;
    print_summary(&lin_path, &cache_path, &store, true);
    Ok(())
}

fn print_summary(lin_path: &Path, cache_path: &Path, store: &SymbolStore, rebuilt: bool) {
    let c = &store.cache;
    let high = c.aligned.iter().filter(|a| a.confidence == Confidence::High).count();
    let med = c.aligned.len() - high;
    let sha_status = if c.linux_sha256 == cache::EXPECTED_LINUX_SHA256 {
        "matches official 1.37.5 manifest 3592972945336766005"
    } else {
        "differs from expected 1.37.5 manifest 3592972945336766005"
    };
    println!("linux binary: {}", lin_path.display());
    println!("linux sha256: {} ({sha_status})", &c.linux_sha256[..16.min(c.linux_sha256.len())]);
    println!("win   sha256: {}", &c.win_sha256[..16.min(c.win_sha256.len())]);
    println!("cache:        {} ({})", cache_path.display(), if rebuilt { "rebuilt" } else { "cached" });
    println!("linux funcs:  {}", c.linux_symbols.len());
    println!("win   funcs:  {}", c.win_func_count);
    println!("aligned:      {} ({high} high, {med} med)", c.aligned.len());
    println!("vtables:      {}", c.vtables.len());
    println!("getters:      {}", c.getters.len());
}

fn cmd_find(dev_dir: &Path, game_dir: Option<&Path>, terms: &[String], limit: usize, win_only: bool) -> Result<()> {
    if terms.is_empty() {
        return Err("sym find needs one or more search terms".into());
    }
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    let needles: Vec<String> = terms.iter().map(|t| t.to_ascii_lowercase()).collect();
    let mut hits: Vec<usize> = store
        .cache
        .linux_symbols
        .iter()
        .enumerate()
        .filter(|(idx, sym)| {
            if win_only && store.win_for_linux(*idx).is_none() {
                return false;
            }
            let hay = format!("{} {} {}", sym.display_name, sym.src_file, sym.mangled).to_ascii_lowercase();
            needles.iter().all(|n| hay.contains(n))
        })
        .map(|(idx, _)| idx)
        .collect();
    // Prefer aligned high-confidence hits first, then larger functions.
    hits.sort_by(|&a, &b| {
        let wa = store.win_for_linux(a);
        let wb = store.win_for_linux(b);
        wb.map(|w| w.confidence).cmp(&wa.map(|w| w.confidence)).then_with(|| store.cache.linux_symbols[b].size.cmp(&store.cache.linux_symbols[a].size))
    });
    print_symbol_hits(&store, &hits, limit);
    Ok(())
}

fn cmd_class(dev_dir: &Path, game_dir: Option<&Path>, args: &[String], limit: usize, win_only: bool) -> Result<()> {
    let [class_query] = args else { return Err("sym class needs one class name".into()) };
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    let q = class_query.to_ascii_lowercase();
    let mut hits: Vec<usize> = store
        .cache
        .linux_symbols
        .iter()
        .enumerate()
        .filter(|(idx, sym)| {
            if win_only && store.win_for_linux(*idx).is_none() {
                return false;
            }
            sym.class_name.eq_ignore_ascii_case(class_query) || sym.class_name.to_ascii_lowercase().ends_with(&format!("::{q}"))
        })
        .map(|(idx, _)| idx)
        .collect();
    hits.sort_by(|&a, &b| {
        let wa = store.win_for_linux(a);
        let wb = store.win_for_linux(b);
        wb.map(|w| w.confidence).cmp(&wa.map(|w| w.confidence)).then_with(|| store.cache.linux_symbols[b].size.cmp(&store.cache.linux_symbols[a].size))
    });
    print_symbol_hits(&store, &hits, limit);
    Ok(())
}

fn cmd_file(dev_dir: &Path, game_dir: Option<&Path>, args: &[String], limit: usize, win_only: bool) -> Result<()> {
    let [file_query] = args else { return Err("sym file needs one source-file substring".into()) };
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    let q = file_query.to_ascii_lowercase();
    let mut hits: Vec<usize> = store
        .cache
        .linux_symbols
        .iter()
        .enumerate()
        .filter(|(idx, sym)| {
            if win_only && store.win_for_linux(*idx).is_none() {
                return false;
            }
            sym.src_file.to_ascii_lowercase().contains(&q)
        })
        .map(|(idx, _)| idx)
        .collect();
    hits.sort_by(|&a, &b| store.cache.linux_symbols[b].size.cmp(&store.cache.linux_symbols[a].size));
    print_symbol_hits(&store, &hits, limit);
    Ok(())
}

fn cmd_vtable(dev_dir: &Path, game_dir: Option<&Path>, args: &[String], limit: usize) -> Result<()> {
    let [query] = args else { return Err("sym vtable needs a class name or 0xWinVtableRva".into()) };
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    let rva_opt = if let Some(hex) = query.strip_prefix("0x").or_else(|| query.strip_prefix("0X")) {
        Some(u64::from_str_radix(hex, 16).map_err(|_| format!("invalid vtable RVA {query:?}"))?)
    } else {
        None
    };
    let q = query.to_ascii_lowercase();
    let matched: Vec<&cache::AlignedVtable> =
        store.cache.vtables.iter().filter(|vt| rva_opt.map_or_else(|| vt.class_name.to_ascii_lowercase().contains(&q), |r| vt.win_vtable_rva == r)).collect();
    if matched.is_empty() {
        println!("no aligned vtable matches {query:?}");
        return Ok(());
    }
    for vt in matched.iter().take(limit.min(10)) {
        println!(
            "=== vtable {} (win {:#x}, lin {:#x}, {} slots, {} anchor votes) ===",
            vt.class_name,
            vt.win_vtable_rva,
            vt.linux_vtable_va,
            vt.slots.len(),
            vt.votes
        );
        for (slot, &(wrva, lidx)) in vt.slots.iter().enumerate() {
            let display = store.cache.linux_symbols.get(lidx).map_or("<out-of-range>", |s| s.display_name.as_str());
            println!("  +{:#04x} [{:2}]  win {:#09x}  {display}", slot * 8, slot, wrva);
        }
    }
    if matched.len() > limit.min(10) {
        println!("  ... {} more vtables", matched.len() - limit.min(10));
    }
    Ok(())
}

fn cmd_getters(dev_dir: &Path, game_dir: Option<&Path>, args: &[String], limit: usize) -> Result<()> {
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    let filter = args.first().map(|s| s.to_ascii_lowercase());
    let hits: Vec<&cache::GetterOffset> =
        store.cache.getters.iter().filter(|g| filter.as_ref().is_none_or(|f| g.class_name.to_ascii_lowercase().contains(f))).collect();
    println!("{} candidate Windows MSVC getter offset(s):", hits.len());
    for g in hits.iter().take(limit) {
        println!("  {:<28} +{:#06x}  {:<7}  {}()  @ {:#09x} [{}]", g.class_name, g.offset, g.kind, g.method_name, g.win_rva, g.confidence.label());
    }
    if hits.len() > limit {
        println!("  ... {} more (pass --limit <n> or a class filter)", hits.len() - limit);
    }
    Ok(())
}

fn cmd_win(dev_dir: &Path, game_dir: Option<&Path>, args: &[String]) -> Result<()> {
    if args.is_empty() {
        return Err("sym win needs one or more Windows RVAs".into());
    }
    let (store, _, _, _) = load_required(dev_dir, game_dir, false)?;
    for raw in args {
        let hex = raw.trim().strip_prefix("0x").or_else(|| raw.trim().strip_prefix("0X")).unwrap_or(raw.trim());
        let rva = u64::from_str_radix(hex, 16).map_err(|_| format!("invalid RVA {raw:?}"))?;
        match store.lookup_win(rva) {
            Some((aligned, sym)) => {
                let file = if sym.src_file.is_empty() { String::new() } else { format!(" [{}]", sym.src_file) };
                println!("{rva:#x}: {} (lin {:#x}, {}, {}){file}", sym.display_name, sym.va, aligned.confidence.label(), aligned.source);
            }
            None => println!("{rva:#x}: no aligned Linux symbol"),
        }
    }
    Ok(())
}

fn print_symbol_hits(store: &SymbolStore, hits: &[usize], limit: usize) {
    println!("{} matching Linux 1.37.5 symbol(s):", hits.len());
    for &idx in hits.iter().take(limit) {
        let sym = &store.cache.linux_symbols[idx];
        let win_col = match store.win_for_linux(idx) {
            Some(a) => format!("win {:#09x} [{:<4} {}]", a.win_rva, a.confidence.label(), a.source),
            None => String::from("win -"),
        };
        let file = if sym.src_file.is_empty() { String::new() } else { format!("  [{}]", sym.src_file) };
        println!("  lin {:#09x} ({:5} B)  {:<32}  {}{file}", sym.va, sym.size, win_col, sym.display_name);
    }
    if hits.len() > limit {
        println!("  ... {} more (pass --limit <n> or narrow your query)", hits.len() - limit);
    }
}
