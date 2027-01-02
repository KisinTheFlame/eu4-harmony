//! Minimal ELF64 reader and Itanium C++ symbol parser for the official Steam
//! Linux 1.37.5 `eu4` companion binary (`depot 236854`).
use crate::Result;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const PT_LOAD: u32 = 1;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const STT_FILE: u8 = 4;
const STB_LOCAL: u8 = 0;

/// One function symbol from the Linux ELF `.symtab`.
#[derive(Debug, Clone)]
pub struct ElfFunction {
    pub va: u64,
    pub size: u64,
    pub mangled: String,
    pub class_name: String,
    pub method_name: String,
    pub display_name: String,
    pub src_file: String,
    pub is_ctor: bool,
    pub is_dtor: bool,
}

/// One primary vtable extracted from `_ZTV*` symbols in `.symtab`.
#[derive(Debug, Clone)]
pub struct ElfVtable {
    pub va: u64,
    pub class_name: String,
    /// Function indices into [`ElfImage::functions`] after collapsing Itanium
    /// `D1`+`D0` destructor pairs into a single slot to match MSVC layout.
    pub norm_slots: Vec<usize>,
}

/// Parsed Linux ELF64 image with `.text`, `.rodata`, `.symtab`, and vtables.
pub struct ElfImage {
    pub text_va: u64,
    pub text_bytes: Vec<u8>,
    pub rodata_va: u64,
    pub rodata_bytes: Vec<u8>,
    pub functions: Vec<ElfFunction>,
    pub va_to_func: HashMap<u64, usize>,
    pub vtables: Vec<ElfVtable>,
}

#[derive(Clone, Copy)]
struct SectionHeader {
    name_off: u32,
    sh_addr: u64,
    sh_off: u64,
    sh_size: u64,
    sh_link: u32,
    sh_entsize: u64,
}

/// Reads ELF64 `(image_base, image_size)` from program headers without loading
/// the full binary into memory (used by `cargo xtask decompile --linux`).
pub fn read_elf_image_bounds(path: &Path) -> Result<(u64, u64)> {
    let mut file = File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut ehdr = [0u8; 64];
    file.read_exact(&mut ehdr).map_err(|e| format!("cannot read ELF header of {}: {e}", path.display()))?;
    validate_elf64_header(&ehdr, path)?;

    let phoff = read_u64(&ehdr, 32);
    let phentsize = usize::from(read_u16(&ehdr, 54));
    let phnum = usize::from(read_u16(&ehdr, 56));
    if phentsize < 56 || phnum == 0 {
        return Err(format!("{} has no ELF64 program headers", path.display()));
    }
    let total_bytes = phentsize.checked_mul(phnum).ok_or_else(|| format!("{} program header table overflows", path.display()))?;
    const MAX_PHDR_BYTES: usize = 16 * 1024 * 1024;
    let file_len = file.metadata().map_err(|e| format!("cannot stat {}: {e}", path.display()))?.len();
    if total_bytes > MAX_PHDR_BYTES || phoff.checked_add(total_bytes as u64).is_none_or(|end| end > file_len) {
        return Err(format!("{} has out-of-bounds ELF64 program headers", path.display()));
    }
    file.seek(SeekFrom::Start(phoff)).map_err(|e| format!("cannot seek {}: {e}", path.display()))?;
    let mut phbuf = vec![0u8; total_bytes];
    file.read_exact(&mut phbuf).map_err(|e| format!("cannot read ELF program headers of {}: {e}", path.display()))?;

    let mut min_va = u64::MAX;
    let mut max_va = 0u64;
    for i in 0..phnum {
        let off = i * phentsize;
        let p_type = read_u32(&phbuf, off);
        if p_type == PT_LOAD {
            let vaddr = read_u64(&phbuf, off + 16);
            let memsz = read_u64(&phbuf, off + 40);
            if memsz > 0 {
                min_va = min_va.min(vaddr);
                max_va = max_va.max(vaddr.saturating_add(memsz));
            }
        }
    }
    if min_va == u64::MAX || max_va <= min_va {
        return Err(format!("{} has no PT_LOAD segments", path.display()));
    }
    Ok((min_va, max_va - min_va))
}

impl ElfImage {
    /// Parses a complete ELF64 binary into `.text`, `.rodata`, `.symtab`
    /// functions, and normalized primary vtables.
    pub fn parse(bytes: &[u8], path: &Path) -> Result<Self> {
        if bytes.len() < 64 {
            return Err(format!("{} is too small to be an ELF64 binary", path.display()));
        }
        validate_elf64_header(&bytes[..64], path)?;
        let shoff = usize::try_from(read_u64(bytes, 40)).map_err(|_| "ELF e_shoff overflow")?;
        let shentsize = usize::from(read_u16(bytes, 58));
        let shnum = usize::from(read_u16(bytes, 60));
        let shstrndx = usize::from(read_u16(bytes, 62));
        if shentsize < 64 || shnum == 0 || shstrndx >= shnum {
            return Err(format!("{} has invalid ELF section table", path.display()));
        }
        let table_end = shoff.checked_add(shentsize * shnum).ok_or("ELF section table overflow")?;
        if table_end > bytes.len() {
            return Err(format!("{} has truncated ELF section table", path.display()));
        }

        let mut shdrs = Vec::with_capacity(shnum);
        for i in 0..shnum {
            let o = shoff + i * shentsize;
            shdrs.push(SectionHeader {
                name_off: read_u32(bytes, o),
                sh_addr: read_u64(bytes, o + 16),
                sh_off: read_u64(bytes, o + 24),
                sh_size: read_u64(bytes, o + 32),
                sh_link: read_u32(bytes, o + 40),
                sh_entsize: read_u64(bytes, o + 56),
            });
        }
        let shstr = section_slice(bytes, shdrs[shstrndx])?;
        let mut by_name: HashMap<String, SectionHeader> = HashMap::new();
        for sh in &shdrs {
            let name = read_cstr(shstr, sh.name_off as usize);
            by_name.insert(name.to_string(), *sh);
        }

        let text_sh = *by_name.get(".text").ok_or_else(|| format!("{} is missing .text", path.display()))?;
        let ro_sh = *by_name.get(".rodata").ok_or_else(|| format!("{} is missing .rodata", path.display()))?;
        let sym_sh = *by_name.get(".symtab").ok_or_else(|| {
            format!("{} has no .symtab (stripped binary). Download the unstripped 1.37.5 Linux depot (manifest 3592972945336766005).", path.display())
        })?;
        let str_sh = *shdrs.get(sym_sh.sh_link as usize).ok_or("invalid .symtab sh_link")?;
        let sym_bytes = section_slice(bytes, sym_sh)?;
        let str_bytes = section_slice(bytes, str_sh)?;
        let entsize = usize::try_from(sym_sh.sh_entsize).unwrap_or(0);
        if entsize < 24 {
            return Err(format!("{} has invalid .symtab entry size {entsize}", path.display()));
        }

        let text_lo = text_sh.sh_addr;
        let text_hi = text_lo.saturating_add(text_sh.sh_size);

        let mut raw_funcs: Vec<ElfFunction> = Vec::new();
        let mut raw_vtables: Vec<(u64, u64, String)> = Vec::new();
        let mut local_file_ranges: Vec<(u64, u64, String)> = Vec::new();
        let mut cur_file = String::new();

        for entry in sym_bytes.chunks_exact(entsize) {
            let st_name = read_u32(entry, 0) as usize;
            let st_info = entry[4];
            let st_value = read_u64(entry, 8);
            let st_size = read_u64(entry, 16);
            let st_type = st_info & 0x0f;
            let st_bind = st_info >> 4;
            if st_type == STT_FILE {
                if st_name != 0 {
                    cur_file = read_cstr(str_bytes, st_name).to_string();
                }
                continue;
            }
            if st_name == 0 || st_value == 0 {
                continue;
            }
            let mangled = read_cstr(str_bytes, st_name);
            if st_type == STT_FUNC && st_size > 0 && st_value >= text_lo && st_value < text_hi {
                let parsed = parse_itanium_symbol(mangled);
                let src_file = if st_bind == STB_LOCAL && !cur_file.is_empty() {
                    local_file_ranges.push((st_value, st_value.saturating_add(st_size), cur_file.clone()));
                    cur_file.clone()
                } else {
                    String::new()
                };
                raw_funcs.push(ElfFunction {
                    va: st_value,
                    size: st_size,
                    mangled: mangled.to_string(),
                    class_name: parsed.class_name,
                    method_name: parsed.method_name,
                    display_name: parsed.display_name,
                    src_file,
                    is_ctor: parsed.is_ctor,
                    is_dtor: parsed.is_dtor,
                });
            } else if st_type == STT_OBJECT && st_size >= 24 && mangled.starts_with("_ZTV") {
                if let Some(cls) = parse_ztv_class(mangled) {
                    raw_vtables.push((st_value, st_size, cls));
                }
            }
        }

        // Deduplicate by start VA, keeping the entry with a non-empty source file or longer name.
        raw_funcs.sort_by(|a, b| a.va.cmp(&b.va).then_with(|| b.src_file.len().cmp(&a.src_file.len())).then_with(|| b.size.cmp(&a.size)));
        let mut functions: Vec<ElfFunction> = Vec::with_capacity(raw_funcs.len());
        for func in raw_funcs {
            if let Some(last) = functions.last() {
                if last.va == func.va {
                    continue;
                }
            }
            functions.push(func);
        }

        // Infer source file for global functions that lie between two local functions from the same .cpp.
        local_file_ranges.sort_by_key(|r| r.0);
        if !local_file_ranges.is_empty() {
            let mut l_idx = 0usize;
            for func in &mut functions {
                if !func.src_file.is_empty() {
                    continue;
                }
                while l_idx + 1 < local_file_ranges.len() && local_file_ranges[l_idx + 1].0 <= func.va {
                    l_idx += 1;
                }
                if local_file_ranges[l_idx].0 <= func.va {
                    if let Some(next) = local_file_ranges.get(l_idx + 1) {
                        if next.2 == local_file_ranges[l_idx].2 {
                            func.src_file.clone_from(&next.2);
                        }
                    }
                }
            }
        }

        let va_to_func: HashMap<u64, usize> = functions.iter().enumerate().map(|(i, f)| (f.va, i)).collect();

        // Build primary vtable slot tables from `.data.rel.ro` / `.rodata` / `.data`.
        let data_sections: Vec<SectionHeader> = [".data.rel.ro", ".rodata", ".data"].iter().filter_map(|name| by_name.get(*name).copied()).collect();
        let va_to_off = |va: u64| -> Option<usize> {
            for sh in &data_sections {
                if va >= sh.sh_addr && va < sh.sh_addr.saturating_add(sh.sh_size) {
                    return usize::try_from(sh.sh_off.saturating_add(va - sh.sh_addr)).ok();
                }
            }
            None
        };

        let mut vtables = Vec::new();
        for (vva, vsz, cls) in raw_vtables {
            let Some(off) = va_to_off(vva) else { continue };
            let vsz = usize::try_from(vsz).unwrap_or(0);
            if off.saturating_add(vsz) > bytes.len() || vsz < 24 {
                continue;
            }
            let mut raw_slots: Vec<(usize, bool)> = Vec::new();
            let mut pos = 16usize;
            while pos + 8 <= vsz {
                let ptr = read_u64(bytes, off + pos);
                if ptr < text_lo || ptr >= text_hi {
                    break;
                }
                let Some(&fidx) = va_to_func.get(&ptr) else { break };
                raw_slots.push((fidx, functions[fidx].is_dtor));
                pos += 8;
            }
            let mut norm_slots = Vec::with_capacity(raw_slots.len());
            let mut i = 0;
            while i < raw_slots.len() {
                let (fidx, is_d) = raw_slots[i];
                if is_d && i + 1 < raw_slots.len() && raw_slots[i + 1].1 {
                    norm_slots.push(fidx);
                    i += 2;
                } else {
                    norm_slots.push(fidx);
                    i += 1;
                }
            }
            if norm_slots.len() >= 2 {
                vtables.push(ElfVtable { va: vva, class_name: cls, norm_slots });
            }
        }

        let text_bytes = section_slice(bytes, text_sh)?.to_vec();
        let rodata_bytes = section_slice(bytes, ro_sh)?.to_vec();
        Ok(Self { text_va: text_sh.sh_addr, text_bytes, rodata_va: ro_sh.sh_addr, rodata_bytes, functions, va_to_func, vtables })
    }
}

/// Parsed parts of an Itanium C++ mangled symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSymbol {
    pub class_name: String,
    pub method_name: String,
    pub display_name: String,
    pub is_ctor: bool,
    pub is_dtor: bool,
}

const MAX_DEMANGLE_DEPTH: usize = 64;

/// Parses an Itanium C++ mangled symbol into readable `(class, method, display)`.
pub fn parse_itanium_symbol(mangled: &str) -> ParsedSymbol {
    parse_itanium_symbol_inner(mangled, 0)
}

fn parse_itanium_symbol_inner(mangled: &str, depth: usize) -> ParsedSymbol {
    if depth >= MAX_DEMANGLE_DEPTH {
        return ParsedSymbol { class_name: String::new(), method_name: mangled.to_string(), display_name: mangled.to_string(), is_ctor: false, is_dtor: false };
    }
    if let Some(rest) = mangled.strip_prefix("_ZThn") {
        // Non-virtual thunk: `_ZThn<offset>_N...`
        if let Some((_, inner)) = rest.split_once('_') {
            let mut p = parse_itanium_symbol_inner(&format!("_Z{inner}"), depth + 1);
            p.display_name = format!("[thunk] {}", p.display_name);
            return p;
        }
    }
    if let Some(cls) = parse_ztv_class(mangled) {
        return ParsedSymbol {
            class_name: cls.clone(),
            method_name: String::from("vtable"),
            display_name: format!("vtable for {cls}"),
            is_ctor: false,
            is_dtor: false,
        };
    }
    if let Some(rest) = mangled.strip_prefix("_ZN").or_else(|| mangled.strip_prefix("_ZNK")) {
        let is_const = mangled.starts_with("_ZNK");
        if let Some((parts, is_ctor, is_dtor, tail)) = parse_nested_name(rest) {
            if parts.len() >= 2 {
                let class_name = parts[..parts.len() - 1].join("::");
                let method_name = parts[parts.len() - 1].clone();
                let params = decode_param_list(tail);
                let suffix = if is_const { " const" } else { "" };
                let display_name = format!("{class_name}::{method_name}({params}){suffix}");
                return ParsedSymbol { class_name, method_name, display_name, is_ctor, is_dtor };
            }
            if let Some(only) = parts.first() {
                let params = decode_param_list(tail);
                return ParsedSymbol { class_name: String::new(), method_name: only.clone(), display_name: format!("{only}({params})"), is_ctor, is_dtor };
            }
        }
    }
    if let Some(rest) = mangled.strip_prefix("_ZL").or_else(|| mangled.strip_prefix("_Z")) {
        if let Some((name, tail)) = read_length_prefixed(rest) {
            let params = decode_param_list(tail);
            return ParsedSymbol {
                class_name: String::new(),
                method_name: name.to_string(),
                display_name: format!("{name}({params})"),
                is_ctor: false,
                is_dtor: false,
            };
        }
    }
    ParsedSymbol { class_name: String::new(), method_name: mangled.to_string(), display_name: mangled.to_string(), is_ctor: false, is_dtor: false }
}

/// Parses `_ZTV8CCountry` or `_ZTVN3ns14CBarE` into its qualified class name.
pub fn parse_ztv_class(mangled: &str) -> Option<String> {
    let rest = mangled.strip_prefix("_ZTV")?;
    if let Some(nested) = rest.strip_prefix('N') {
        let (parts, _, _, _) = parse_nested_name(nested)?;
        return (!parts.is_empty()).then(|| parts.join("::"));
    }
    let (name, tail) = read_length_prefixed(rest)?;
    if tail.is_empty() {
        Some(name.to_string())
    } else {
        // Templated vtable: keep readable base name plus shortened template marker.
        Some(format!("{name}<...>"))
    }
}

fn parse_nested_name(mut s: &str) -> Option<(Vec<String>, bool, bool, &str)> {
    // Optional qualifiers `L` / `K` / `V` / `r` before nested components.
    while let Some(next) = s.strip_prefix('L').or_else(|| s.strip_prefix('K')).or_else(|| s.strip_prefix('V')).or_else(|| s.strip_prefix('r')) {
        s = next;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut is_ctor = false;
    let mut is_dtor = false;
    while !s.is_empty() {
        if let Some(tail) = s.strip_prefix('E') {
            return (!parts.is_empty()).then_some((parts, is_ctor, is_dtor, tail));
        }
        if let Some(after) = s.strip_prefix("St") {
            parts.push(String::from("std"));
            s = after;
            continue;
        }
        if let Some((name, after)) = read_length_prefixed(s) {
            let clean = if name == "_GLOBAL__N_1" { "(anon)" } else { name };
            parts.push(clean.to_string());
            s = after;
            if s.starts_with('I') {
                // Skip balanced template argument list `<...>`.
                let after_tpl = skip_template_args(s)?;
                if let Some(last) = parts.last_mut() {
                    last.push_str("<...>");
                }
                s = after_tpl;
            }
            continue;
        }
        if s.len() >= 2 && s.is_char_boundary(2) {
            let tag = &s[..2];
            if matches!(tag, "C1" | "C2" | "C3") {
                let ctor = parts.last().cloned().unwrap_or_else(|| String::from("ctor"));
                parts.push(ctor);
                is_ctor = true;
                s = &s[2..];
                continue;
            }
            if matches!(tag, "D0" | "D1" | "D2") {
                let dtor = format!("~{}", parts.last().map_or("dtor", String::as_str));
                parts.push(dtor);
                is_dtor = true;
                s = &s[2..];
                continue;
            }
            if let Some(op) = decode_operator(tag) {
                parts.push(op.to_string());
                s = &s[2..];
                if s.starts_with('I') {
                    let after_tpl = skip_template_args(s)?;
                    s = after_tpl;
                }
                continue;
            }
        }
        return None;
    }
    None
}

fn read_length_prefixed(s: &str) -> Option<(&str, &str)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let len: usize = s[..digits].parse().ok()?;
    let rest = &s[digits..];
    if rest.len() < len || !rest.is_char_boundary(len) {
        return None;
    }
    Some((&rest[..len], &rest[len..]))
}

fn skip_template_args(s: &str) -> Option<&str> {
    if !s.starts_with('I') {
        return Some(s);
    }
    let mut depth = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'I' | b'N' => {
                depth += 1;
                i += 1;
            }
            b'L' => {
                // Non-type literal template argument `L<type>[n]<digits>E` (skip until matching `E`).
                i += 1;
                let mut lit_depth = 1usize;
                while i < bytes.len() && lit_depth > 0 {
                    match bytes[i] {
                        b'I' | b'N' | b'L' => lit_depth += 1,
                        b'E' => lit_depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                if lit_depth != 0 {
                    return None;
                }
            }
            b'S' | b'T' => {
                // Substitution (`S_`, `S<base36>_`, `St`/`Ss`/`Sa`...) or template param (`T_`, `T<seq>_`).
                if i + 1 < bytes.len() && matches!(bytes[i + 1], b't' | b'a' | b'b' | b's' | b'i' | b'o' | b'd') && bytes[i] == b'S' {
                    i += 2;
                } else {
                    let mut j = i + 1;
                    while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j].is_ascii_uppercase()) {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'_' {
                        i = j + 1;
                    } else {
                        i += 1;
                    }
                }
            }
            b'E' => {
                depth = depth.saturating_sub(1);
                i += 1;
                if depth == 0 {
                    return s.is_char_boundary(i).then_some(&s[i..]);
                }
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let n: usize = s[start..i].parse().ok()?;
                i = i.checked_add(n)?;
                if i > bytes.len() || !s.is_char_boundary(i) {
                    return None;
                }
            }
            _ => i += 1,
        }
    }
    None
}

fn decode_operator(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "eq" => "operator==",
        "ne" => "operator!=",
        "lt" => "operator<",
        "gt" => "operator>",
        "le" => "operator<=",
        "ge" => "operator>=",
        "aS" => "operator=",
        "pL" => "operator+=",
        "mI" => "operator-=",
        "pl" => "operator+",
        "mi" => "operator-",
        "ml" => "operator*",
        "dv" => "operator/",
        "ix" => "operator[]",
        "cl" => "operator()",
        "de" => "operator*",
        "pt" => "operator->",
        "pp" => "operator++",
        "mm" => "operator--",
        "nw" => "operator new",
        "dl" => "operator delete",
        _ => return None,
    })
}

/// Decodes a compact human-readable parameter summary from an Itanium type tail.
fn decode_param_list(mut s: &str) -> String {
    if s.is_empty() || s == "v" {
        return String::new();
    }
    let mut out = Vec::new();
    let mut guard = 0usize;
    while !s.is_empty() && out.len() < 10 && guard < 32 {
        guard += 1;
        let (ty, rest) = decode_one_type(s);
        if rest.len() == s.len() {
            out.push(String::from("..."));
            break;
        }
        out.push(ty);
        s = rest;
    }
    if !s.is_empty() && out.last().map(String::as_str) != Some("...") {
        out.push(String::from("..."));
    }
    out.join(", ")
}

fn decode_one_type(s: &str) -> (String, &str) {
    decode_one_type_inner(s, 0)
}

fn decode_one_type_inner(s: &str, depth: usize) -> (String, &str) {
    if depth >= MAX_DEMANGLE_DEPTH {
        return (String::from("..."), s);
    }
    if let Some(rest) = s.strip_prefix('P') {
        let (inner, rem) = decode_one_type_inner(rest, depth + 1);
        return (format!("{inner}*"), rem);
    }
    if let Some(rest) = s.strip_prefix('R') {
        let (inner, rem) = decode_one_type_inner(rest, depth + 1);
        return (format!("{inner}&"), rem);
    }
    if let Some(rest) = s.strip_prefix('K') {
        let (inner, rem) = decode_one_type_inner(rest, depth + 1);
        return (format!("const {inner}"), rem);
    }
    if let Some(rest) = s.strip_prefix('S') {
        if let Some(after) = rest.strip_prefix("s") {
            return (String::from("std::string"), after);
        }
        if let Some(after) = rest.strip_prefix("t") {
            let (inner, rem) = decode_one_type_inner(after, depth + 1);
            return (format!("std::{inner}"), rem);
        }
        if let Some(after) = rest.strip_prefix('_') {
            return (String::from("T"), after);
        }
        let seq_len = rest.bytes().take_while(|b| b.is_ascii_digit() || b.is_ascii_uppercase()).count();
        if seq_len > 0 && rest.as_bytes().get(seq_len) == Some(&b'_') {
            return (String::from("T"), &rest[seq_len + 1..]);
        }
    }
    if let Some((name, rem)) = read_length_prefixed(s) {
        if rem.starts_with('I') {
            if let Some(after) = skip_template_args(rem) {
                return (format!("{name}<...>"), after);
            }
        }
        return (name.to_string(), rem);
    }
    if let Some(nested) = s.strip_prefix('N') {
        if let Some((parts, _, _, rem)) = parse_nested_name(nested) {
            return (parts.join("::"), rem);
        }
    }
    let prim = match s.as_bytes().first().copied() {
        Some(b'v') => Some("void"),
        Some(b'b') => Some("bool"),
        Some(b'c') => Some("char"),
        Some(b'a') => Some("i8"),
        Some(b'h') => Some("u8"),
        Some(b's') => Some("i16"),
        Some(b't') => Some("u16"),
        Some(b'i') => Some("i32"),
        Some(b'j') => Some("u32"),
        Some(b'l' | b'x') => Some("i64"),
        Some(b'm' | b'y') => Some("u64"),
        Some(b'f') => Some("f32"),
        Some(b'd') => Some("f64"),
        _ => None,
    };
    if let Some(p) = prim {
        (p.to_string(), &s[1..])
    } else {
        (String::from("..."), s)
    }
}

fn validate_elf64_header(ehdr: &[u8], path: &Path) -> Result<()> {
    if ehdr.len() < 64 || &ehdr[..4] != ELF_MAGIC {
        return Err(format!("{} is not an ELF image", path.display()));
    }
    if ehdr[4] != ELFCLASS64 || ehdr[5] != ELFDATA2LSB {
        return Err(format!("{} is not a little-endian ELF64 image", path.display()));
    }
    Ok(())
}

fn section_slice(bytes: &[u8], sh: SectionHeader) -> Result<&[u8]> {
    let off = usize::try_from(sh.sh_off).map_err(|_| "ELF section offset overflow")?;
    let sz = usize::try_from(sh.sh_size).map_err(|_| "ELF section size overflow")?;
    let end = off.checked_add(sz).ok_or("ELF section bounds overflow")?;
    bytes.get(off..end).ok_or_else(|| "ELF section out of bounds".into())
}

fn read_cstr(buf: &[u8], off: usize) -> &str {
    let Some(tail) = buf.get(off..) else { return "" };
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    std::str::from_utf8(&tail[..end]).unwrap_or("")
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
    fn parses_common_itanium_symbols() {
        let p = parse_itanium_symbol("_ZNK8CCountry19GetMaximumBankLoansEv");
        assert_eq!(p.class_name, "CCountry");
        assert_eq!(p.method_name, "GetMaximumBankLoans");
        assert_eq!(p.display_name, "CCountry::GetMaximumBankLoans() const");
        assert!(!p.is_dtor);

        let d = parse_itanium_symbol("_ZN20CCountryMilitaryViewD1Ev");
        assert_eq!(d.class_name, "CCountryMilitaryView");
        assert_eq!(d.method_name, "~CCountryMilitaryView");
        assert!(d.is_dtor);

        let f = parse_itanium_symbol("_ZL29GetProvinceToDevelopInCountryRK8CCountryS1_11CFixedPoint");
        assert_eq!(f.class_name, "");
        assert_eq!(f.method_name, "GetProvinceToDevelopInCountry");
        assert!(f.display_name.starts_with("GetProvinceToDevelopInCountry(const CCountry&"));

        assert_eq!(parse_ztv_class("_ZTV8CCountry").as_deref(), Some("CCountry"));
    }

    #[test]
    fn handles_ctors_std_substitutions_template_literals_and_malformed_inputs() {
        let ctor = parse_itanium_symbol("_ZN8CCountryC1Ev");
        assert_eq!(ctor.class_name, "CCountry");
        assert_eq!(ctor.method_name, "CCountry");
        assert!(ctor.is_ctor);
        assert!(!ctor.is_dtor);

        let std_str = parse_itanium_symbol("_ZN4CGui10LoadStringERKSsSt6vectorIiSaIiEE");
        assert_eq!(std_str.class_name, "CGui");
        assert_eq!(std_str.method_name, "LoadString");
        assert!(std_str.display_name.contains("const std::string&"), "{}", std_str.display_name);
        assert!(std_str.display_name.contains("std::vector<...>"), "{}", std_str.display_name);

        let tmpl = parse_itanium_symbol("_ZN5ArrayIiLi42EE3GetEv");
        assert_eq!(tmpl.class_name, "Array<...>");
        assert_eq!(tmpl.method_name, "Get");

        // Deeply nested pointer chains and non-ASCII UTF-8 must never panic or overflow.
        let deep = format!("_Z1f{}i", "P".repeat(256));
        let parsed_deep = parse_itanium_symbol(&deep);
        assert_eq!(parsed_deep.method_name, "f");

        let utf8 = parse_itanium_symbol("_ZN3\u{4e2d}1aEv");
        assert!(!utf8.display_name.is_empty());
    }
}
