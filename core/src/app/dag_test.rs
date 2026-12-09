//! Static architecture guard for the top-level submodule DAG of
//! `eu4-harmony-core`.
//!
//! Enforces:
//! 1. Every file or directory directly under `core/src/` (other than `lib.rs`)
//!    is registered as an explicit DAG node.
//! 2. The declared production dependency graph is strictly acyclic.
//! 3. Production code in each node only imports `crate::<target>`,
//!    `eu4_harmony_core_<target>`, or `super::`-relative paths to sibling
//!    top-level nodes from its declared allowed dependency list (unit tests are relaxed).
//! 4. Production modules under `capabilities/game/`, `session/`, and
//!    `interface/` form strictly acyclic internal dependency graphs.
//! 5. `lib.rs` keeps all top-level submodules private (`mod`, never `pub mod`).
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Explicit allowed dependency list for each of the 4 in-crate production DAG
/// nodes under `core/src/` (dependencies may name either another in-crate node
/// or an extracted `core/*` crate registered in [`EXTRACTED_CRATE_DAG`]).
const PRODUCTION_DAG: &[(&str, &[&str])] = &[
    ("capabilities", &["base", "native", "render", "session", "interface", "world"]),
    ("lua", &["base", "interface", "session", "capabilities"]),
    ("remote", &["base", "capabilities"]),
    (
        "app",
        &[
            "base",
            "fonts",
            "native",
            "text",
            "render",
            "repairs",
            "speed",
            "tweaks",
            "session",
            "interface",
            "world",
            "capabilities",
            "lua",
            "remote",
            "framework_ui",
            "dev",
        ],
    ),
];

/// Test-only node allowed dependencies.
const FAKE_GAME_ALLOWED: &[&str] = &["base", "native", "render", "session", "world", "capabilities", "remote"];

fn src_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn is_test_only_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs" || name.ends_with("_test.rs") || name.ends_with("_tests.rs") || path.components().any(|c| c.as_os_str() == "tests")
}

/// Strips comments, string/char literals, and `#[cfg(test)]`-gated items/blocks
/// so only production Rust tokens remain.
fn strip_non_production(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut cleaned = Vec::with_capacity(len);
    let mut i = 0;
    while i < len {
        // Line comment.
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment.
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        cleaned.push(b'\n');
                    }
                    i += 1;
                }
            }
            cleaned.push(b' ');
            continue;
        }
        // Raw string literal: r"..." or r#"..."# (and br"..." / br#"..."#).
        let raw_start = if bytes[i] == b'r' {
            Some(i + 1)
        } else if i + 1 < len && bytes[i] == b'b' && bytes[i + 1] == b'r' {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let prev_ident = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_ident {
                let mut hashes = 0usize;
                while j < len && bytes[j] == b'#' {
                    hashes += 1;
                    j += 1;
                }
                if j < len && bytes[j] == b'"' {
                    j += 1;
                    while j < len {
                        if bytes[j] == b'"' {
                            let mut k = 0;
                            while k < hashes && j + 1 + k < len && bytes[j + 1 + k] == b'#' {
                                k += 1;
                            }
                            if k == hashes {
                                j += 1 + hashes;
                                break;
                            }
                        }
                        if bytes[j] == b'\n' {
                            cleaned.push(b'\n');
                        }
                        j += 1;
                    }
                    cleaned.extend_from_slice(b"\"\"");
                    i = j;
                    continue;
                }
            }
        }
        // Normal string literal.
        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    cleaned.push(b'\n');
                }
                i += 1;
            }
            cleaned.extend_from_slice(b"\"\"");
            continue;
        }
        // Character literal (not a lifetime like `'a`).
        if bytes[i] == b'\'' {
            if i + 2 < len && bytes[i + 1] == b'\\' {
                let mut j = i + 2;
                while j < len && bytes[j] != b'\'' && bytes[j] != b'\n' {
                    j += 1;
                }
                if j < len && bytes[j] == b'\'' {
                    cleaned.extend_from_slice(b"''");
                    i = j + 1;
                    continue;
                }
            } else if i + 2 < len && bytes[i + 2] == b'\'' {
                cleaned.extend_from_slice(b"''");
                i += 3;
                continue;
            }
        }
        cleaned.push(bytes[i]);
        i += 1;
    }

    // Remove `#[cfg(test)]` attributes and the single item/block/statement each governs.
    let clen = cleaned.len();
    let mut out = Vec::with_capacity(clen);
    let mut pos = 0;
    while pos < clen {
        if cleaned[pos..].starts_with(b"#[cfg(test)]") {
            pos += b"#[cfg(test)]".len();
            // Skip whitespace and any stacked attributes on the same item.
            loop {
                while pos < clen && cleaned[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                if cleaned[pos..].starts_with(b"#[") {
                    let mut b = 0usize;
                    while pos < clen {
                        if cleaned[pos] == b'[' {
                            b += 1;
                        } else if cleaned[pos] == b']' {
                            b -= 1;
                            if b == 0 {
                                pos += 1;
                                break;
                            }
                        }
                        pos += 1;
                    }
                    continue;
                }
                break;
            }
            // Skip the governed item: up to matching `}` or `;` at brace depth 0.
            let mut depth = 0usize;
            let mut saw_brace = false;
            while pos < clen {
                match cleaned[pos] {
                    b'{' => {
                        saw_brace = true;
                        depth += 1;
                        pos += 1;
                    }
                    b'}' => {
                        pos += 1;
                        if depth > 0 {
                            depth -= 1;
                            if saw_brace && depth == 0 {
                                break;
                            }
                        }
                    }
                    b';' if !saw_brace && depth == 0 => {
                        pos += 1;
                        break;
                    }
                    _ => pos += 1,
                }
            }
            out.push(b' ');
            continue;
        }
        out.push(cleaned[pos]);
        pos += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Extracts every identifier immediately following `prefix` (either `prefix<ident>`
/// or top-level entries inside `prefix{ ... }`) in already-cleaned Rust source.
fn prefixed_targets(code: &str, prefix: &[u8]) -> BTreeSet<String> {
    let mut targets = BTreeSet::new();
    let bytes = code.as_bytes();
    let len = bytes.len();
    let plen = prefix.len();
    let mut i = 0;
    while i + plen <= len {
        if &bytes[i..i + plen] == prefix && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let mut j = i + plen;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && bytes[j] == b'{' {
                // Parse top-level comma-separated segments inside `{ ... }`.
                j += 1;
                let mut depth = 1usize;
                let mut expect_ident = true;
                while j < len && depth > 0 {
                    match bytes[j] {
                        b'{' => {
                            depth += 1;
                            j += 1;
                        }
                        b'}' => {
                            depth -= 1;
                            j += 1;
                        }
                        b',' if depth == 1 => {
                            expect_ident = true;
                            j += 1;
                        }
                        b if depth == 1 && expect_ident && (b.is_ascii_alphabetic() || b == b'_') => {
                            let start = j;
                            while j < len && is_ident_char(bytes[j]) {
                                j += 1;
                            }
                            let ident = &code[start..j];
                            if ident != "self" && ident != "super" {
                                targets.insert(ident.to_string());
                            }
                            expect_ident = false;
                        }
                        _ => j += 1,
                    }
                }
                i = j;
                continue;
            } else if j < len && (bytes[j].is_ascii_alphabetic() || bytes[j] == b'_') {
                let start = j;
                while j < len && is_ident_char(bytes[j]) {
                    j += 1;
                }
                let ident = &code[start..j];
                if ident != "self" && ident != "super" {
                    targets.insert(ident.to_string());
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    targets
}

/// Extracts every top-level target module referenced via `crate::<target>`,
/// `crate::{ ... }`, `super::` chains reaching `src_root`, or directly via an
/// extracted `eu4_harmony_core_<target>` crate name in already-cleaned Rust source.
fn crate_targets(code: &str, root: &Path, file: &Path) -> BTreeSet<String> {
    let mut targets = prefixed_targets(code, b"crate::");
    if let Ok(rel) = file.strip_prefix(root) {
        let depth = rel.components().count();
        let supers = if file.file_name().is_some_and(|n| n == "mod.rs") { depth.saturating_sub(1) } else { depth };
        if supers > 0 {
            let super_prefix = "super::".repeat(supers);
            for ident in prefixed_targets(code, super_prefix.as_bytes()) {
                if PRODUCTION_DAG.iter().any(|&(node, _)| node == ident) || ident == "fake_game" {
                    targets.insert(ident);
                }
            }
        }
    }
    let prefix = b"eu4_harmony_core_";
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i + prefix.len() < len {
        let boundary = i == 0 || !is_ident_char(bytes[i - 1]);
        if boundary && bytes[i..].starts_with(prefix) {
            let start = i + prefix.len();
            let mut j = start;
            while j < len && is_ident_char(bytes[j]) {
                j += 1;
            }
            if j > start {
                let ident = &code[start..j];
                if EXTRACTED_CRATE_DAG.iter().any(|&(node, _)| node == ident) {
                    targets.insert(ident.to_string());
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    targets
}

#[test]
fn top_level_nodes_match_dag_manifest() {
    let root = src_root();
    let mut actual = BTreeSet::new();
    for entry in fs::read_dir(&root).unwrap().map(Result::unwrap) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "lib.rs" {
            continue;
        }
        let stem = name.strip_suffix(".rs").unwrap_or(&name).to_string();
        actual.insert(stem);
    }
    let mut expected: BTreeSet<String> = PRODUCTION_DAG.iter().map(|(n, _)| (*n).to_string()).collect();
    expected.insert("fake_game".to_string());
    assert_eq!(actual, expected, "top-level entries under core/src/ must match the declared DAG nodes");
}

#[test]
fn production_dag_is_strictly_acyclic() {
    let all_entries: Vec<(&str, &[&str])> = PRODUCTION_DAG.iter().chain(EXTRACTED_CRATE_DAG.iter()).copied().collect();
    let nodes: BTreeSet<&str> = all_entries.iter().map(|(n, _)| *n).collect();
    assert_eq!(nodes.len(), all_entries.len(), "in-crate nodes and extracted crates must be disjoint");
    let mut indegree: BTreeMap<&str, usize> = nodes.iter().map(|&n| (n, 0)).collect();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for &(node, deps) in &all_entries {
        for &dep in deps {
            assert!(nodes.contains(dep), "node `{node}` lists unknown dependency `{dep}`");
            assert_ne!(node, dep, "node `{node}` cannot depend on itself");
            *indegree.get_mut(node).unwrap() += 1;
            dependents.entry(dep).or_default().push(node);
        }
    }
    let mut queue: VecDeque<&str> = indegree.iter().filter(|&(_, &deg)| deg == 0).map(|(&n, _)| n).collect();
    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        if let Some(nexts) = dependents.get(node) {
            for &next in nexts {
                let deg = indegree.get_mut(next).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    queue.push_back(next);
                }
            }
        }
    }
    assert_eq!(visited, nodes.len(), "declared production DAG contains a cycle");
}

#[test]
fn production_imports_respect_dag_edges() {
    let root = src_root();
    let mut violations = Vec::new();
    for &(node, allowed_list) in PRODUCTION_DAG {
        let allowed: BTreeSet<&str> = allowed_list.iter().copied().collect();
        let mut files = Vec::new();
        collect_rs(&root.join(node), &mut files);
        for file in files {
            if is_test_only_file(&file) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            let cleaned = strip_non_production(&text);
            for target in crate_targets(&cleaned, &root, &file) {
                if target == node {
                    continue;
                }
                if !allowed.contains(target.as_str()) {
                    let rel = file.strip_prefix(&root).unwrap().display();
                    violations.push(format!("{node} ({rel}) -> {target}"));
                }
            }
        }
    }
    assert!(violations.is_empty(), "DAG dependency violations:\n{}", violations.join("\n"));
}

#[test]
fn production_dag_has_no_unused_edges() {
    let root = src_root();
    let mut unused = Vec::new();
    for &(node, allowed_list) in PRODUCTION_DAG {
        let mut files = Vec::new();
        collect_rs(&root.join(node), &mut files);
        let mut used = BTreeSet::new();
        for file in files {
            if is_test_only_file(&file) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            let cleaned = strip_non_production(&text);
            for target in crate_targets(&cleaned, &root, &file) {
                if target != node {
                    used.insert(target);
                }
            }
        }
        for &dep in allowed_list {
            if !used.contains(dep) {
                unused.push(format!("{node} -> {dep}"));
            }
        }
    }
    assert!(unused.is_empty(), "unused declared DAG edges:\n{}", unused.join("\n"));
}

#[test]
fn fake_game_imports_respect_its_allowlist() {
    let root = src_root();
    let allowed: BTreeSet<&str> = FAKE_GAME_ALLOWED.iter().copied().collect();
    let mut files = Vec::new();
    collect_rs(&root.join("fake_game"), &mut files);
    let mut violations = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let cleaned = strip_non_production(&text);
        for target in crate_targets(&cleaned, &root, &file) {
            if target == "fake_game" {
                continue;
            }
            if !allowed.contains(target.as_str()) {
                let rel = file.strip_prefix(&root).unwrap().display();
                violations.push(format!("fake_game ({rel}) -> {target}"));
            }
        }
    }
    assert!(violations.is_empty(), "fake_game dependency violations:\n{}", violations.join("\n"));
}

fn assert_submodules_acyclic(sub_root: &Path, crate_prefix: &[u8], label: &str) {
    let mut modules: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for entry in fs::read_dir(sub_root).unwrap().map(Result::unwrap) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), "mod.rs" | "lib.rs") {
            continue;
        }
        if path.is_dir() {
            let mut files = Vec::new();
            collect_rs(&path, &mut files);
            modules.entry(name).or_default().extend(files);
        } else if let Some(stem) = name.strip_suffix(".rs") {
            modules.entry(stem.to_string()).or_default().push(path);
        }
    }
    let all_nodes: BTreeSet<String> = modules.keys().cloned().collect();
    assert!(!all_nodes.is_empty(), "{label} has no submodules under {}", sub_root.display());
    let mut edges: BTreeMap<String, BTreeSet<String>> = all_nodes.iter().map(|n| (n.clone(), BTreeSet::new())).collect();
    for (module, files) in &modules {
        for file in files {
            if is_test_only_file(file) {
                continue;
            }
            let cleaned = strip_non_production(&fs::read_to_string(file).unwrap());
            // Count directory depth below `sub_root` to determine which `super::` chain resolves to it.
            let rel = file.strip_prefix(sub_root).unwrap();
            let depth = rel.components().count();
            // `foo.rs` (depth 1) or `foo/mod.rs` (depth 2, file_name == "mod.rs"): 1 `super::` reaches `sub_root`.
            // `foo/bar.rs` (depth 2, file_name != "mod.rs"): 2 `super::` reach `sub_root`.
            let supers = if file.file_name().is_some_and(|n| n == "mod.rs") { depth - 1 } else { depth };
            let super_prefix = "super::".repeat(supers);
            let mut targets = prefixed_targets(&cleaned, super_prefix.as_bytes());
            targets.extend(prefixed_targets(&cleaned, crate_prefix));
            for target in targets {
                if target != *module && all_nodes.contains(&target) {
                    edges.get_mut(module).unwrap().insert(target);
                }
            }
        }
    }

    let mut indegree: BTreeMap<&str, usize> = all_nodes.iter().map(|n| (n.as_str(), 0)).collect();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (node, deps) in &edges {
        for dep in deps {
            *indegree.get_mut(node.as_str()).unwrap() += 1;
            dependents.entry(dep.as_str()).or_default().push(node.as_str());
        }
    }
    let mut queue: VecDeque<&str> = indegree.iter().filter(|&(_, &deg)| deg == 0).map(|(&n, _)| n).collect();
    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        if let Some(nexts) = dependents.get(node) {
            for &next in nexts {
                let deg = indegree.get_mut(next).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    queue.push_back(next);
                }
            }
        }
    }
    if visited != all_nodes.len() {
        let remaining: Vec<String> = indegree
            .iter()
            .filter(|&(_, &deg)| deg > 0)
            .map(|(&n, _)| {
                let deps: Vec<&str> = edges[n].iter().map(String::as_str).filter(|d| indegree[d] > 0).collect();
                format!("  {n} -> {deps:?}")
            })
            .collect();
        panic!("{label} submodules contain a cycle:\n{}", remaining.join("\n"));
    }
}

#[test]
fn capabilities_game_submodules_are_strictly_acyclic() {
    assert_submodules_acyclic(&src_root().join("capabilities").join("game"), b"crate::capabilities::game::", "capabilities/game");
}

#[test]
fn session_submodules_are_strictly_acyclic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("session").join("src");
    assert_submodules_acyclic(&root, b"crate::", "session");
}

#[test]
fn interface_submodules_are_strictly_acyclic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("interface").join("src");
    assert_submodules_acyclic(&root, b"crate::", "interface");
}

#[test]
fn crate_root_exposes_only_bootstrap() {
    let lib = fs::read_to_string(src_root().join("lib.rs")).unwrap();
    let cleaned = strip_non_production(&lib);
    for line in cleaned.lines().map(str::trim) {
        if line.starts_with("pub ") && line.contains(" mod ") {
            panic!("lib.rs must keep top-level submodules private: `{line}`");
        }
        if line.starts_with("pub(crate) mod ") {
            panic!("lib.rs top-level submodules should be private `mod`: `{line}`");
        }
    }
}

/// Allowed production `eu4-harmony-core-*` dependencies for every extracted
/// library sub-crate under `core/<name>/Cargo.toml`, keeping the workspace
/// crate graph aligned with the core DAG.
const EXTRACTED_CRATE_DAG: &[(&str, &[&str])] = &[
    ("base", &[]),
    ("dev", &["base", "native", "render", "world"]),
    ("fonts", &["base"]),
    ("framework_ui", &["base", "fonts", "render"]),
    ("interface", &["base", "native", "render", "world"]),
    ("native", &["base"]),
    ("render", &["base", "native"]),
    ("repairs", &["base", "native"]),
    ("session", &["base", "native", "world"]),
    ("speed", &["base", "native"]),
    ("text", &["base", "fonts", "native"]),
    ("tweaks", &["base", "native"]),
    ("world", &["base", "native"]),
];

#[test]
fn extracted_core_crates_respect_dag_edges() {
    let core_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut discovered = BTreeSet::new();
    for entry in fs::read_dir(core_dir).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if !path.is_dir() || !path.join("Cargo.toml").is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), "macros" | "native-sys") {
            continue;
        }
        discovered.insert(name);
    }
    let expected: BTreeSet<String> = EXTRACTED_CRATE_DAG.iter().map(|(n, _)| (*n).to_string()).collect();
    assert_eq!(discovered, expected, "extracted core/* library crates must be registered in EXTRACTED_CRATE_DAG");

    let mut problems = Vec::new();
    for &(node, allowed_list) in EXTRACTED_CRATE_DAG {
        let manifest = fs::read_to_string(core_dir.join(node).join("Cargo.toml")).unwrap();
        let mut in_prod_deps = false;
        let mut actual = BTreeSet::new();
        let mut record_core_dep = |pkg: &str| {
            if let Some(sub) = pkg.trim().strip_prefix("eu4-harmony-core-") {
                if !matches!(sub, "macros" | "native-sys") {
                    actual.insert(sub.replace('-', "_"));
                }
            }
        };
        for raw in manifest.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let section = section.trim();
                let is_dev_or_build = section.contains("dev-dependencies") || section.contains("build-dependencies");
                if !is_dev_or_build {
                    if let Some((_, sub)) = section.split_once("dependencies.") {
                        record_core_dep(sub.trim_matches('"').trim_matches('\''));
                        in_prod_deps = true;
                    } else {
                        in_prod_deps = section == "dependencies" || section.ends_with(".dependencies");
                    }
                } else {
                    in_prod_deps = false;
                }
                continue;
            }
            if !in_prod_deps || line.is_empty() {
                continue;
            }
            if let Some((key, val)) = line.split_once('=') {
                let key = key.trim();
                record_core_dep(key);
                if key == "package" {
                    if let Some(quoted) = val.trim().strip_prefix('"').and_then(|s| s.split('"').next()) {
                        record_core_dep(quoted);
                    }
                } else if let Some((_, after)) = val.split_once("package") {
                    if let Some((_, rhs)) = after.split_once('=') {
                        if let Some(quoted) = rhs.trim().strip_prefix('"').and_then(|s| s.split('"').next()) {
                            record_core_dep(quoted);
                        }
                    }
                }
            }
        }
        let allowed: BTreeSet<String> = allowed_list.iter().map(|s| (*s).to_string()).collect();
        for extra in actual.difference(&allowed) {
            problems.push(format!("core/{node}/Cargo.toml adds undeclared dependency eu4-harmony-core-{extra}"));
        }
        for unused in allowed.difference(&actual) {
            problems.push(format!("core/{node}/Cargo.toml no longer depends on eu4-harmony-core-{unused}"));
        }
    }
    assert!(problems.is_empty(), "extracted core crate DAG mismatches:\n{}", problems.join("\n"));
}
