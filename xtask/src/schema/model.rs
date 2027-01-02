//! Unified game schema loader and validator (`docs/game/schema/*.toml`).
//!
//! Each `.toml` file under `docs/game/schema/` represents one game domain module
//! (such as `province.toml`, `country.toml`, `gui.toml`, `common.toml`).
//! Together they form the single source of truth for:
//! 1. Generated `native_object!` Rust handles under `core/native/src/objects/generated/`.
//! 2. The in-memory Ghidra type/vtable/symbol overlay (`WireOverlay`) consumed by
//!    `cargo xtask decompile`.
use crate::decompile::types::{
    self, parse_eu4_rva, parse_signature, parse_type_expr, resolve_named_size, sort_typedef, type_size, validate_c_ident, validate_enum_values,
    validate_type_name, validate_type_refs, validate_type_well_formed, RawStruct, WireEnum, WireEnumValue, WireField, WireFunction, WireGlobal, WireOverlay,
    WireStruct, WireType, WireTypedef, WireVtable, WireVtableSlot, MAX_TYPE_BYTES, PTR_SIZE,
};
use crate::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

/// Repository-relative directory holding domain-split schema TOML files.
pub const SCHEMA_DIR: &str = "docs/game/schema";

/// Field access kind in `native_object!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    ReadOnly,
    Mutable,
    Embedded,
    AddressOnly,
}

impl FieldKind {
    fn parse(raw: &str, ctx: &str) -> Result<Self> {
        match raw {
            "ro" => Ok(Self::ReadOnly),
            "mut" => Ok(Self::Mutable),
            "sub" => Ok(Self::Embedded),
            "addr" => Ok(Self::AddressOnly),
            other => Err(format!("{ctx}: unknown field kind {other:?} (expected ro, mut, sub, or addr)")),
        }
    }
}

/// One parsed field inside a schema struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaField {
    pub offset: usize,
    pub offset_expr: Option<String>,
    pub name: String,
    pub kind: FieldKind,
    pub rust_type: Option<String>,
    pub ghidra_name: Option<String>,
    pub ghidra_type: Option<String>,
    pub doc: Option<String>,
    pub comment: Option<String>,
    pub cfg: Option<String>,
    pub analysis_only: bool,
    pub ghidra_omit: bool,
}

/// One parsed struct definition from `docs/game/schema/<module>.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaStruct {
    pub module: String,
    pub name: String,
    pub doc: Option<String>,
    pub size: Option<usize>,
    pub vtable: Option<String>,
    pub analysis_only: bool,
    pub fields: Vec<SchemaField>,
}

/// One parsed vtable slot definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVtableSlot {
    pub offset: usize,
    pub name: String,
    pub rust_const: Option<String>,
    pub rust_omit: bool,
    pub doc: Option<String>,
    pub sig: Option<String>,
    pub rva: Option<u64>,
}

/// One parsed vtable definition (`[vtables.<Name>]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVtable {
    pub module: String,
    pub name: String,
    pub doc: Option<String>,
    pub rva: Option<u64>,
    pub analysis_only: bool,
    pub slots: Vec<SchemaVtableSlot>,
}

/// Complete validated schema bundle across all `docs/game/schema/*.toml` files.
#[derive(Debug, Clone)]
pub struct SchemaBundle {
    pub files: Vec<String>,
    pub structs: BTreeMap<String, SchemaStruct>,
    pub vtables: BTreeMap<String, SchemaVtable>,
    pub overlay: WireOverlay,
}

impl SchemaBundle {
    /// Loads and validates every `*.toml` file under `docs/game/schema/`.
    /// Returns `Ok(None)` if the schema directory does not exist.
    pub fn load(repo: &Path) -> Result<Option<Self>> {
        let dir = repo.join(SCHEMA_DIR);
        if !dir.is_dir() {
            return Ok(None);
        }
        let mut entries: Vec<(String, String)> = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| format!("cannot read entry in {}: {e}", dir.display()))?;
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| format!("non-UTF-8 schema filename {}", path.display()))?.to_string();
            let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            entries.push((stem, text));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        if entries.is_empty() {
            return Ok(None);
        }
        Self::parse_files(&entries).map(Some)
    }

    /// Parses and validates an ordered slice of `(module_name, toml_text)` pairs.
    pub fn parse_files(files: &[(String, String)]) -> Result<Self> {
        let mut file_names = Vec::with_capacity(files.len());
        let mut raw_typedefs: BTreeMap<String, WireType> = BTreeMap::new();
        let mut raw_enums: BTreeMap<String, WireEnum> = BTreeMap::new();
        let mut schema_structs: BTreeMap<String, SchemaStruct> = BTreeMap::new();
        let mut schema_vtables: BTreeMap<String, SchemaVtable> = BTreeMap::new();
        let mut raw_globals: Vec<(String, String, toml::Value)> = Vec::new();
        let mut raw_functions: Vec<(String, String, toml::Value)> = Vec::new();
        let mut all_type_names: BTreeSet<String> = BTreeSet::new();

        for (module, text) in files {
            validate_rust_module_name(module)?;
            let src_label = format!("{SCHEMA_DIR}/{module}.toml");
            file_names.push(module.clone());
            let root: toml::Table = text.parse().map_err(|e| format!("{src_label}: {e}"))?;
            for key in root.keys() {
                if !matches!(key.as_str(), "typedefs" | "enums" | "structs" | "vtables" | "globals" | "functions") {
                    return Err(format!("{src_label}: unknown top-level section [{key}] (expected typedefs, enums, structs, vtables, globals, functions)"));
                }
            }

            // [typedefs]
            if let Some(table) = root.get("typedefs").and_then(toml::Value::as_table) {
                for (name, val) in table {
                    validate_type_name(name, &format!("{src_label} typedef"))?;
                    if !all_type_names.insert(name.clone()) {
                        return Err(format!("{src_label}: duplicate type name {name:?}"));
                    }
                    let target_str = val.as_str().ok_or_else(|| format!("{src_label}: typedef {name:?} must be a type string"))?;
                    let target = parse_type_expr(target_str)?;
                    raw_typedefs.insert(name.clone(), target);
                }
            } else if root.contains_key("typedefs") {
                return Err(format!("{src_label}: [typedefs] must be a table"));
            }

            // [enums.*]
            if let Some(table) = root.get("enums").and_then(toml::Value::as_table) {
                for (name, val) in table {
                    validate_type_name(name, &format!("{src_label} enum"))?;
                    if !all_type_names.insert(name.clone()) {
                        return Err(format!("{src_label}: duplicate type name {name:?}"));
                    }
                    let tbl = val.as_table().ok_or_else(|| format!("{src_label}: [enums.{name}] must be a table"))?;
                    for k in tbl.keys() {
                        if !matches!(k.as_str(), "size" | "values" | "doc") {
                            return Err(format!("{src_label}: [enums.{name}]: unknown key {k:?}"));
                        }
                    }
                    let size = tbl.get("size").and_then(toml::Value::as_integer).ok_or_else(|| format!("{src_label}: [enums.{name}] needs integer size"))?;
                    if !matches!(size, 1 | 2 | 4 | 8) {
                        return Err(format!("{src_label}: [enums.{name}].size must be 1, 2, 4, or 8 (got {size})"));
                    }
                    let vals_tbl =
                        tbl.get("values").and_then(toml::Value::as_table).ok_or_else(|| format!("{src_label}: [enums.{name}] needs a values table"))?;
                    if vals_tbl.is_empty() {
                        return Err(format!("{src_label}: [enums.{name}].values must not be empty"));
                    }
                    let mut values = Vec::with_capacity(vals_tbl.len());
                    for (vname, vnum) in vals_tbl {
                        validate_c_ident(vname, &format!("{src_label}: [enums.{name}].values"))?;
                        let v = vnum.as_integer().ok_or_else(|| format!("{src_label}: [enums.{name}].values.{vname} must be an integer"))?;
                        values.push(WireEnumValue { name: vname.clone(), value: v });
                    }
                    validate_enum_values(name, size as usize, &values)?;
                    values.sort_by(|a, b| a.value.cmp(&b.value).then_with(|| a.name.cmp(&b.name)));
                    raw_enums.insert(name.clone(), WireEnum { name: name.clone(), size: size as usize, values });
                }
            } else if root.contains_key("enums") {
                return Err(format!("{src_label}: [enums] must be a table"));
            }

            // [vtables.*]
            if let Some(table) = root.get("vtables").and_then(toml::Value::as_table) {
                for (name, val) in table {
                    validate_type_name(name, &format!("{src_label} vtable"))?;
                    let vtable_type = format!("{name}_vtable");
                    if !all_type_names.insert(vtable_type) {
                        return Err(format!("{src_label}: duplicate vtable/type name {name:?}"));
                    }
                    let tbl = val.as_table().ok_or_else(|| format!("{src_label}: [vtables.{name}] must be a table"))?;
                    for k in tbl.keys() {
                        if !matches!(k.as_str(), "rva" | "doc" | "analysis_only" | "slots") {
                            return Err(format!("{src_label}: [vtables.{name}]: unknown key {k:?}"));
                        }
                    }
                    let doc = match tbl.get("doc") {
                        None => None,
                        Some(v) => Some(v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].doc must be a string"))?.to_string()),
                    };
                    let rva = match tbl.get("rva") {
                        None => None,
                        Some(v) => {
                            let s = v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].rva must be a hex string"))?;
                            Some(parse_eu4_rva(s, &format!("{src_label}: [vtables.{name}].rva"))?)
                        }
                    };
                    let analysis_only = match tbl.get("analysis_only") {
                        None => false,
                        Some(v) => v.as_bool().ok_or_else(|| format!("{src_label}: [vtables.{name}].analysis_only must be a bool"))?,
                    };
                    let items = tbl.get("slots").and_then(toml::Value::as_array).ok_or_else(|| format!("{src_label}: [vtables.{name}] needs a slots array"))?;
                    if items.is_empty() {
                        return Err(format!("{src_label}: [vtables.{name}].slots must not be empty"));
                    }
                    let mut slots = Vec::with_capacity(items.len());
                    let mut seen_offsets = BTreeSet::new();
                    let mut seen_names = BTreeSet::new();
                    let mut seen_rust_consts = BTreeSet::new();
                    for (idx, item) in items.iter().enumerate() {
                        let stbl = item.as_table().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}] must be an inline table"))?;
                        for k in stbl.keys() {
                            if !matches!(k.as_str(), "slot" | "offset" | "name" | "rust_const" | "rust_omit" | "doc" | "sig" | "rva") {
                                return Err(format!("{src_label}: [vtables.{name}].slots[{idx}]: unknown key {k:?}"));
                            }
                        }
                        let offset = match (stbl.get("slot"), stbl.get("offset")) {
                            (Some(s), None) => {
                                let n = s.as_integer().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].slot must be an integer"))?;
                                if n < 0 {
                                    return Err(format!("{src_label}: [vtables.{name}].slots[{idx}].slot must be non-negative"));
                                }
                                (n as usize).checked_mul(PTR_SIZE).ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].slot overflows"))?
                            }
                            (None, Some(o)) => {
                                let off = o.as_integer().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].offset must be an integer"))?;
                                if off < 0 || !(off as usize).is_multiple_of(PTR_SIZE) {
                                    return Err(format!("{src_label}: [vtables.{name}].slots[{idx}].offset must be a non-negative multiple of 8"));
                                }
                                off as usize
                            }
                            _ => {
                                return Err(format!("{src_label}: [vtables.{name}].slots[{idx}] must specify exactly one of `slot` or `offset`"));
                            }
                        };
                        if offset.checked_add(PTR_SIZE).is_none_or(|end| end > MAX_TYPE_BYTES) {
                            return Err(format!("{src_label}: [vtables.{name}].slots[{idx}] offset {offset:#x} exceeds maximum"));
                        }
                        if !seen_offsets.insert(offset) {
                            return Err(format!("{src_label}: [vtables.{name}] has duplicate slot at offset {offset:#x}"));
                        }
                        let sname = stbl
                            .get("name")
                            .and_then(toml::Value::as_str)
                            .ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}] needs string name"))?;
                        validate_c_ident(sname, &format!("{src_label}: [vtables.{name}].slots[{idx}]"))?;
                        if !seen_names.insert(sname.to_string()) {
                            return Err(format!("{src_label}: [vtables.{name}] has duplicate slot name {sname:?}"));
                        }
                        let rust_const = match stbl.get("rust_const") {
                            None => None,
                            Some(v) => {
                                let rc = v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].rust_const must be a string"))?;
                                validate_field_ident(rc, false, &format!("{src_label}: [vtables.{name}].slots[{idx}].rust_const"))?;
                                Some(rc.to_string())
                            }
                        };
                        let rust_omit = match stbl.get("rust_omit") {
                            None => false,
                            Some(v) => v.as_bool().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].rust_omit must be a bool"))?,
                        };
                        if rust_omit && rust_const.is_some() {
                            return Err(format!("{src_label}: [vtables.{name}].slots[{idx}]: rust_omit cannot be combined with rust_const"));
                        }
                        if !analysis_only && !rust_omit {
                            let cname = rust_const.clone().unwrap_or_else(|| sname.to_ascii_uppercase());
                            validate_field_ident(&cname, false, &format!("{src_label}: [vtables.{name}].slots[{idx}]"))?;
                            if matches!(cname.as_str(), "SIZE" | "MIN_SIZE") {
                                return Err(format!("{src_label}: [vtables.{name}].slots[{idx}]: constant name {cname:?} conflicts with NativeObject associated constants (set rust_const = \"..._SLOT\")"));
                            }
                            if !seen_rust_consts.insert(cname.clone()) {
                                return Err(format!("{src_label}: [vtables.{name}] has duplicate Rust slot constant {cname:?}"));
                            }
                        }
                        let sdoc = match stbl.get("doc") {
                            None => None,
                            Some(v) => Some(v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].doc must be a string"))?.to_string()),
                        };
                        let sig = match stbl.get("sig") {
                            None => None,
                            Some(v) => Some(v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].sig must be a string"))?.to_string()),
                        };
                        let slot_rva = match stbl.get("rva") {
                            None => None,
                            Some(v) => {
                                let s = v.as_str().ok_or_else(|| format!("{src_label}: [vtables.{name}].slots[{idx}].rva must be a hex string"))?;
                                Some(parse_eu4_rva(s, &format!("{src_label}: [vtables.{name}].slots[{idx}].rva"))?)
                            }
                        };
                        slots.push(SchemaVtableSlot { offset, name: sname.to_string(), rust_const, rust_omit, doc: sdoc, sig, rva: slot_rva });
                    }
                    slots.sort_by_key(|s| s.offset);
                    schema_vtables.insert(name.clone(), SchemaVtable { module: module.clone(), name: name.clone(), doc, rva, analysis_only, slots });
                }
            } else if root.contains_key("vtables") {
                return Err(format!("{src_label}: [vtables] must be a table"));
            }

            // [structs.*]
            if let Some(table) = root.get("structs").and_then(toml::Value::as_table) {
                for (name, val) in table {
                    validate_type_name(name, &format!("{src_label} struct"))?;
                    if !all_type_names.insert(name.clone()) {
                        return Err(format!("{src_label}: duplicate type name {name:?}"));
                    }
                    let tbl = val.as_table().ok_or_else(|| format!("{src_label}: [structs.{name}] must be a table"))?;
                    for k in tbl.keys() {
                        if !matches!(k.as_str(), "doc" | "size" | "vtable" | "analysis_only" | "fields") {
                            return Err(format!("{src_label}: [structs.{name}]: unknown key {k:?}"));
                        }
                    }
                    let doc = match tbl.get("doc") {
                        None => None,
                        Some(v) => Some(v.as_str().ok_or_else(|| format!("{src_label}: [structs.{name}].doc must be a string"))?.to_string()),
                    };
                    let size = match tbl.get("size") {
                        None => None,
                        Some(v) => {
                            let s = v.as_integer().ok_or_else(|| format!("{src_label}: [structs.{name}].size must be an integer"))?;
                            if s < 0 || (s as usize) > MAX_TYPE_BYTES {
                                return Err(format!("{src_label}: [structs.{name}].size must be in 0..={MAX_TYPE_BYTES:#x}"));
                            }
                            Some(s as usize)
                        }
                    };
                    let vtable = match tbl.get("vtable") {
                        None => None,
                        Some(v) => Some(v.as_str().ok_or_else(|| format!("{src_label}: [structs.{name}].vtable must be a string"))?.to_string()),
                    };
                    let analysis_only = match tbl.get("analysis_only") {
                        None => false,
                        Some(v) => v.as_bool().ok_or_else(|| format!("{src_label}: [structs.{name}].analysis_only must be a bool"))?,
                    };
                    if !analysis_only {
                        validate_rust_struct_name(name, &format!("{src_label}: [structs.{name}]"))?;
                        if size == Some(0) {
                            return Err(format!("{src_label}: [structs.{name}].size must be >= 1 for non-analysis_only structs"));
                        }
                    }

                    let mut fields = Vec::new();
                    if let Some(arr) = tbl.get("fields") {
                        let items = arr.as_array().ok_or_else(|| format!("{src_label}: [structs.{name}].fields must be an array"))?;
                        let mut seen_names = BTreeSet::new();
                        let mut seen_rust_offsets = BTreeSet::new();
                        for (idx, item) in items.iter().enumerate() {
                            let ctx = format!("{src_label}: [structs.{name}].fields[{idx}]");
                            let ftbl = item.as_table().ok_or_else(|| format!("{ctx} must be an inline table"))?;
                            for k in ftbl.keys() {
                                if !matches!(
                                    k.as_str(),
                                    "offset"
                                        | "offset_expr"
                                        | "name"
                                        | "kind"
                                        | "type"
                                        | "ghidra_name"
                                        | "ghidra_type"
                                        | "ghidra_omit"
                                        | "doc"
                                        | "comment"
                                        | "cfg"
                                        | "analysis_only"
                                ) {
                                    return Err(format!("{ctx}: unknown key {k:?}"));
                                }
                            }
                            let offset_i = ftbl.get("offset").and_then(toml::Value::as_integer).ok_or_else(|| format!("{ctx} needs integer offset"))?;
                            if offset_i < 0 || (offset_i as usize) > MAX_TYPE_BYTES {
                                return Err(format!("{ctx}.offset must be in 0..={MAX_TYPE_BYTES:#x}"));
                            }
                            let offset = offset_i as usize;
                            let offset_expr = match ftbl.get("offset_expr") {
                                None => None,
                                Some(v) => {
                                    let s = v.as_str().ok_or_else(|| format!("{ctx}.offset_expr must be a string"))?.trim();
                                    if s.is_empty() {
                                        return Err(format!("{ctx}.offset_expr must not be empty"));
                                    }
                                    Some(s.to_string())
                                }
                            };
                            let fname = ftbl.get("name").and_then(toml::Value::as_str).ok_or_else(|| format!("{ctx} needs string name"))?;
                            let field_analysis_only = match ftbl.get("analysis_only") {
                                None => false,
                                Some(v) => v.as_bool().ok_or_else(|| format!("{ctx}.analysis_only must be a bool"))?,
                            };
                            let is_analysis_only = analysis_only || field_analysis_only;
                            validate_field_ident(fname, is_analysis_only, &ctx)?;
                            if !seen_names.insert(fname.to_string()) {
                                return Err(format!("{src_label}: [structs.{name}] has duplicate field name {fname:?}"));
                            }
                            let kind = match ftbl.get("kind") {
                                None => FieldKind::ReadOnly,
                                Some(v) => FieldKind::parse(v.as_str().ok_or_else(|| format!("{ctx}.kind must be a string"))?, &ctx)?,
                            };
                            if !is_analysis_only && !seen_rust_offsets.insert(offset) {
                                return Err(format!("{src_label}: [structs.{name}] has duplicate Rust field offset {offset:#x}"));
                            }
                            let rust_type = match ftbl.get("type") {
                                None => {
                                    if kind != FieldKind::AddressOnly {
                                        return Err(format!("{ctx} needs string `type` unless kind = \"addr\""));
                                    }
                                    None
                                }
                                Some(v) => {
                                    if kind == FieldKind::AddressOnly {
                                        return Err(format!("{ctx}: kind = \"addr\" must omit `type` (use `ghidra_type` for Ghidra overlay)"));
                                    }
                                    Some(v.as_str().ok_or_else(|| format!("{ctx}.type must be a string"))?.to_string())
                                }
                            };
                            let ghidra_name = match ftbl.get("ghidra_name") {
                                None => None,
                                Some(v) => {
                                    let s = v.as_str().ok_or_else(|| format!("{ctx}.ghidra_name must be a string"))?;
                                    validate_c_ident(s, &format!("{ctx}.ghidra_name"))?;
                                    Some(s.to_string())
                                }
                            };
                            let ghidra_type = match ftbl.get("ghidra_type") {
                                None => None,
                                Some(v) => Some(v.as_str().ok_or_else(|| format!("{ctx}.ghidra_type must be a string"))?.to_string()),
                            };
                            let fdoc = match ftbl.get("doc") {
                                None => None,
                                Some(v) => Some(v.as_str().ok_or_else(|| format!("{ctx}.doc must be a string"))?.to_string()),
                            };
                            let comment = match ftbl.get("comment") {
                                None => None,
                                Some(v) => Some(v.as_str().ok_or_else(|| format!("{ctx}.comment must be a string"))?.to_string()),
                            };
                            let cfg = match ftbl.get("cfg") {
                                None => None,
                                Some(v) => {
                                    let s = v.as_str().ok_or_else(|| format!("{ctx}.cfg must be a string"))?.trim();
                                    if s.is_empty() {
                                        return Err(format!("{ctx}.cfg must not be empty"));
                                    }
                                    Some(s.to_string())
                                }
                            };
                            let ghidra_omit = match ftbl.get("ghidra_omit") {
                                None => false,
                                Some(v) => v.as_bool().ok_or_else(|| format!("{ctx}.ghidra_omit must be a bool"))?,
                            };
                            if ghidra_omit && is_analysis_only {
                                return Err(format!("{ctx}: analysis_only and ghidra_omit cannot both be true"));
                            }
                            if ghidra_omit && (ghidra_type.is_some() || ghidra_name.is_some()) {
                                return Err(format!("{ctx}: ghidra_omit cannot be combined with ghidra_type or ghidra_name"));
                            }
                            fields.push(SchemaField {
                                offset,
                                offset_expr,
                                name: fname.to_string(),
                                kind,
                                rust_type,
                                ghidra_name,
                                ghidra_type,
                                doc: fdoc,
                                comment,
                                cfg,
                                analysis_only: is_analysis_only,
                                ghidra_omit,
                            });
                        }
                    }
                    fields.sort_by(|a, b| a.offset.cmp(&b.offset).then_with(|| a.name.cmp(&b.name)));
                    schema_structs.insert(name.clone(), SchemaStruct { module: module.clone(), name: name.clone(), doc, size, vtable, analysis_only, fields });
                }
            } else if root.contains_key("structs") {
                return Err(format!("{src_label}: [structs] must be a table"));
            }

            // Defer globals and functions until all types across all files are registered.
            if let Some(table) = root.get("globals").and_then(toml::Value::as_table) {
                for (rva_key, val) in table {
                    raw_globals.push((src_label.clone(), rva_key.clone(), val.clone()));
                }
            } else if root.contains_key("globals") {
                return Err(format!("{src_label}: [globals] must be a table"));
            }
            if let Some(table) = root.get("functions").and_then(toml::Value::as_table) {
                for (rva_key, val) in table {
                    raw_functions.push((src_label.clone(), rva_key.clone(), val.clone()));
                }
            } else if root.contains_key("functions") {
                return Err(format!("{src_label}: [functions] must be a table"));
            }
        }

        // Validate Rust-emitted vtable slot constants against their owning struct.
        for (vt_name, vt) in &schema_vtables {
            if vt.analysis_only || vt.slots.iter().all(|s| s.rust_omit) {
                continue;
            }
            let Some(st) = schema_structs.get(vt_name) else {
                return Err(format!(
                    "{SCHEMA_DIR}/{}.toml: [vtables.{vt_name}] emits Rust slot constants without a matching [structs.{vt_name}] (add [structs.{vt_name}] or set analysis_only = true)",
                    vt.module
                ));
            };
            if st.analysis_only {
                return Err(format!(
                    "{SCHEMA_DIR}/{}.toml: [vtables.{vt_name}] cannot emit Rust slot constants because [structs.{vt_name}] is analysis_only (set analysis_only = true on the vtable)",
                    vt.module
                ));
            }
            if st.module != vt.module {
                return Err(format!(
                    "{SCHEMA_DIR}/{}.toml: [vtables.{vt_name}] must live in the same schema file as [structs.{vt_name}] ({SCHEMA_DIR}/{}.toml)",
                    vt.module, st.module
                ));
            }
            let field_consts: BTreeSet<String> = st.fields.iter().filter(|f| !f.analysis_only).map(|f| f.name.to_ascii_uppercase()).collect();
            for slot in &vt.slots {
                if slot.rust_omit {
                    continue;
                }
                let cname = slot.rust_const.clone().unwrap_or_else(|| slot.name.to_ascii_uppercase());
                if field_consts.contains(&cname) {
                    return Err(format!(
                        "{SCHEMA_DIR}/{}.toml: [vtables.{vt_name}].{} constant {cname:?} collides with a field on [structs.{vt_name}] (set rust_const = \"..._SLOT\")",
                        vt.module, slot.name
                    ));
                }
            }
        }

        // Convert every SchemaStruct into a Ghidra RawStruct.
        let mut raw_structs: BTreeMap<String, RawStruct> = BTreeMap::new();
        for (name, st) in &schema_structs {
            let vtable_ptr_type = match &st.vtable {
                Some(vt_name) => {
                    if !schema_vtables.contains_key(vt_name) {
                        return Err(format!("{SCHEMA_DIR}/{}.toml: [structs.{name}].vtable references unknown vtable {vt_name:?}", st.module));
                    }
                    Some(WireType::Pointer { inner: Box::new(WireType::Named { name: format!("{vt_name}_vtable") }) })
                }
                None => None,
            };

            let mut wfields: Vec<WireField> = Vec::new();
            let mut seen_ghidra_names: BTreeSet<String> = BTreeSet::new();
            let mut has_vtable_at_zero = false;
            for f in &st.fields {
                if f.ghidra_omit {
                    continue;
                }
                let ctx = format!("{SCHEMA_DIR}/{}.toml: [structs.{name}].{}", st.module, f.name);
                let gname = match &f.ghidra_name {
                    Some(n) => n.clone(),
                    None => to_c_field_name(&f.name, &ctx)?,
                };
                if f.offset == 0 && vtable_ptr_type.is_some() {
                    if gname != "vtable" {
                        return Err(format!("{ctx}: struct {name} binds vtable at +0x00, conflicting with field {gname:?} at +0x00"));
                    }
                    if f.ghidra_type.is_some() {
                        return Err(format!("{ctx}: struct {name} binds vtable at +0x00; remove conflicting ghidra_type on field \"vtable\""));
                    }
                }
                let wty = if f.offset == 0 && gname == "vtable" && vtable_ptr_type.is_some() {
                    has_vtable_at_zero = true;
                    vtable_ptr_type.clone()
                } else if let Some(gt) = &f.ghidra_type {
                    Some(parse_type_expr(gt).map_err(|e| format!("{ctx}.ghidra_type: {e}"))?)
                } else if f.analysis_only {
                    match &f.rust_type {
                        Some(raw_ty) => Some(parse_type_expr(raw_ty).map_err(|e| format!("{ctx}.type: {e}"))?),
                        None => None,
                    }
                } else {
                    match &f.rust_type {
                        Some(rty) => Some(rust_type_to_wire(rty, &ctx)?),
                        None => None,
                    }
                };
                let Some(ty) = wty else { continue };
                if !seen_ghidra_names.insert(gname.clone()) {
                    return Err(format!("{ctx}: duplicate Ghidra field name {gname:?} in struct {name}"));
                }
                let comment = f.comment.clone().or_else(|| f.doc.as_deref().and_then(first_doc_line));
                wfields.push(WireField { offset: f.offset, name: gname, ty, comment });
            }
            if let Some(vt_ty) = vtable_ptr_type {
                if !has_vtable_at_zero {
                    if !seen_ghidra_names.insert(String::from("vtable")) {
                        return Err(format!(
                            "{SCHEMA_DIR}/{}.toml: [structs.{name}]: auto-inserted +0x00 \"vtable\" collides with another field named \"vtable\"",
                            st.module
                        ));
                    }
                    wfields.insert(0, WireField { offset: 0, name: String::from("vtable"), ty: vt_ty, comment: None });
                }
            }
            raw_structs.insert(name.clone(), RawStruct { explicit_size: st.size, fields: wfields });
        }

        // Validate all named type references across typedefs and structs.
        for (name, target) in &raw_typedefs {
            validate_type_refs(target, &all_type_names, &format!("typedef {name}"))?;
        }
        for (name, st) in &raw_structs {
            for field in &st.fields {
                validate_type_refs(&field.ty, &all_type_names, &format!("struct {name}.{}", field.name))?;
            }
        }

        // Topologically sort typedefs.
        let mut typedef_order = Vec::with_capacity(raw_typedefs.len());
        let mut visiting_td = BTreeSet::new();
        let mut visited_td = BTreeSet::new();
        for name in raw_typedefs.keys() {
            sort_typedef(name, &raw_typedefs, &mut visiting_td, &mut visited_td, &mut typedef_order)?;
        }

        // Compute exact sizes for enums, vtables, typedefs, and structs.
        let mut size_cache: HashMap<String, usize> = HashMap::new();
        for (name, e) in &raw_enums {
            size_cache.insert(name.clone(), e.size);
        }
        for (name, vt) in &schema_vtables {
            let max_end = vt.slots.iter().map(|s| s.offset + PTR_SIZE).max().unwrap_or(PTR_SIZE);
            size_cache.insert(format!("{name}_vtable"), max_end);
        }
        let mut struct_order = Vec::with_capacity(raw_structs.len());
        let mut visited_structs = BTreeSet::new();
        let mut visiting = BTreeSet::new();
        for name in &typedef_order {
            resolve_named_size(name, &raw_typedefs, &raw_structs, &mut size_cache, &mut visiting, &mut struct_order, &mut visited_structs)?;
        }
        for name in raw_structs.keys() {
            resolve_named_size(name, &raw_typedefs, &raw_structs, &mut size_cache, &mut visiting, &mut struct_order, &mut visited_structs)?;
        }

        for name in &typedef_order {
            validate_type_well_formed(&raw_typedefs[name], &size_cache, &format!("typedef {name}"))?;
        }

        // Build topologically ordered WireStructs and check overlaps.
        let mut structs = Vec::with_capacity(raw_structs.len());
        let mut layout_errors = Vec::new();
        for name in struct_order {
            let raw = &raw_structs[&name];
            let mut fields = raw.fields.clone();
            fields.sort_by_key(|f| f.offset);
            let mut furthest: Option<(usize, usize, &str)> = None;
            let mut max_end = 0usize;
            for f in &fields {
                validate_type_well_formed(&f.ty, &size_cache, &format!("struct {name}.{}", f.name))?;
                let fsize = type_size(&f.ty, &size_cache)?;
                if fsize == 0 {
                    layout_errors.push(format!("schema: struct {name}.{} has unsized type (void or 0-byte struct)", f.name));
                    continue;
                }
                let end = f.offset.checked_add(fsize).ok_or_else(|| format!("schema: struct {name}.{} offset overflows", f.name))?;
                if end > MAX_TYPE_BYTES {
                    layout_errors.push(format!("schema: struct {name}.{} end ({end:#x}) exceeds maximum {MAX_TYPE_BYTES:#x}", f.name));
                    continue;
                }
                if let Some((prev_start, prev_end, prev_name)) = furthest {
                    if f.offset < prev_end {
                        layout_errors.push(format!(
                            "schema: struct {name} fields {prev_name:?} ({prev_start:#x}..{prev_end:#x}) and {:?} ({:#x}..{end:#x}) overlap",
                            f.name, f.offset
                        ));
                    }
                }
                if furthest.is_none_or(|(_, prev_end, _)| end > prev_end) {
                    furthest = Some((f.offset, end, &f.name));
                }
                max_end = max_end.max(end);
            }
            let final_size = match raw.explicit_size {
                Some(sz) => {
                    if sz < max_end {
                        layout_errors.push(format!("schema: struct {name}.size ({sz:#x}) is smaller than field end ({max_end:#x})"));
                    }
                    sz
                }
                None => max_end,
            };
            structs.push(WireStruct { name, size: final_size, fields });
        }
        if !layout_errors.is_empty() {
            return Err(layout_errors.join("\n"));
        }

        let typedefs: Vec<WireTypedef> = typedef_order.into_iter().map(|name| WireTypedef { target: raw_typedefs[&name].clone(), name }).collect();
        let enums: Vec<WireEnum> = raw_enums.into_values().collect();
        let typedef_map: HashMap<String, WireType> = typedefs.iter().map(|t| (t.name.clone(), t.target.clone())).collect();

        // Parse and validate vtable slot signatures and optional vtable RVAs.
        let mut seen_symbol_names: BTreeSet<String> = BTreeSet::new();
        let mut seen_rvas: BTreeSet<u64> = BTreeSet::new();
        let mut wire_vtables = Vec::with_capacity(schema_vtables.len());
        for vt in schema_vtables.values() {
            if let Some(rva) = vt.rva {
                if !seen_rvas.insert(rva) {
                    return Err(format!("schema: duplicate RVA {rva:#x} on [vtables.{}]", vt.name));
                }
                let sym = format!("vtable_{}", vt.name);
                if !seen_symbol_names.insert(sym.clone()) {
                    return Err(format!("schema: duplicate symbol name {sym:?}"));
                }
            }
            let mut wslots = Vec::with_capacity(vt.slots.len());
            for slot in &vt.slots {
                let sig_str = slot.sig.as_deref().unwrap_or("void*(void* self)");
                let ctx = format!("{SCHEMA_DIR}/{}.toml: [vtables.{}].{}", vt.module, vt.name, slot.name);
                let parsed = parse_signature(sig_str, &all_type_names, &size_cache, &typedef_map, &ctx)?;
                if parsed.name.is_some() {
                    return Err(format!("{ctx}.sig should omit the function name"));
                }
                wslots.push(WireVtableSlot { offset: slot.offset, name: slot.name.clone(), return_type: parsed.return_type, params: parsed.params });
            }
            let type_name = format!("{}_vtable", vt.name);
            let size = size_cache[&type_name];
            wire_vtables.push(WireVtable { name: vt.name.clone(), type_name, size, rva: vt.rva, slots: wslots });
        }

        // Parse and validate globals and functions across all files.
        let mut globals = Vec::with_capacity(raw_globals.len());
        for (src_label, rva_key, val) in raw_globals {
            let rva = parse_eu4_rva(&rva_key, &format!("{src_label}: [globals]"))?;
            if !seen_rvas.insert(rva) {
                return Err(format!("{src_label}: duplicate RVA {rva:#x} across [globals]/[functions]/[vtables]"));
            }
            let tbl = val.as_table().ok_or_else(|| format!("{src_label}: [globals].{rva_key} must be a table"))?;
            for k in tbl.keys() {
                if !matches!(k.as_str(), "name" | "type") {
                    return Err(format!("{src_label}: [globals].{rva_key}: unknown key {k:?}"));
                }
            }
            let name = tbl.get("name").and_then(toml::Value::as_str).ok_or_else(|| format!("{src_label}: [globals].{rva_key} needs string name"))?;
            validate_c_ident(name, &format!("{src_label}: [globals].{rva_key}"))?;
            if !seen_symbol_names.insert(name.to_string()) {
                return Err(format!("{src_label}: duplicate global/function symbol name {name:?}"));
            }
            let ty_str = tbl.get("type").and_then(toml::Value::as_str).ok_or_else(|| format!("{src_label}: [globals].{rva_key} needs string type"))?;
            let ty = parse_type_expr(ty_str)?;
            validate_type_refs(&ty, &all_type_names, &format!("{src_label}: [globals].{rva_key}"))?;
            validate_type_well_formed(&ty, &size_cache, &format!("{src_label}: [globals].{rva_key}"))?;
            if type_size(&ty, &size_cache)? == 0 {
                return Err(format!("{src_label}: [globals].{rva_key} ({name}) cannot have unsized type"));
            }
            globals.push(WireGlobal { rva, name: name.to_string(), ty });
        }
        globals.sort_by_key(|g| g.rva);

        let mut functions = Vec::with_capacity(raw_functions.len());
        for (src_label, rva_key, val) in raw_functions {
            let rva = parse_eu4_rva(&rva_key, &format!("{src_label}: [functions]"))?;
            if !seen_rvas.insert(rva) {
                return Err(format!("{src_label}: duplicate RVA {rva:#x} across [globals]/[functions]/[vtables]"));
            }
            let tbl = val.as_table().ok_or_else(|| format!("{src_label}: [functions].{rva_key} must be a table"))?;
            for k in tbl.keys() {
                if !matches!(k.as_str(), "name" | "sig") {
                    return Err(format!("{src_label}: [functions].{rva_key}: unknown key {k:?}"));
                }
            }
            let name = tbl.get("name").and_then(toml::Value::as_str).ok_or_else(|| format!("{src_label}: [functions].{rva_key} needs string name"))?;
            validate_c_ident(name, &format!("{src_label}: [functions].{rva_key}"))?;
            if !seen_symbol_names.insert(name.to_string()) {
                return Err(format!("{src_label}: duplicate global/function symbol name {name:?}"));
            }
            let sig_str = tbl.get("sig").and_then(toml::Value::as_str).ok_or_else(|| format!("{src_label}: [functions].{rva_key} needs string sig"))?;
            let parsed_sig = parse_signature(sig_str, &all_type_names, &size_cache, &typedef_map, &format!("{src_label}: [functions].{rva_key}"))?;
            if parsed_sig.name.is_some() {
                return Err(format!("{src_label}: [functions].{rva_key}.sig should omit the function name (set it in `name = ...`)"));
            }
            functions.push(WireFunction { rva, name: name.to_string(), return_type: parsed_sig.return_type, params: parsed_sig.params });
        }
        functions.sort_by_key(|f| f.rva);

        // Validate vtable slot RVAs never collide with data RVAs ([globals] / [vtables]).
        let data_rvas: BTreeSet<u64> = globals.iter().map(|g| g.rva).chain(wire_vtables.iter().filter_map(|v| v.rva)).collect();
        for vt in schema_vtables.values() {
            for slot in &vt.slots {
                if let Some(rva) = slot.rva {
                    if data_rvas.contains(&rva) {
                        return Err(format!("{SCHEMA_DIR}/{}.toml: [vtables.{}].{} rva {rva:#x} collides with a data RVA", vt.module, vt.name, slot.name));
                    }
                }
            }
        }

        let mut overlay = WireOverlay { hash: String::new(), enums, structs, typedefs, vtables: wire_vtables, globals, functions };
        let canonical = serde_json::to_string(&overlay).map_err(|e| format!("failed serializing schema overlay: {e}"))?;
        let mut hasher = crate::saves::Sha256::new();
        hasher.update(canonical.as_bytes());
        overlay.hash = hasher.finish_hex();

        Ok(Self { files: file_names, structs: schema_structs, vtables: schema_vtables, overlay })
    }
}

/// Translates a Rust `native_object!` field type into its equivalent Ghidra [`WireType`].
pub fn rust_type_to_wire(raw: &str, ctx: &str) -> Result<WireType> {
    let s = raw.trim();
    if types::is_primitive(s) {
        return Ok(WireType::Primitive { name: s.to_string() });
    }
    if s == "Tag" {
        return Ok(WireType::Named { name: String::from("Tag") });
    }
    if s == "NativeString" {
        return Ok(WireType::Named { name: String::from("StdString") });
    }
    if s == "NativeMap" {
        return Ok(WireType::Named { name: String::from("StdMap") });
    }
    if let Some(inner) = strip_generic(s, "Option") {
        let inner_ty = rust_type_to_wire(inner, ctx)?;
        return Ok(WireType::Pointer { inner: Box::new(inner_ty) });
    }
    if let Some(inner) = strip_generic(s, "PtrVec").or_else(|| strip_generic(s, "ValVec")).or_else(|| strip_generic(s, "StructVec")) {
        let _ = rust_type_to_wire(inner, ctx)?;
        return Ok(WireType::Named { name: String::from("RawVec") });
    }
    if let Some(inner) = strip_generic(s, "PtrList").or_else(|| strip_generic(s, "ValList")) {
        let _ = rust_type_to_wire(inner, ctx)?;
        return Ok(WireType::Named { name: String::from("List") });
    }
    if let Some(inner) = strip_generic(s, "PtrCArray") {
        let _ = rust_type_to_wire(inner, ctx)?;
        return Ok(WireType::Named { name: String::from("RawCArray") });
    }
    if let Some(inner) = strip_generic(s, "PtrTree") {
        let _ = rust_type_to_wire(inner, ctx)?;
        return Ok(WireType::Named { name: String::from("StdMap") });
    }
    if let Some(args) = strip_generic(s, "InlineArray") {
        let (elem_str, count_str) = split_top_level_comma(args).ok_or_else(|| format!("{ctx}: invalid InlineArray type {s:?}"))?;
        let elem = rust_type_to_wire(elem_str.trim(), ctx)?;
        let count: usize =
            types::parse_int_literal(count_str.trim()).ok_or_else(|| format!("{ctx}: InlineArray length must be an integer literal in {s:?}"))?;
        if count == 0 || count > MAX_TYPE_BYTES {
            return Err(format!("{ctx}: InlineArray length {count} out of range"));
        }
        return Ok(WireType::Array { inner: Box::new(elem), count });
    }
    validate_c_ident(s, ctx)?;
    Ok(WireType::Named { name: s.to_string() })
}

pub(crate) fn strip_generic<'a>(s: &'a str, wrapper: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(wrapper)?.strip_prefix('<')?;
    let inner = rest.strip_suffix('>')?;
    let mut depth = 0usize;
    for ch in inner.chars() {
        match ch {
            '<' => depth += 1,
            '>' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    (depth == 0 && !inner.trim().is_empty()).then_some(inner)
}

pub(crate) fn split_top_level_comma(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}

const NON_RAW_RUST_KEYWORDS: &[&str] = &["crate", "self", "Self", "super"];

fn validate_field_ident(name: &str, analysis_only: bool, ctx: &str) -> Result<()> {
    let bytes = name.as_bytes();
    let ok = !bytes.is_empty() && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') && bytes.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_');
    if !ok || name == "_" {
        return Err(format!("{ctx}: {name:?} is not a valid field identifier"));
    }
    if !analysis_only && NON_RAW_RUST_KEYWORDS.contains(&name) {
        return Err(format!("{ctx}: {name:?} cannot be used as a Rust field identifier"));
    }
    Ok(())
}

fn validate_rust_module_name(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    let ok = !bytes.is_empty()
        && name != "_"
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_');
    if !ok || NON_RAW_RUST_KEYWORDS.contains(&name) || super::codegen::is_rust_keyword(name) {
        return Err(format!("{SCHEMA_DIR}/{name}.toml: filename stem {name:?} is not a valid Rust module name"));
    }
    Ok(())
}

fn validate_rust_struct_name(name: &str, ctx: &str) -> Result<()> {
    if name == "_" || NON_RAW_RUST_KEYWORDS.contains(&name) || super::codegen::is_rust_keyword(name) {
        return Err(format!("{ctx}: {name:?} is a reserved Rust keyword"));
    }
    Ok(())
}

fn to_c_field_name(name: &str, ctx: &str) -> Result<String> {
    if validate_c_ident(name, ctx).is_ok() {
        return Ok(name.to_string());
    }
    let candidate = format!("{name}_");
    validate_c_ident(&candidate, ctx)?;
    Ok(candidate)
}

fn first_doc_line(doc: &str) -> Option<String> {
    doc.lines().map(str::trim).find(|l| !l.is_empty()).map(ToString::to_string)
}
