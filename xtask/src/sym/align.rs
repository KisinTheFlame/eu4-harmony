//! Cross-platform alignment between the official Windows 1.37.5 `eu4.exe` PE
//! and the official Steam Linux 1.37.5 `eu4` ELF binary.
use super::cache::{AlignedFunc, AlignedVtable, AlignmentCache, Confidence, GetterOffset, LinuxSymbolEntry};
use super::elf::ElfImage;
use crate::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

const MIN_STR_LEN: usize = 6;
const MAX_STR_LEN: usize = 200;

/// Runs full multi-pass alignment between Windows `eu4.exe` and Linux `eu4`.
pub fn build_alignment(win_path: &Path, win_sha256: &str, lin_path: &Path, lin_sha256: &str) -> Result<AlignmentCache> {
    let lin_bytes = std::fs::read(lin_path).map_err(|e| format!("cannot read {}: {e}", lin_path.display()))?;
    let lin = ElfImage::parse(&lin_bytes, lin_path)?;

    let win_bytes = std::fs::read(win_path).map_err(|e| format!("cannot read {}: {e}", win_path.display()))?;
    let win = WinImage::parse(&win_bytes, win_path)?;

    // Collect string references on both binaries.
    let (lin_unique_str, lin_func_strs) = collect_linux_strings(&lin);
    let (win_unique_str, win_func_strs) = collect_windows_strings(&win);

    // Maps win_idx -> (lin_idx, confidence, source_label)
    let mut win_to_lin: HashMap<usize, (usize, Confidence, String)> = HashMap::new();
    let mut lin_to_win: HashMap<usize, usize> = HashMap::new();

    // Pass 1a: unique ASCII string 1:1 anchor (conflict-free & deterministic).
    let mut w_cands: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut l_cands: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (s, &widx) in &win_unique_str {
        if let Some(&lidx) = lin_unique_str.get(s) {
            w_cands.entry(widx).or_default().insert(lidx);
            l_cands.entry(lidx).or_default().insert(widx);
        }
    }
    for (widx, lset) in w_cands {
        if lset.len() == 1 {
            let lidx = *lset.iter().next().unwrap();
            if l_cands.get(&lidx).is_some_and(|wset| wset.len() == 1) {
                win_to_lin.insert(widx, (lidx, Confidence::High, String::from("ustr")));
                lin_to_win.insert(lidx, widx);
            }
        }
    }

    // Pass 1b: exact multi-string set fingerprint (>= 2 strings unique to 1 func on each side).
    let mut w_sig: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
    for (&widx, set) in &win_func_strs {
        if !win_to_lin.contains_key(&widx) && set.len() >= 2 {
            w_sig.entry(set.iter().cloned().collect()).or_default().push(widx);
        }
    }
    let mut l_sig: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
    for (&lidx, set) in &lin_func_strs {
        if !lin_to_win.contains_key(&lidx) && set.len() >= 2 {
            l_sig.entry(set.iter().cloned().collect()).or_default().push(lidx);
        }
    }
    for (sig, wlist) in w_sig {
        if wlist.len() == 1 {
            if let Some(llist) = l_sig.get(&sig) {
                if llist.len() == 1 {
                    let (widx, lidx) = (wlist[0], llist[0]);
                    if !win_to_lin.contains_key(&widx) && !lin_to_win.contains_key(&lidx) {
                        win_to_lin.insert(widx, (lidx, Confidence::High, String::from("strset")));
                        lin_to_win.insert(lidx, widx);
                    }
                }
            }
        }
    }

    // Build reverse function -> (vtable_idx, slot_idx) indices and slot sharing counts.
    let mut win_fn_to_vts: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    let mut win_slot_freq: HashMap<usize, usize> = HashMap::new();
    for (vi, vt) in win.vtables.iter().enumerate() {
        for (si, &widx) in vt.slots.iter().enumerate() {
            win_fn_to_vts.entry(widx).or_default().push((vi, si));
            *win_slot_freq.entry(widx).or_insert(0) += 1;
        }
    }
    let mut lin_fn_to_vts: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (vi, vt) in lin.vtables.iter().enumerate() {
        for (si, &lidx) in vt.norm_slots.iter().enumerate() {
            lin_fn_to_vts.entry(lidx).or_default().push((vi, si));
        }
    }

    // Pass 2: Iterative vtable slot anchor unlocking with conflict rejection and
    // strict mutual unique-winner filtering (prevents base-class slot ties and
    // weak 1-vote misalignments).
    let mut matched_vtables: Vec<(usize, usize, usize)> = Vec::new();
    let mut used_wvt: HashSet<usize> = HashSet::new();
    let mut used_lvt: HashSet<usize> = HashSet::new();
    const MAX_ICF_SLOT_FREQ: usize = 16;
    for _round in 0..3 {
        let mut vt_votes: HashMap<(usize, usize), usize> = HashMap::new();
        for (&widx, &(lidx, conf, _)) in &win_to_lin {
            if conf != Confidence::High {
                continue;
            }
            let (Some(wvts), Some(lvts)) = (win_fn_to_vts.get(&widx), lin_fn_to_vts.get(&lidx)) else { continue };
            for &(wvi, wsi) in wvts {
                if used_wvt.contains(&wvi) {
                    continue;
                }
                let wlen = win.vtables[wvi].slots.len();
                for &(lvi, lsi) in lvts {
                    if used_lvt.contains(&lvi) {
                        continue;
                    }
                    if wlen == lin.vtables[lvi].norm_slots.len() && wsi == lsi {
                        *vt_votes.entry((wvi, lvi)).or_insert(0) += 1;
                    }
                }
            }
        }

        // Discard any (wvi, lvi) pair with conflicting High slot anchors.
        let mut by_w: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        let mut by_l: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for ((wvi, lvi), votes) in vt_votes {
            if votes < 2 {
                continue;
            }
            let has_conflict = win.vtables[wvi].slots.iter().zip(&lin.vtables[lvi].norm_slots).any(|(&ws, &ls)| {
                let w_conflict = win_to_lin.get(&ws).is_some_and(|&(mapped_l, c, _)| c == Confidence::High && mapped_l != ls);
                let l_conflict =
                    lin_to_win.get(&ls).is_some_and(|&mapped_w| mapped_w != ws && win_to_lin.get(&mapped_w).is_some_and(|&(_, c, _)| c == Confidence::High));
                w_conflict || l_conflict
            });
            if has_conflict {
                continue;
            }
            by_w.entry(wvi).or_default().push((lvi, votes));
            by_l.entry(lvi).or_default().push((wvi, votes));
        }

        let unique_top = |list: &mut Vec<(usize, usize)>| -> Option<(usize, usize)> {
            list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            match list.as_slice() {
                [(best, score)] => Some((*best, *score)),
                [(best, score), (_, second), ..] if *score > *second => Some((*best, *score)),
                _ => None,
            }
        };

        let mut best_for_w: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for (wvi, mut list) in by_w {
            if let Some(top) = unique_top(&mut list) {
                best_for_w.insert(wvi, top);
            }
        }
        let mut best_for_l: HashMap<usize, usize> = HashMap::new();
        for (lvi, mut list) in by_l {
            if let Some((best_w, _)) = unique_top(&mut list) {
                best_for_l.insert(lvi, best_w);
            }
        }

        let mut added_vt = 0usize;
        for (wvi, (lvi, votes)) in best_for_w {
            if used_wvt.contains(&wvi) || used_lvt.contains(&lvi) {
                continue;
            }
            if best_for_l.get(&lvi) != Some(&wvi) {
                continue;
            }
            used_wvt.insert(wvi);
            used_lvt.insert(lvi);
            matched_vtables.push((wvi, lvi, votes));
            added_vt += 1;
            let src = format!("vtable(v={votes})");
            for (&wslot, &lslot) in win.vtables[wvi].slots.iter().zip(&lin.vtables[lvi].norm_slots) {
                if win_slot_freq.get(&wslot).copied().unwrap_or(0) > MAX_ICF_SLOT_FREQ {
                    continue;
                }
                if !win_to_lin.contains_key(&wslot) && !lin_to_win.contains_key(&lslot) {
                    win_to_lin.insert(wslot, (lslot, Confidence::High, src.clone()));
                    lin_to_win.insert(lslot, wslot);
                }
            }
        }
        if added_vt == 0 {
            break;
        }
    }

    // Pass 3: Constructor vtable-write anchor.
    // If exactly one unmatched Windows function writes a matched vtable RVA via RIP-relative LEA,
    // and Linux has a unique constructor (`is_ctor && class_name == vtable.class_name`) referencing
    // that vtable, pair them.
    let win_vt_writers = collect_win_vtable_writers(&win);
    let lin_vt_writers = collect_lin_vtable_writers(&lin);
    for &(wvi, lvi, _) in &matched_vtables {
        let wwriters: Vec<usize> = win_vt_writers.get(&win.vtables[wvi].rva).into_iter().flatten().copied().filter(|w| !win_to_lin.contains_key(w)).collect();
        let lwriters: Vec<usize> = lin_vt_writers
            .get(&lin.vtables[lvi].va)
            .into_iter()
            .flatten()
            .copied()
            .filter(|l| {
                !lin_to_win.contains_key(l) && {
                    let f = &lin.functions[*l];
                    f.is_ctor && f.class_name == lin.vtables[lvi].class_name
                }
            })
            .collect();
        if wwriters.len() == 1 && lwriters.len() == 1 {
            let (widx, lidx) = (wwriters[0], lwriters[0]);
            win_to_lin.insert(widx, (lidx, Confidence::High, String::from("ctor_vt")));
            lin_to_win.insert(lidx, widx);
        }
    }

    // Pass 4: Conservative direct callgraph propagation driven by High anchors,
    // with size-ratio checks and mutual uniqueness filtering.
    let (w_callees, w_callers) = build_win_callgraph(&win);
    let (l_callees, l_callers) = build_lin_callgraph(&lin);
    for round in 1..=5 {
        let mut high_votes: HashMap<(usize, usize), usize> = HashMap::new();
        let mut total_votes: HashMap<(usize, usize), usize> = HashMap::new();
        for (&widx, &(lidx, conf, _)) in &win_to_lin {
            let is_high = conf == Confidence::High;
            let wu: Vec<usize> = w_callees[widx].iter().copied().filter(|c| !win_to_lin.contains_key(c)).collect();
            let lu: Vec<usize> = l_callees[lidx].iter().copied().filter(|c| !lin_to_win.contains_key(c)).collect();
            if wu.len() == 1 && lu.len() == 1 && size_compatible(win.funcs[wu[0]].size(), lin.functions[lu[0]].size) {
                *total_votes.entry((wu[0], lu[0])).or_insert(0) += 2;
                if is_high {
                    *high_votes.entry((wu[0], lu[0])).or_insert(0) += 2;
                }
            }
            let wcu: Vec<usize> = w_callers[widx].iter().copied().filter(|c| !win_to_lin.contains_key(c)).collect();
            let lcu: Vec<usize> = l_callers[lidx].iter().copied().filter(|c| !lin_to_win.contains_key(c)).collect();
            if wcu.len() == 1 && lcu.len() == 1 && size_compatible(win.funcs[wcu[0]].size(), lin.functions[lcu[0]].size) {
                *total_votes.entry((wcu[0], lcu[0])).or_insert(0) += 2;
                if is_high {
                    *high_votes.entry((wcu[0], lcu[0])).or_insert(0) += 2;
                }
            }
        }
        let mut nbr_w_to_l: HashMap<usize, HashMap<usize, usize>> = HashMap::new();
        let mut nbr_l_to_w: HashMap<usize, HashMap<usize, usize>> = HashMap::new();
        for (&widx, &(lidx, conf, _)) in &win_to_lin {
            if conf != Confidence::High {
                continue;
            }
            let wu: Vec<usize> = w_callees[widx].iter().copied().filter(|c| !win_to_lin.contains_key(c)).collect();
            let lu: Vec<usize> = l_callees[lidx].iter().copied().filter(|c| !lin_to_win.contains_key(c)).collect();
            if wu.len() > 1 && wu.len() <= 8 && lu.len() > 1 && lu.len() <= 8 {
                for &wc in &wu {
                    for &lc in &lu {
                        if size_compatible(win.funcs[wc].size(), lin.functions[lc].size) {
                            *nbr_w_to_l.entry(wc).or_default().entry(lc).or_insert(0) += 1;
                            *nbr_l_to_w.entry(lc).or_default().entry(wc).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        let best_clear = |map: &HashMap<usize, usize>| -> Option<(usize, usize)> {
            let mut top: Vec<(usize, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
            top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let ok = (top.len() == 1 && top[0].1 >= 3) || (top.len() >= 2 && top[0].1 >= 4 && top[0].1 >= top[1].1 * 2);
            ok.then(|| top[0])
        };
        for (wc, lmap) in &nbr_w_to_l {
            if let Some((lc, sc)) = best_clear(lmap) {
                if nbr_l_to_w.get(&lc).and_then(best_clear).is_some_and(|(back_w, _)| back_w == *wc) {
                    *total_votes.entry((*wc, lc)).or_insert(0) += sc;
                    *high_votes.entry((*wc, lc)).or_insert(0) += sc;
                }
            }
        }

        let mut ranked: Vec<((usize, usize), usize)> = total_votes.into_iter().filter(|&(_, sc)| sc >= 3).collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut added = 0usize;
        for ((wc, lc), sc) in ranked {
            if win_to_lin.contains_key(&wc) || lin_to_win.contains_key(&lc) {
                continue;
            }
            let hsc = high_votes.get(&(wc, lc)).copied().unwrap_or(0);
            let conf = if hsc >= 6 { Confidence::High } else { Confidence::Medium };
            win_to_lin.insert(wc, (lc, conf, format!("cg_r{round}(v={sc})")));
            lin_to_win.insert(lc, wc);
            added += 1;
        }
        if added == 0 {
            break;
        }
    }

    // Pass 5: Extract exact Windows MSVC field offsets from matched short getters (`Get*`/`Is*`/`Has*`).
    let mut getters: Vec<GetterOffset> = Vec::new();
    for (&widx, &(lidx, conf, _)) in &win_to_lin {
        let lf = &lin.functions[lidx];
        if lf.class_name.is_empty() || !(lf.method_name.starts_with("Get") || lf.method_name.starts_with("Is") || lf.method_name.starts_with("Has")) {
            continue;
        }
        let wrva = win.funcs[widx].begin_rva;
        if let Some(code) = win.text_slice_up_to(wrva, 16) {
            if let Some((offset, kind)) = decode_short_msvc_getter(code) {
                getters.push(GetterOffset {
                    class_name: lf.class_name.clone(),
                    method_name: lf.method_name.clone(),
                    offset,
                    kind: kind.to_string(),
                    win_rva: wrva,
                    confidence: conf,
                });
            }
        }
    }
    getters.sort_by(|a, b| a.class_name.cmp(&b.class_name).then_with(|| a.offset.cmp(&b.offset)).then_with(|| a.method_name.cmp(&b.method_name)));

    // Assemble compact serializable cache.
    let mut aligned: Vec<AlignedFunc> = win_to_lin
        .iter()
        .map(|(&widx, &(lidx, conf, ref src))| AlignedFunc {
            win_rva: win.funcs[widx].begin_rva,
            win_size: win.funcs[widx].size(),
            linux_idx: lidx,
            confidence: conf,
            source: src.clone(),
        })
        .collect();
    aligned.sort_by_key(|a| a.win_rva);

    let mut vtables: Vec<AlignedVtable> = matched_vtables
        .into_iter()
        .map(|(wvi, lvi, votes)| AlignedVtable {
            win_vtable_rva: win.vtables[wvi].rva,
            linux_vtable_va: lin.vtables[lvi].va,
            class_name: lin.vtables[lvi].class_name.clone(),
            votes,
            slots: win.vtables[wvi].slots.iter().zip(&lin.vtables[lvi].norm_slots).map(|(&wslot, &lslot)| (win.funcs[wslot].begin_rva, lslot)).collect(),
        })
        .collect();
    vtables.sort_by(|a, b| a.class_name.cmp(&b.class_name).then_with(|| a.win_vtable_rva.cmp(&b.win_vtable_rva)));

    let linux_symbols: Vec<LinuxSymbolEntry> = lin
        .functions
        .into_iter()
        .map(|f| LinuxSymbolEntry {
            va: f.va,
            size: f.size,
            mangled: f.mangled,
            class_name: f.class_name,
            method_name: f.method_name,
            display_name: f.display_name,
            src_file: f.src_file,
        })
        .collect();

    Ok(AlignmentCache {
        version: super::cache::CACHE_VERSION,
        win_sha256: win_sha256.to_string(),
        linux_sha256: lin_sha256.to_string(),
        win_func_count: win.funcs.len(),
        linux_symbols,
        aligned,
        vtables,
        getters,
    })
}

fn size_compatible(win_size: u64, lin_size: u64) -> bool {
    if win_size == 0 || lin_size == 0 {
        return true;
    }
    let lo = win_size.min(lin_size);
    let hi = win_size.max(lin_size);
    // Allow generous compiler divergence on tiny functions; tighter ratio on larger ones.
    if hi <= 64 {
        true
    } else {
        hi <= lo.saturating_mul(4)
    }
}

/// Decodes common 2-instruction x64 MSVC member getter sequences (`[rcx + off]; ret`),
/// rejecting signed negative displacements.
pub fn decode_short_msvc_getter(code: &[u8]) -> Option<(u32, &'static str)> {
    let pos_i32 = |b: [u8; 4]| u32::try_from(i32::from_le_bytes(b)).ok();
    let pos_i8 = |b: u8| u32::try_from(b as i8).ok();
    if code.len() >= 8 {
        if code[0..3] == [0x48, 0x8b, 0x81] && code[7] == 0xc3 {
            return Some((pos_i32([code[3], code[4], code[5], code[6]])?, "u64/ptr"));
        }
        if code[0..3] == [0x0f, 0xb6, 0x81] && code[7] == 0xc3 {
            return Some((pos_i32([code[3], code[4], code[5], code[6]])?, "bool/u8"));
        }
        if code[0..3] == [0x48, 0x8d, 0x81] && code[7] == 0xc3 {
            return Some((pos_i32([code[3], code[4], code[5], code[6]])?, "&field"));
        }
    }
    if code.len() >= 7 {
        if code[0..2] == [0x8b, 0x81] && code[6] == 0xc3 {
            return Some((pos_i32([code[2], code[3], code[4], code[5]])?, "i32/u32"));
        }
        if code[0..2] == [0x8a, 0x81] && code[6] == 0xc3 {
            return Some((pos_i32([code[2], code[3], code[4], code[5]])?, "bool/u8"));
        }
    }
    if code.len() >= 5 {
        if code[0..3] == [0x48, 0x8b, 0x41] && code[4] == 0xc3 {
            return Some((pos_i8(code[3])?, "u64/ptr"));
        }
        if code[0..3] == [0x0f, 0xb6, 0x41] && code[4] == 0xc3 {
            return Some((pos_i8(code[3])?, "bool/u8"));
        }
        if code[0..3] == [0x48, 0x8d, 0x41] && code[4] == 0xc3 {
            return Some((pos_i8(code[3])?, "&field"));
        }
    }
    if code.len() >= 4 {
        if code[0..2] == [0x8b, 0x41] && code[3] == 0xc3 {
            return Some((pos_i8(code[2])?, "i32/u32"));
        }
        if code[0..2] == [0x8a, 0x41] && code[3] == 0xc3 {
            return Some((pos_i8(code[2])?, "bool/u8"));
        }
    }
    None
}

// -----------------------------------------------------------------------------
// Windows PE parsed representation
// -----------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct WinFunc {
    begin_rva: u64,
    end_rva: u64,
}

impl WinFunc {
    fn size(self) -> u64 {
        self.end_rva.saturating_sub(self.begin_rva)
    }
}

struct WinVtable {
    rva: u64,
    slots: Vec<usize>,
}

struct WinImage {
    text_va: u64,
    text_bytes: Vec<u8>,
    rdata_va: u64,
    rdata_bytes: Vec<u8>,
    funcs: Vec<WinFunc>,
    func_starts: Vec<u64>,
    rva_to_func: HashMap<u64, usize>,
    vtables: Vec<WinVtable>,
}

impl WinImage {
    fn parse(raw: &[u8], path: &Path) -> Result<Self> {
        if raw.len() < 0x40 || &raw[0..2] != b"MZ" {
            return Err(format!("{} is not a PE image", path.display()));
        }
        let pe_off = read_u32(raw, 0x3c) as usize;
        if pe_off.checked_add(24 + 144).is_none_or(|end| end > raw.len()) || raw.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
            return Err(format!("{} has a malformed PE header", path.display()));
        }
        let num_sec = usize::from(read_u16(raw, pe_off + 6));
        let opt_size = usize::from(read_u16(raw, pe_off + 20));
        if opt_size < 144 || read_u16(raw, pe_off + 24) != 0x20b {
            return Err(format!("{} is not a PE32+ image", path.display()));
        }
        let num_dirs = read_u32(raw, pe_off + 24 + 108);
        if num_dirs <= 3 {
            return Err(format!("{} has no exception data directory", path.display()));
        }
        let image_base = read_u64(raw, pe_off + 24 + 24);
        let exc_rva = u64::from(read_u32(raw, pe_off + 24 + 112 + 24));
        let exc_size = read_u32(raw, pe_off + 24 + 112 + 28) as usize;

        let sec_off = pe_off.checked_add(24).and_then(|v| v.checked_add(opt_size)).ok_or("PE section table offset overflow")?;
        let sec_bytes = num_sec.checked_mul(40).ok_or("PE section count overflow")?;
        if sec_off.checked_add(sec_bytes).is_none_or(|end| end > raw.len()) {
            return Err(format!("{} has truncated PE section headers", path.display()));
        }

        let mut text_sec = None;
        let mut rdata_sec = None;
        let mut sections: Vec<(u64, u64, usize, usize)> = Vec::with_capacity(num_sec);
        for i in 0..num_sec {
            let o = sec_off + i * 40;
            let name = std::str::from_utf8(&raw[o..o + 8]).unwrap_or("").trim_end_matches('\0');
            let vsize = u64::from(read_u32(raw, o + 8));
            let vaddr = u64::from(read_u32(raw, o + 12));
            let rsize = read_u32(raw, o + 16) as usize;
            let rptr = read_u32(raw, o + 20) as usize;
            sections.push((vaddr, vsize, rptr, rsize));
            if name == ".text" {
                text_sec = Some((vaddr, vsize, rptr, rsize));
            } else if name == ".rdata" {
                rdata_sec = Some((vaddr, vsize, rptr, rsize));
            }
        }
        let (text_va, text_vs, text_rp, text_rs) = text_sec.ok_or("PE missing .text section")?;
        let (rdata_va, _rdata_vs, rdata_rp, rdata_rs) = rdata_sec.ok_or("PE missing .rdata section")?;
        let text_bytes = raw.get(text_rp..text_rp.checked_add(text_rs).ok_or("PE .text overflow")?).ok_or("PE .text out of bounds")?.to_vec();
        let rdata_bytes = raw.get(rdata_rp..rdata_rp.checked_add(rdata_rs).ok_or("PE .rdata overflow")?).ok_or("PE .rdata out of bounds")?.to_vec();

        // Parse .pdata RUNTIME_FUNCTION entries.
        let pdata_off = sections
            .iter()
            .find_map(|&(va, _, rp, rs)| (exc_rva >= va && exc_rva < va.saturating_add(rs as u64)).then(|| rp.checked_add((exc_rva - va) as usize)).flatten())
            .ok_or("PE missing .pdata section")?;
        let pdata_slice = raw.get(pdata_off..pdata_off.checked_add(exc_size).ok_or("PE .pdata size overflow")?).ok_or("PE .pdata section out of bounds")?;
        let mut pdata_map: BTreeMap<u64, u64> = BTreeMap::new();
        for chunk in pdata_slice.chunks_exact(12) {
            let b = u64::from(read_u32(chunk, 0));
            let e = u64::from(read_u32(chunk, 4));
            if b != 0 && e > b {
                pdata_map.insert(b, e);
            }
        }
        let in_pdata = |rva: u64| -> bool { pdata_map.range(..=rva).next_back().is_some_and(|(_, &e)| rva < e) };

        // Collect all aligned .rdata targets referenced by RIP-relative LEA in .text (vtable candidates).
        let mut lea_rdata: BTreeSet<u64> = BTreeSet::new();
        for_each_rip_lea(&text_bytes, text_va, |_, target_rva| {
            if target_rva >= rdata_va && target_rva < rdata_va.saturating_add(rdata_rs as u64) && (target_rva & 7) == 0 {
                lea_rdata.insert(target_rva);
            }
        });

        let mut raw_vtables: Vec<(u64, Vec<u64>)> = Vec::new();
        let mut leaf_candidates: BTreeSet<u64> = BTreeSet::new();
        for &vt_rva in &lea_rdata {
            let off = (vt_rva - rdata_va) as usize;
            let mut slots = Vec::new();
            let mut pos = off;
            while pos + 8 <= rdata_rs && slots.len() < 256 {
                if pos > off && lea_rdata.contains(&(rdata_va + pos as u64)) {
                    break;
                }
                let fva = read_u64(&rdata_bytes, pos);
                let Some(frva) = fva.checked_sub(image_base) else { break };
                if frva >= text_va && frva < text_va.saturating_add(text_vs) {
                    slots.push(frva);
                    if !in_pdata(frva) {
                        leaf_candidates.insert(frva);
                    }
                    pos += 8;
                } else {
                    break;
                }
            }
            if slots.len() >= 2 {
                raw_vtables.push((vt_rva, slots));
            }
        }

        // Direct E8 call targets pointing to 16-byte-aligned addresses outside any
        // `.pdata` function body are leaf functions (excluding interior addresses
        // prevents bogus bytes inside `.pdata` bodies from shadowing real functions).
        for_each_rel32_call(&text_bytes, text_va, |_, target_rva| {
            if target_rva >= text_va && target_rva < text_va.saturating_add(text_vs) && (target_rva & 0x0f) == 0 && !in_pdata(target_rva) {
                leaf_candidates.insert(target_rva);
            }
        });

        let all_starts: Vec<u64> = pdata_map.keys().copied().chain(leaf_candidates).collect::<BTreeSet<_>>().into_iter().collect();
        let mut funcs = Vec::with_capacity(all_starts.len());
        for (i, &b) in all_starts.iter().enumerate() {
            let e = if let Some(&pe_end) = pdata_map.get(&b) {
                pe_end
            } else {
                let next = all_starts.get(i + 1).copied().unwrap_or(text_va + text_vs);
                next.min(b + 64)
            };
            funcs.push(WinFunc { begin_rva: b, end_rva: e });
        }
        let func_starts: Vec<u64> = funcs.iter().map(|f| f.begin_rva).collect();
        let rva_to_func: HashMap<u64, usize> = funcs.iter().enumerate().map(|(i, f)| (f.begin_rva, i)).collect();

        let mut vtables = Vec::with_capacity(raw_vtables.len());
        for (rva, slot_rvas) in raw_vtables {
            let slots: Vec<usize> = slot_rvas.iter().filter_map(|r| rva_to_func.get(r).copied()).collect();
            if slots.len() == slot_rvas.len() {
                vtables.push(WinVtable { rva, slots });
            }
        }

        Ok(Self { text_va, text_bytes, rdata_va, rdata_bytes, funcs, func_starts, rva_to_func, vtables })
    }

    fn func_at_ins(&self, ins_rva: u64) -> Option<usize> {
        let idx = self.func_starts.partition_point(|&s| s <= ins_rva).checked_sub(1)?;
        (ins_rva < self.funcs[idx].end_rva).then_some(idx)
    }

    fn text_slice(&self, rva: u64, len: usize) -> Option<&[u8]> {
        let off = usize::try_from(rva.checked_sub(self.text_va)?).ok()?;
        self.text_bytes.get(off..off.checked_add(len)?)
    }

    fn text_slice_up_to(&self, rva: u64, max_len: usize) -> Option<&[u8]> {
        let off = usize::try_from(rva.checked_sub(self.text_va)?).ok()?;
        let end = off.saturating_add(max_len).min(self.text_bytes.len());
        (off < end).then(|| &self.text_bytes[off..end])
    }
}

// -----------------------------------------------------------------------------
// Instruction & string scanners
// -----------------------------------------------------------------------------

fn for_each_rip_lea(text: &[u8], text_base: u64, mut f: impl FnMut(u64, u64)) {
    if text.len() < 7 {
        return;
    }
    let mut i = 0usize;
    let limit = text.len() - 7;
    while i <= limit {
        let b0 = text[i];
        if (b0 == 0x48 || b0 == 0x4c) && text[i + 1] == 0x8d && (text[i + 2] & 0xc7) == 0x05 {
            let disp = i32::from_le_bytes([text[i + 3], text[i + 4], text[i + 5], text[i + 6]]);
            let ins_va = text_base + i as u64;
            let target = ins_va.wrapping_add(7).wrapping_add_signed(i64::from(disp));
            f(ins_va, target);
        }
        i += 1;
    }
}

fn for_each_rel32_call(text: &[u8], text_base: u64, mut f: impl FnMut(u64, u64)) {
    if text.len() < 5 {
        return;
    }
    let limit = text.len() - 5;
    let mut i = 0usize;
    while i <= limit {
        if text[i] == 0xe8 {
            let rel = i32::from_le_bytes([text[i + 1], text[i + 2], text[i + 3], text[i + 4]]);
            let ins_va = text_base + i as u64;
            let target = ins_va.wrapping_add(5).wrapping_add_signed(i64::from(rel));
            f(ins_va, target);
        }
        i += 1;
    }
}

fn build_valid_ascii_strings(buf: &[u8], base_va: u64) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    let mut pos = 0usize;
    while pos < buf.len() {
        let rel_end = buf[pos..].iter().position(|&b| b == 0).unwrap_or(buf.len() - pos);
        if (MIN_STR_LEN..=MAX_STR_LEN).contains(&rel_end) {
            let slice = &buf[pos..pos + rel_end];
            if slice.iter().all(|&b| (0x20..=0x7e).contains(&b)) {
                if let Ok(s) = std::str::from_utf8(slice) {
                    out.insert(base_va + pos as u64, s.to_string());
                }
            }
        }
        pos += rel_end + 1;
    }
    out
}

fn collect_linux_strings(lin: &ElfImage) -> (HashMap<String, usize>, HashMap<usize, BTreeSet<String>>) {
    let valid = build_valid_ascii_strings(&lin.rodata_bytes, lin.rodata_va);
    let starts: Vec<u64> = lin.functions.iter().map(|f| f.va).collect();
    let func_at = |va: u64| -> Option<usize> {
        let idx = starts.partition_point(|&s| s <= va).checked_sub(1)?;
        (va < lin.functions[idx].va.saturating_add(lin.functions[idx].size)).then_some(idx)
    };

    let mut str_to_funcs: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut func_strs: HashMap<usize, BTreeSet<String>> = HashMap::new();

    // Non-PIE x86-64 GCC loads .rodata addresses with `mov r32, imm32` (0xb8..=0xbf).
    if lin.text_bytes.len() >= 5 {
        for i in 0..=lin.text_bytes.len() - 5 {
            let op = lin.text_bytes[i];
            if (0xb8..=0xbf).contains(&op) {
                let imm = u64::from(read_u32(&lin.text_bytes, i + 1));
                if let Some(s) = valid.get(&imm) {
                    if let Some(fidx) = func_at(lin.text_va + i as u64) {
                        str_to_funcs.entry(s.clone()).or_default().insert(fidx);
                        func_strs.entry(fidx).or_default().insert(s.clone());
                    }
                }
            }
        }
    }
    for_each_rip_lea(&lin.text_bytes, lin.text_va, |ins_va, target_va| {
        if let Some(s) = valid.get(&target_va) {
            if let Some(fidx) = func_at(ins_va) {
                str_to_funcs.entry(s.clone()).or_default().insert(fidx);
                func_strs.entry(fidx).or_default().insert(s.clone());
            }
        }
    });

    let unique = str_to_funcs.into_iter().filter_map(|(s, set)| (set.len() == 1).then(|| (s, *set.iter().next().unwrap()))).collect();
    (unique, func_strs)
}

fn collect_windows_strings(win: &WinImage) -> (HashMap<String, usize>, HashMap<usize, BTreeSet<String>>) {
    let valid = build_valid_ascii_strings(&win.rdata_bytes, win.rdata_va);
    let mut str_to_funcs: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut func_strs: HashMap<usize, BTreeSet<String>> = HashMap::new();

    for_each_rip_lea(&win.text_bytes, win.text_va, |ins_rva, target_rva| {
        if let Some(s) = valid.get(&target_rva) {
            if let Some(fidx) = win.func_at_ins(ins_rva) {
                str_to_funcs.entry(s.clone()).or_default().insert(fidx);
                func_strs.entry(fidx).or_default().insert(s.clone());
            }
        }
    });

    let unique = str_to_funcs.into_iter().filter_map(|(s, set)| (set.len() == 1).then(|| (s, *set.iter().next().unwrap()))).collect();
    (unique, func_strs)
}

fn collect_win_vtable_writers(win: &WinImage) -> HashMap<u64, BTreeSet<usize>> {
    let vt_set: HashSet<u64> = win.vtables.iter().map(|v| v.rva).collect();
    let mut out: HashMap<u64, BTreeSet<usize>> = HashMap::new();
    for_each_rip_lea(&win.text_bytes, win.text_va, |ins_rva, target_rva| {
        if vt_set.contains(&target_rva) {
            if let Some(fidx) = win.func_at_ins(ins_rva) {
                out.entry(target_rva).or_default().insert(fidx);
            }
        }
    });
    out
}

fn collect_lin_vtable_writers(lin: &ElfImage) -> HashMap<u64, BTreeSet<usize>> {
    // Itanium constructors write `vtable_va + 16` into `this`.
    let vt_ptr_to_va: HashMap<u64, u64> = lin.vtables.iter().map(|v| (v.va + 16, v.va)).collect();
    let starts: Vec<u64> = lin.functions.iter().map(|f| f.va).collect();
    let func_at = |va: u64| -> Option<usize> {
        let idx = starts.partition_point(|&s| s <= va).checked_sub(1)?;
        (va < lin.functions[idx].va.saturating_add(lin.functions[idx].size)).then_some(idx)
    };
    let mut out: HashMap<u64, BTreeSet<usize>> = HashMap::new();
    if lin.text_bytes.len() >= 7 {
        for i in 0..=lin.text_bytes.len() - 7 {
            // `mov qword ptr [reg], imm32` (48 c7 00..07 excluding SIB 0x04 / RIP-rel 0x05) or `mov reg, imm32` (b8..bf imm32)
            let imm_opt = if (0xb8..=0xbf).contains(&lin.text_bytes[i]) {
                Some(u64::from(read_u32(&lin.text_bytes, i + 1)))
            } else if lin.text_bytes[i] == 0x48
                && lin.text_bytes[i + 1] == 0xc7
                && (lin.text_bytes[i + 2] & 0xf8) == 0x00
                && !matches!(lin.text_bytes[i + 2], 0x04 | 0x05)
            {
                Some(u64::from(read_u32(&lin.text_bytes, i + 3)))
            } else {
                None
            };
            if let Some(imm) = imm_opt {
                if let Some(&vva) = vt_ptr_to_va.get(&imm) {
                    if let Some(fidx) = func_at(lin.text_va + i as u64) {
                        out.entry(vva).or_default().insert(fidx);
                    }
                }
            }
        }
    }
    out
}

fn build_win_callgraph(win: &WinImage) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let mut callees = vec![BTreeSet::new(); win.funcs.len()];
    let mut callers = vec![BTreeSet::new(); win.funcs.len()];
    for (idx, func) in win.funcs.iter().enumerate() {
        let Some(slice) = win.text_slice(func.begin_rva, func.size() as usize) else { continue };
        for_each_rel32_call(slice, func.begin_rva, |_, tgt| {
            if let Some(&tidx) = win.rva_to_func.get(&tgt) {
                if tidx != idx {
                    callees[idx].insert(tidx);
                    callers[tidx].insert(idx);
                }
            }
        });
    }
    (callees.into_iter().map(|s| s.into_iter().collect()).collect(), callers.into_iter().map(|s| s.into_iter().collect()).collect())
}

fn build_lin_callgraph(lin: &ElfImage) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let mut callees = vec![BTreeSet::new(); lin.functions.len()];
    let mut callers = vec![BTreeSet::new(); lin.functions.len()];
    for (idx, func) in lin.functions.iter().enumerate() {
        let Some(off) = func.va.checked_sub(lin.text_va).and_then(|v| usize::try_from(v).ok()) else { continue };
        let Some(slice) = lin.text_bytes.get(off..off.saturating_add(func.size as usize)) else { continue };
        for_each_rel32_call(slice, func.va, |_, tgt| {
            if let Some(&tidx) = lin.va_to_func.get(&tgt) {
                if tidx != idx {
                    callees[idx].insert(tidx);
                    callers[tidx].insert(idx);
                }
            }
        });
    }
    (callees.into_iter().map(|s| s.into_iter().collect()).collect(), callers.into_iter().map(|s| s.into_iter().collect()).collect())
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn read_u64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3], b[off + 4], b[off + 5], b[off + 6], b[off + 7]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_msvc_getters() {
        assert_eq!(decode_short_msvc_getter(&[0x8b, 0x81, 0xd0, 0x04, 0x00, 0x00, 0xc3, 0xcc]), Some((0x4d0, "i32/u32")));
        assert_eq!(decode_short_msvc_getter(&[0x0f, 0xb6, 0x81, 0x0c, 0x01, 0x00, 0x00, 0xc3]), Some((0x10c, "bool/u8")));
        assert_eq!(decode_short_msvc_getter(&[0x48, 0x8b, 0x41, 0x38, 0xc3, 0xcc, 0xcc, 0xcc]), Some((0x38, "u64/ptr")));
        assert_eq!(decode_short_msvc_getter(&[0x48, 0x8d, 0x81, 0x50, 0x0a, 0x00, 0x00, 0xc3]), Some((0xa50, "&field")));
        assert_eq!(decode_short_msvc_getter(&[0x48, 0x89, 0x5c, 0x24, 0x08, 0xc3]), None);
        // Reject signed negative displacements (`[rcx - 8]` = 0xf8, `[rcx - 4]` = 0xfffffffc).
        assert_eq!(decode_short_msvc_getter(&[0x48, 0x8b, 0x41, 0xf8, 0xc3]), None);
        assert_eq!(decode_short_msvc_getter(&[0x8b, 0x81, 0xfc, 0xff, 0xff, 0xff, 0xc3]), None);
    }
}
