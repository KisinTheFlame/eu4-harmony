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
    fn repo_schema_is_valid_and_generated_code_is_in_sync() {
        let root = repo();
        if let Some(bundle) = SchemaBundle::load(&root).expect("docs/game/schema/*.toml must parse and validate cleanly") {
            codegen::check_generated_sync(&root, &bundle).expect("generated native objects must match docs/game/schema/");
        }
    }
}
