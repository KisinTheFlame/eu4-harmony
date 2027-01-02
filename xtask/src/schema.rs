//! Unified game schema management (`cargo xtask schema`).
//!
//! `docs/game/schema/*.toml` is the single source of truth for verified game
//! struct layouts, enums, typedefs, vtables, globals, and function signatures.
//! It drives both:
//! - generated `native_object!` Rust definitions in `core/native/src/objects/generated/`;
//! - the in-memory Ghidra type/vtable/symbol overlay used by `cargo xtask decompile`.
pub mod codegen;
pub mod model;

use crate::decompile::types::WireOverlay;
use crate::{repo, Result};
use model::SchemaBundle;
use std::path::Path;

const USAGE: &str = "\
usage:
  cargo xtask schema gen      generate core/native/src/objects/generated/*.rs from docs/game/schema/*.toml
  cargo xtask schema check    validate docs/game/schema/*.toml and verify generated Rust code is in sync
  cargo xtask schema stats    print counts of structs, fields, vtables, globals, and functions";

pub fn run(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("check");
    if args.len() > 1 {
        return Err(format!("unexpected extra arguments to `schema {sub}`\n{USAGE}"));
    }
    let root = repo();
    match sub {
        "gen" => {
            let bundle = load_required(&root)?;
            let (written, removed) = codegen::write_generated_files(&root, &bundle)?;
            println!(
                "schema gen: {} schema file(s), {} structs ({} Rust handles), {} vtables; wrote {} file(s), removed {} stale file(s)",
                bundle.files.len(),
                bundle.structs.len(),
                bundle.structs.values().filter(|s| !s.analysis_only).count(),
                bundle.vtables.len(),
                written,
                removed,
            );
            Ok(())
        }
        "check" => {
            let bundle = load_required(&root)?;
            codegen::check_generated_sync(&root, &bundle)?;
            println!(
                "schema check ok: {} files, {} structs, {} vtables, {} globals, {} functions (generated Rust in sync)",
                bundle.files.len(),
                bundle.structs.len(),
                bundle.vtables.len(),
                bundle.overlay.globals.len(),
                bundle.overlay.functions.len(),
            );
            Ok(())
        }
        "stats" => {
            let bundle = load_required(&root)?;
            let rust_structs = bundle.structs.values().filter(|s| !s.analysis_only).count();
            let analysis_structs = bundle.structs.len() - rust_structs;
            let rust_fields: usize = bundle.structs.values().flat_map(|s| &s.fields).filter(|f| !f.analysis_only).count();
            let analysis_fields: usize = bundle.structs.values().flat_map(|s| &s.fields).filter(|f| f.analysis_only).count();
            let vtable_slots: usize = bundle.vtables.values().map(|v| v.slots.len()).sum();
            println!("schema dir:       {}", model::SCHEMA_DIR);
            println!("files:            {} ({})", bundle.files.len(), bundle.files.join(", "));
            println!("structs:          {} ({rust_structs} native_object!, {analysis_structs} analysis_only)", bundle.structs.len());
            println!("fields:           {} ({rust_fields} Rust, {analysis_fields} analysis_only)", rust_fields + analysis_fields);
            println!("enums:            {}", bundle.overlay.enums.len());
            println!("typedefs:         {}", bundle.overlay.typedefs.len());
            println!("vtables:          {} ({vtable_slots} slots)", bundle.vtables.len());
            println!("globals:          {}", bundle.overlay.globals.len());
            println!("functions:        {}", bundle.overlay.functions.len());
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown schema subcommand {other:?}\n{USAGE}")),
    }
}

/// Loads `docs/game/schema/*.toml` into a [`WireOverlay`] for `cargo xtask decompile`.
pub fn load_wire_overlay(repo_root: &Path) -> Result<Option<WireOverlay>> {
    Ok(SchemaBundle::load(repo_root)?.map(|b| b.overlay))
}

fn load_required(repo_root: &Path) -> Result<SchemaBundle> {
    SchemaBundle::load(repo_root)?.ok_or_else(|| format!("no schema files found under {}", model::SCHEMA_DIR))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decompile::types::WireType;

    #[test]
    fn parses_multi_file_schema_with_vtables_and_generates_rust_and_overlay() {
        let common = r#"
[structs.StdString]
size = 0x20
analysis_only = true
fields = [
  { offset = 0x00, name = "buf", type = "u8[16]" },
  { offset = 0x10, name = "len", type = "usize" },
  { offset = 0x18, name = "cap", type = "usize" },
]

[structs.Tag]
size = 0x08
analysis_only = true
fields = [
  { offset = 0x00, name = "letters", type = "char[4]" },
  { offset = 0x04, name = "index", type = "i16" },
  { offset = 0x06, name = "kind", type = "u8" },
  { offset = 0x07, name = "valid", type = "u8" },
]
"#;
        let sample = r#"
[vtables.Widget]
rva = "0x1c80720"
slots = [
  { slot = 0, name = "dtor", sig = "void(Widget* self, u32 flags)" },
  { offset = 0x40, name = "is_ready", sig = "bool(Widget* self)" },
]

[structs.Widget]
doc = "A test widget."
vtable = "Widget"
fields = [
  { offset = 0x08, name = "name", kind = "sub", type = "NativeString", doc = "Widget name." },
  { offset = 0x28, name = "owner", type = "Tag" },
  { offset = 0x30, name = "return", kind = "mut", type = "bool", ghidra_name = "return_flag" },
  { offset = 0x38, name = "parent", type = "Option<Widget>" },
  { offset = 0x40, name = "raw_tail", kind = "addr" },
]
"#;
        let bundle = SchemaBundle::parse_files(&[(String::from("common"), common.into()), (String::from("sample"), sample.into())]).unwrap();

        // Vtable overlay built and bound to Widget+0x00 automatically.
        assert_eq!(bundle.overlay.vtables.len(), 1);
        assert_eq!(bundle.overlay.vtables[0].type_name, "Widget_vtable");
        assert_eq!(bundle.overlay.vtables[0].size, 0x48);
        assert_eq!(bundle.overlay.symbol_rvas().get("vtable_Widget"), Some(&0x1c80720));

        let widget = bundle.overlay.structs.iter().find(|s| s.name == "Widget").unwrap();
        assert_eq!(widget.fields[0].offset, 0);
        assert_eq!(widget.fields[0].name, "vtable");
        assert_eq!(widget.fields[0].ty, WireType::Pointer { inner: Box::new(WireType::Named { name: String::from("Widget_vtable") }) });
        assert_eq!(widget.fields[3].name, "return_flag");

        // Rust codegen produces valid `native_object!` with `r#return` and minimal imports.
        let rendered = codegen::render_generated_files(&bundle);
        assert!(rendered.contains_key("mod.rs"));
        assert!(!rendered.contains_key("common.rs"), "analysis_only-only module should not emit Rust");
        let rs = &rendered["sample.rs"];
        assert!(rs.contains("use crate::{layout::NativeString, objects::campaign::Tag};"), "{rs}");
        assert!(rs.contains("sub name: NativeString @ 0x08,"), "{rs}");
        assert!(rs.contains("mut r#return: bool @ 0x30,"), "{rs}");
        assert!(rs.contains("addr raw_tail @ 0x40,"), "{rs}");
    }

    #[test]
    fn rejects_unknown_vtable_or_misaligned_vtable_slot() {
        let bad_ref = "[structs.A]\nvtable = \"Missing\"\nfields = []\n";
        assert!(SchemaBundle::parse_files(&[(String::from("a"), bad_ref.into())]).unwrap_err().contains("unknown vtable"));

        let bad_slot = "[vtables.A]\nslots = [{ offset = 0x04, name = \"f\" }]\n";
        assert!(SchemaBundle::parse_files(&[(String::from("a"), bad_slot.into())]).unwrap_err().contains("multiple of 8"));
    }

    #[test]
    fn rejects_invalid_vtable_slot0_duplicate_ghidra_names_and_bad_idents() {
        let slot0_non_vtable = r#"
[vtables.A]
slots = [{ offset = 0x00, name = "dtor" }]
[structs.A]
size = 0x10
vtable = "A"
fields = [{ offset = 0x00, name = "header", kind = "ro", type = "u64" }]
"#;
        assert!(SchemaBundle::parse_files(&[(String::from("a"), slot0_non_vtable.into())])
            .unwrap_err()
            .contains("binds vtable at +0x00, conflicting with field"));

        let slot0_bad_type = r#"
[vtables.A]
slots = [{ offset = 0x00, name = "dtor" }]
[structs.A]
size = 0x10
vtable = "A"
fields = [{ offset = 0x00, name = "vtable", kind = "ro", type = "u64", ghidra_type = "u64" }]
"#;
        assert!(SchemaBundle::parse_files(&[(String::from("a"), slot0_bad_type.into())]).unwrap_err().contains("remove conflicting ghidra_type"));

        let dup_ghidra = r#"
[structs.A]
size = 0x10
fields = [
    { offset = 0x00, name = "a", kind = "ro", type = "u32", ghidra_name = "same" },
    { offset = 0x04, name = "b", kind = "ro", type = "u32", ghidra_name = "same" },
]
"#;
        assert!(SchemaBundle::parse_files(&[(String::from("a"), dup_ghidra.into())]).unwrap_err().contains("duplicate Ghidra field name"));

        let reserved_ident = "[structs.A]\nsize = 0x08\nfields = [{ offset = 0x00, name = \"crate\", kind = \"ro\", type = \"u32\" }]\n";
        let reserved_err = SchemaBundle::parse_files(&[(String::from("a"), reserved_ident.into())]).unwrap_err();
        assert!(reserved_err.contains("reserved") || reserved_err.contains("cannot"), "{reserved_err}");

        let zero_size_rust = "[structs.A]\nsize = 0\nfields = []\n";
        let zero_err = SchemaBundle::parse_files(&[(String::from("a"), zero_size_rust.into())]).unwrap_err();
        assert!(zero_err.contains("size"), "{zero_err}");
    }

    #[test]
    fn codegen_handles_common_reexports_and_cfg_scoped_imports() {
        let common = r#"
[structs.MemoryStream]
size = 0x10
fields = [{ offset = 0x00, name = "flag", kind = "ro", type = "u32" }]
"#;
        let sample = r#"
[structs.Extra]
size = 0x08
fields = [{ offset = 0x00, name = "x", kind = "ro", type = "u32" }]

[structs.Holder]
size = 0x20
fields = [
    { offset = 0x00, name = "stream", kind = "ro", type = "Option<MemoryStream>" },
    { offset = 0x08, name = "dev_only", kind = "ro", type = "Option<Extra>", cfg = "feature = \"dev\"" },
]
"#;
        let extra_mod = r#"
[structs.Other]
size = 0x10
fields = [
    { offset = 0x00, name = "dev_extra", kind = "ro", type = "Option<Extra>", cfg = "feature = \"dev\"" },
]
"#;
        let bundle = SchemaBundle::parse_files(&[
            (String::from("common"), common.into()),
            (String::from("sample"), sample.into()),
            (String::from("other"), extra_mod.into()),
        ])
        .expect("parse");
        let rendered = codegen::render_generated_files(&bundle);
        assert!(rendered["sample.rs"].contains("use crate::objects::MemoryStream;"), "{}", rendered["sample.rs"]);
        assert!(!rendered["sample.rs"].contains("objects::common::"), "common types should be imported from crate::objects::<Name>: {}", rendered["sample.rs"]);
        assert!(rendered["other.rs"].contains("#[cfg(feature = \"dev\")]\nuse crate::objects::sample::Extra;"), "{}", rendered["other.rs"]);
    }

    #[test]
    fn codegen_emits_vtable_slot_consts_and_rejects_collisions() {
        let ok_toml = r#"
[vtables.Thing]
slots = [
    { offset = 0x00, name = "dtor", rust_omit = true },
    { offset = 0x08, name = "ping", doc = "Ping slot." },
    { offset = 0x10, name = "size", rust_const = "SIZE_SLOT" },
]
[structs.Thing]
size = 0x18
vtable = "Thing"
fields = [{ offset = 0x08, name = "flag", kind = "ro", type = "u32" }]
"#;
        let bundle = SchemaBundle::parse_files(&[(String::from("sample"), ok_toml.into())]).expect("parse");
        let rendered = codegen::render_generated_files(&bundle);
        let rs = &rendered["sample.rs"];
        assert!(rs.contains("impl Thing {\n    /// Ping slot.\n    pub const PING: usize = 0x08;\n    pub const SIZE_SLOT: usize = 0x10;\n}"), "{rs}");
        assert!(!rs.contains("DTOR"), "{rs}");

        let collision = r#"
[vtables.Thing]
slots = [{ offset = 0x08, name = "flag" }]
[structs.Thing]
vtable = "Thing"
fields = [{ offset = 0x08, name = "flag", kind = "ro", type = "u32" }]
"#;
        assert!(SchemaBundle::parse_files(&[(String::from("sample"), collision.into())]).unwrap_err().contains("collides with a field"));

        let orphan = "[vtables.Ghost]\nslots = [{ offset = 0x00, name = \"dtor\" }]\n";
        assert!(SchemaBundle::parse_files(&[(String::from("sample"), orphan.into())]).unwrap_err().contains("without a matching [structs.Ghost]"));
    }

    #[test]
    fn repo_schema_is_valid_and_generated_code_is_in_sync() {
        let root = repo();
        let bundle =
            SchemaBundle::load(&root).expect("docs/game/schema/*.toml must parse and validate cleanly").expect("expected docs/game/schema/*.toml to exist");
        codegen::check_generated_sync(&root, &bundle).expect("generated native objects must match docs/game/schema/");
    }

    #[test]
    #[ignore = "needs the installed game"]
    fn schema_vtables_match_installed_game() {
        let root = repo();
        let bundle = SchemaBundle::load(&root).expect("docs/game/schema/*.toml must parse").expect("expected docs/game/schema/*.toml");
        let game = crate::game::dir().expect("installed EU4 folder");
        let exe_path = game.join("eu4.exe");
        let bytes = std::fs::read(&exe_path).expect("read eu4.exe");
        let pe = eu4_harmony_analysis::PeImage::from_file(bytes).expect("parse eu4.exe");
        let (image_base, _) = crate::decompile::read_pe_image_bounds(&exe_path).expect("PE image base");

        let mut mismatches = Vec::new();
        for vt in bundle.vtables.values() {
            let Some(vt_rva) = vt.rva else { continue };
            for slot in &vt.slots {
                let Some(expected_fn_rva) = slot.rva else { continue };
                let slot_rva = u32::try_from(vt_rva + slot.offset as u64).expect("slot RVA u32");
                match pe.at(slot_rva, 8) {
                    Some(raw) => {
                        let ptr = u64::from_le_bytes(raw.try_into().unwrap());
                        let actual_rva = ptr.wrapping_sub(image_base);
                        if actual_rva != expected_fn_rva {
                            mismatches.push(format!(
                                "[vtables.{}].{} (+{:#x} @ {:#x}): expected {expected_fn_rva:#x}, eu4.exe has {actual_rva:#x}",
                                vt.name, slot.name, slot.offset, slot_rva
                            ));
                        }
                    }
                    None => mismatches.push(format!("[vtables.{}].{} (+{:#x}): slot RVA {slot_rva:#x} out of bounds", vt.name, slot.name, slot.offset)),
                }
            }
        }
        assert!(mismatches.is_empty(), "schema vtable slot RVA mismatches against eu4.exe:\n  {}", mismatches.join("\n  "));
    }
}
