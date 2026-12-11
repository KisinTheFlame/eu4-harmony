//! Repository-wide static hygiene checks enforced on every `cargo test`.
//!
//! Guards the workspace conventions documented in `AGENTS.md`:
//! - workspace manifest inheritance, centralized external dependency pins, and
//!   synchronized internal `Cargo.lock` versions;
//! - relative Markdown file links across all `*.md` documents;
//! - `docs/adr/YYYY-MM-DD-<decision>.md` naming and `ADR <decision>` citations;
//! - Chinese corner brackets (`「」`/`『』`) in every `*_l_*chinese.yml` file;
//! - LF line endings and absence of unexpected UTF-8 BOMs in source files.

use crate::repo;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const SKIP_DIRS: &[&str] = &[".git", ".cargo", "target", "node_modules", "crash-dumps"];

fn walk_files(root: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(root).unwrap_or_else(|e| panic!("cannot read {}: {e}", root.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("cannot read entry in {}: {e}", root.display()));
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name_str.as_ref()) {
                continue;
            }
            walk_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn rel_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

#[test]
fn workspace_manifests_inherit_settings_and_centralize_external_deps() {
    let root = repo();
    let root_manifest_text = fs::read_to_string(root.join("Cargo.toml")).expect("read root Cargo.toml");
    let root_manifest: toml::Value = toml::from_str(&root_manifest_text).expect("parse root Cargo.toml");

    let workspace = root_manifest.get("workspace").and_then(toml::Value::as_table).expect("[workspace]");
    let members = workspace.get("members").and_then(toml::Value::as_array).expect("[workspace].members");
    let workspace_version = workspace.get("package").and_then(|p| p.get("version")).and_then(toml::Value::as_str).expect("[workspace.package].version");

    let mut member_names = BTreeSet::new();
    let mut violations = Vec::new();

    for member in members {
        let member_dir = member.as_str().expect("member path string");
        let manifest_path = root.join(member_dir).join("Cargo.toml");
        let rel = rel_posix(&root, &manifest_path);
        let text = fs::read_to_string(&manifest_path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        let value: toml::Value = toml::from_str(&text).unwrap_or_else(|e| panic!("cannot parse {rel}: {e}"));

        let pkg = value.get("package").and_then(toml::Value::as_table).unwrap_or_else(|| panic!("{rel} missing [package]"));
        if let Some(name) = pkg.get("name").and_then(toml::Value::as_str) {
            member_names.insert(name.to_string());
        }
        for field in ["version", "edition", "publish", "license"] {
            let inherited = pkg.get(field).and_then(|v| v.get("workspace")).and_then(toml::Value::as_bool) == Some(true);
            if !inherited {
                violations.push(format!("{rel}: [package].{field} must inherit `workspace = true`"));
            }
        }
        let lints_inherited = value.get("lints").and_then(|v| v.get("workspace")).and_then(toml::Value::as_bool) == Some(true);
        if !lints_inherited {
            violations.push(format!("{rel}: [lints] must set `workspace = true`"));
        }

        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(table) = value.get(section).and_then(toml::Value::as_table) else { continue };
            for (dep_name, spec) in table {
                let is_path = spec.get("path").is_some();
                let is_workspace = spec.get("workspace").and_then(toml::Value::as_bool) == Some(true);
                if !is_path && !is_workspace {
                    violations.push(format!("{rel}: [{section}].{dep_name} must use `workspace = true`"));
                }
            }
        }
    }

    let lock_text = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    let lock: toml::Value = toml::from_str(&lock_text).expect("parse Cargo.lock");
    let packages = lock.get("package").and_then(toml::Value::as_array).expect("Cargo.lock [[package]]");
    for pkg in packages {
        if pkg.get("source").is_some() {
            continue;
        }
        let Some(name) = pkg.get("name").and_then(toml::Value::as_str) else { continue };
        if !member_names.contains(name) {
            continue;
        }
        let version = pkg.get("version").and_then(toml::Value::as_str).unwrap_or("<missing>");
        if version != workspace_version {
            violations.push(format!("Cargo.lock: internal package `{name}` has version {version}, expected {workspace_version}"));
        }
    }

    assert!(violations.is_empty(), "workspace manifest hygiene violations:\n  {}", violations.join("\n  "));
}

/// Strips inline backtick code spans from a single Markdown line so code
/// examples like `[x](y)` inside backticks are not parsed as links.
fn strip_inline_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            let ticks = i - start;
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'`' {
                    let close_start = i;
                    while i < bytes.len() && bytes[i] == b'`' {
                        i += 1;
                    }
                    if i - close_start == ticks {
                        closed = true;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            if !closed {
                out.push_str(&line[start..]);
                break;
            }
        } else {
            let ch = line[i..].chars().next().expect("valid utf-8 char");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Extracts `target` from Markdown inline links `[...](target)` on one line
/// (already stripped of inline code).
fn extract_markdown_links(line: &str) -> Vec<String> {
    let mut links = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b']' && i + 1 < bytes.len() && bytes[i + 1] == b'(' {
            let mut j = i + 2;
            let mut depth = 1usize;
            while j < bytes.len() && depth > 0 {
                match bytes[j] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                if depth > 0 {
                    j += 1;
                }
            }
            if depth == 0 {
                let raw = line[i + 2..j].trim();
                // Strip optional title: `path "title"` or `<path> "title"`.
                let target = if let Some(inner) = raw.strip_prefix('<') {
                    inner.split_once('>').map_or(raw, |(p, _)| p)
                } else {
                    raw.split_whitespace().next().unwrap_or("")
                };
                if !target.is_empty() {
                    links.push(target.to_string());
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    links
}

#[test]
fn markdown_relative_links_resolve_to_existing_files() {
    let root = repo();
    let mut files = Vec::new();
    walk_files(&root, &mut files);
    let mut broken = Vec::new();

    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let rel = rel_posix(&root, &path);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        let parent = path.parent().expect("markdown parent dir");
        let mut in_fence = false;

        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let cleaned = strip_inline_code(line);
            for target in extract_markdown_links(&cleaned) {
                if target.starts_with('#')
                    || target.starts_with("http://")
                    || target.starts_with("https://")
                    || target.starts_with("mailto:")
                    || target.starts_with("file://")
                {
                    continue;
                }
                let file_part = target.split('#').next().unwrap_or("").split('?').next().unwrap_or("");
                if file_part.is_empty() {
                    continue;
                }
                let resolved = parent.join(file_part);
                if !resolved.exists() {
                    broken.push(format!("{rel}:{}: broken link `{target}`", idx + 1));
                }
            }
        }
    }

    assert!(broken.is_empty(), "broken relative Markdown links:\n  {}", broken.join("\n  "));
}

fn is_valid_adr_filename(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".md")?;
    let bytes = stem.as_bytes();
    if bytes.len() < 12 {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| bytes[r].iter().all(u8::is_ascii_digit);
    if !digits(0..4) || bytes[4] != b'-' || !digits(5..7) || bytes[7] != b'-' || !digits(8..10) || bytes[10] != b'-' {
        return None;
    }
    let slug = &stem[11..];
    if slug.is_empty() || slug.bytes().next().is_none_or(|b| !b.is_ascii_lowercase()) {
        return None;
    }
    if !slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return None;
    }
    Some(slug)
}

#[test]
fn adr_filenames_and_citations_are_valid() {
    let root = repo();
    let adr_dir = root.join("docs").join("adr");
    let mut slugs = BTreeSet::new();
    let mut violations = Vec::new();

    for entry in fs::read_dir(&adr_dir).expect("read docs/adr") {
        let entry = entry.expect("adr entry");
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        match is_valid_adr_filename(&name) {
            Some(slug) => {
                if !slugs.insert(slug.to_string()) {
                    violations.push(format!("docs/adr/{name}: duplicate ADR decision slug `{slug}`"));
                }
            }
            None => violations.push(format!("docs/adr/{name}: must match `YYYY-MM-DD-<decision>.md` with a lowercase slug")),
        }
    }
    assert!(!slugs.is_empty(), "no ADRs found in docs/adr");

    let mut files = Vec::new();
    walk_files(&root, &mut files);
    for path in files {
        let ext = path.extension().and_then(|e| e.to_str());
        if !matches!(ext, Some("md" | "rs")) {
            continue;
        }
        let rel = rel_posix(&root, &path);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        for (idx, line) in text.lines().enumerate() {
            let bytes = line.as_bytes();
            let mut pos = 0;
            while let Some(found) = line[pos..].find("ADR ") {
                let start = pos + found;
                let prev_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
                let slug_start = start + 4;
                pos = slug_start;
                if !prev_ok || slug_start >= bytes.len() {
                    continue;
                }
                let first = bytes[slug_start];
                if !first.is_ascii_lowercase() {
                    continue;
                }
                let mut end = slug_start;
                while end < bytes.len() && (bytes[end].is_ascii_lowercase() || bytes[end].is_ascii_digit() || bytes[end] == b'-') {
                    end += 1;
                }
                let slug = &line[slug_start..end];
                // Real ADR decision slugs are multi-word kebab-case (e.g. `framework-succeeds-or-fails-as-a-whole`),
                // whereas prose like "ADR files" or "ADR naming" is a single English word.
                if slug.contains('-') && !slugs.contains(slug) {
                    violations.push(format!("{rel}:{}: unknown ADR citation `ADR {slug}`", idx + 1));
                }
                pos = end;
            }
        }
    }

    assert!(violations.is_empty(), "ADR naming/citation violations:\n  {}", violations.join("\n  "));
}

#[test]
fn every_chinese_localisation_file_uses_corner_brackets() {
    let root = repo();
    let mut files = Vec::new();
    walk_files(&root, &mut files);
    let mut violations = Vec::new();

    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !name.ends_with("_l_simp_chinese.yml") && !name.ends_with("_l_trad_chinese.yml") {
            continue;
        }
        let rel = rel_posix(&root, &path);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "l_simp_chinese:" || trimmed == "l_trad_chinese:" {
                continue;
            }
            let Some(first_quote) = trimmed.find('"') else { continue };
            let Some(last_quote) = trimmed.rfind('"') else { continue };
            if last_quote <= first_quote {
                continue;
            }
            let value = &trimmed[first_quote + 1..last_quote];
            if value.chars().any(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')) {
                violations.push(format!("{rel}:{}: uses single/double quotes instead of 「」/『』: {value}", idx + 1));
            }
        }
    }

    assert!(violations.is_empty(), "Chinese localisation quote violations:\n  {}", violations.join("\n  "));
}

#[test]
fn source_files_have_lf_endings_and_no_unexpected_utf8_bom() {
    let root = repo();
    let mut files = Vec::new();
    walk_files(&root, &mut files);
    let mut violations = Vec::new();

    for path in files {
        let rel = rel_posix(&root, &path);
        // Third-party vendored files and intentional BOM test fixtures keep their original bytes.
        if rel.starts_with("core/native-sys/vendor/") || rel.starts_with("xtask/src/scenario/mods/qa-cjk-utf8/") {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(ext, "rs" | "toml" | "md" | "lua" | "bbcode" | "json" | "yml" | "yaml" | "cpp" | "h" | "asm") {
            continue;
        }
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
        if bytes.contains(&b'\r') {
            violations.push(format!("{rel}: contains CR/CRLF line endings (use LF)"));
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let is_eu4_loc = ext == "yml" && name.contains("_l_");
        if !is_eu4_loc && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            violations.push(format!("{rel}: unexpected UTF-8 BOM"));
        }
    }

    assert!(violations.is_empty(), "source encoding hygiene violations:\n  {}", violations.join("\n  "));
}
