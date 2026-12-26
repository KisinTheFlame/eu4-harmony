//! At script load, compile each registered statement with its extension's
//! schema. Only short identifiers reach the vanilla flag reader. Its dynamic
//! prefix is consumed before a flag is resolved or set. At execution copy
//! the scopes, never the game's pointers. Lua runs only at the safe frame.
mod parameters;
mod previews;

use eu4_harmony_core_base::{
    mods::DiscoveredMod,
    paths,
    pdx::{self, Kind},
};
use eu4_harmony_core_lua::{self as lua, EffectSchema, EffectScope, EffectScopeKind, EffectTemplate, Target};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::campaign::{
        scope_fields::{FROM, OVERRIDE_TAG as OVERRIDE, OVERRIDE_VALID as HAS_OVERRIDE, PREV, PROVINCE, ROOT, TAG as COUNTRY},
        Tag,
    },
    physfs,
    points::Point,
    replace_hook,
    splice::{Addition, Plan},
};
use eu4_harmony_remote::CountryTag;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::CString,
    fmt::Write,
    hash::{DefaultHasher, Hash, Hasher},
    num::NonZeroU32,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
};

const PREFIX: &str = "__eu4h_effect_";
const FLAG_PREFIX: usize = 0x40;

type Names = BTreeMap<String, (usize, EffectSchema)>;

struct Registry {
    names: Names,
    tips: Tooltips,
}
static ACTIVE: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Pending> = Mutex::new(Pending { session: None, calls: VecDeque::new(), dropped: 0, cost: 0, warned: false });
static STATEMENTS: Mutex<Statements> = Mutex::new(Statements { entries: BTreeMap::new(), cost: 0 });

#[derive(Default)]
struct Statements {
    entries: BTreeMap<u64, Arc<Statement>>,
    cost: usize,
}

struct Statement {
    origin: Arc<str>,
    owner: usize,
    template: EffectTemplate,
    cost: usize,
}

fn statement_id(owner: usize, source: &str, origin: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (owner, source, origin).hash(&mut hasher);
    hasher.finish()
}

impl Statements {
    // PhysFS can read a file repeatedly and concurrently. Identity must not
    // depend on which loading thread ran first. Refuse collisions.
    fn insert(&mut self, owner: usize, source: &str, template: EffectTemplate, origin: &str) -> Result<u64, String> {
        let id = statement_id(owner, source, origin);
        if let Some(old) = self.entries.get(&id) {
            if old.owner != owner || &*old.origin != origin || old.template != template {
                return Err("effect statement identifier collision".into());
            }
            return Ok(id);
        }
        let cost = template.cost() + origin.len() + 128;
        if self.cost + cost > 16 * 1024 * 1024 {
            return Err("compiled effects exceed the 16 MiB budget".into());
        }
        self.cost += cost;
        self.entries.insert(id, Arc::new(Statement { owner, template, cost, origin: origin.into() }));
        Ok(id)
    }
}

struct Call {
    statement: Arc<Statement>,
    scope: EffectScope,
}

#[derive(Default)]
struct Pending {
    session: Option<u64>,
    calls: VecDeque<Call>,
    warned: bool,
    dropped: usize,
    cost: usize,
}

impl Pending {
    fn push(&mut self, call: Call) {
        if self.session.is_none() {
            return;
        }
        if self.calls.len() < lua::MAX_CALLS && self.cost + call.statement.cost <= lua::BUDGET {
            self.cost += call.statement.cost;
            self.calls.push_back(call);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    fn begin_session(&mut self, session: u64) {
        if self.session != Some(session) {
            *self = Self { session: Some(session), ..Default::default() };
        }
    }

    fn pop(&mut self, session: u64) -> Option<Call> {
        if self.session != Some(session) {
            return None;
        }
        let call = self.calls.pop_front()?;
        self.cost -= call.statement.cost;
        if self.calls.len() < lua::WARN_CALLS {
            self.warned = false;
        }
        Some(call)
    }
}

// Only the fixed records read by the tokenizer during initialization.
// Dynamic tokens can include names that came from an extension's own scripts.
const KEYWORDS: usize = 0x1fd8660;
const KEYWORDS_END: usize = 0x2324620;
const RECORD: usize = 0x208;
const KEYWORD_NAMES: usize = 0x1fd8664;

fn reserve(names: &mut Names, key: &str, source: &str) {
    if names.remove(&key.to_ascii_lowercase()).is_some() {
        log!("effects: {key} is reserved by {source}, leaving its statements to the game");
    }
}

fn exclude_conflicts(names: &mut Names) -> Result<(), String> {
    let m = eu4_harmony_core_native::hooked_memory();
    let start = m.at(KEYWORD_NAMES);
    let mut buf = [0; 128];
    for offset in (0..KEYWORDS_END - KEYWORDS).step_by(RECORD) {
        m.read_into(start + offset, &mut buf)?;
        if let Ok(key) = std::ffi::CStr::from_bytes_until_nul(&buf) {
            if let Ok(text) = key.to_str() {
                reserve(names, text, "the game's keyword table");
            }
        }
    }
    // Read the effective definitions once, including ordinary mods and
    // archives. Original PhysFS reads bypass our edits even on this thread.
    for file in physfs::enumerate(c"common/scripted_effects")? {
        if names.is_empty() {
            break;
        }
        if !Path::new(&file).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) {
            continue;
        }
        let path = format!("common/scripted_effects/{file}");
        let bytes = physfs::read_limited(&path, 16 * 1024 * 1024)?;
        let text = String::from_utf8_lossy(&bytes);
        definition_names(&text, |key| reserve(names, key, &path));
    }
    Ok(())
}

fn definition_names(text: &str, mut visit: impl FnMut(&str)) {
    let mut tokens = pdx::tokens(text).peekable();
    let mut depth = 0usize;
    while let Some(token) = tokens.next() {
        match token.kind {
            Kind::Open => depth += 1,
            Kind::Close => depth = depth.saturating_sub(1),
            Kind::Ident | Kind::Str if depth == 0 && tokens.peek().is_some_and(|next| next.kind == Kind::Eq) => {
                visit(text[token.start..token.end].trim_matches('"'));
            }
            _ => {}
        }
    }
}

fn visible(path: &str, dir: &Path) -> bool {
    CString::new(path).ok().and_then(|p| physfs::real_dir(&p)).is_some_and(|s| paths::same_path(Path::new(&s), dir))
}

struct Script {
    owner: usize,
    mod_id: String,
    dir: std::path::PathBuf,
    path: String,
}

// The game loads localisation before effects. Scan only files that can
// contain bound calls, with the same visibility, decoding and statement
// boundaries as the later script edit. Keep only generated keys and lines.
#[derive(Default)]
struct Tooltips {
    ids: BTreeSet<u64>,
    scripted: BTreeSet<u64>,
    lines: String,
}

// The game's parameter reader rejoins tokens with spaces. Match a preview
// independently of whitespace, quoting of scalar values and comments.
fn tooltip_id(owner: usize, source: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    owner.hash(&mut hash);
    for t in pdx::tokens(source) {
        let word = &source[t.start..t.end];
        match t.kind {
            Kind::Ident | Kind::Str => (true, word.trim_matches('"')).hash(&mut hash),
            _ => (false, word).hash(&mut hash),
        }
    }
    hash.finish()
}

fn tooltip_key(id: u64) -> String {
    format!("EU4H_EFFECT_TT_{id:016X}")
}

impl Script {
    fn read(&self) -> Option<String> {
        if !visible(&self.path, &self.dir) {
            return None;
        }
        match physfs::read_limited(&self.path, 64 * 1024 * 1024) {
            Ok(bytes) => Some(physfs::decode_splice_source(bytes).0),
            Err(why) => {
                log!("effects: could not prepare tooltips in {}: {why}", self.path);
                None
            }
        }
    }
}

impl Tooltips {
    fn prepare(&mut self, file: &Script, schema: &EffectSchema, source: &str, line: usize, chain: &[&str]) {
        let id = tooltip_id(file.owner, source);
        if self.ids.contains(&id) {
            return;
        }
        if let Err(why) = self.add(id, &file.mod_id, schema, source) {
            let via = if chain.is_empty() { String::new() } else { format!(" via {}", chain.join(" -> ")) };
            log!("effects: {} {}:{line}{via}: omitted tooltip for {}: {why}", file.mod_id, file.path, schema.name());
        }
    }

    fn add(&mut self, id: u64, mod_id: &str, schema: &EffectSchema, source: &str) -> Result<(), String> {
        let key = schema.tooltip().ok_or("missing localisation key")?;
        let text = eu4_harmony_core_base::loc::mod_text(mod_id, key).ok_or("missing localisation text")?;
        let rendered = schema.render_tooltip(source, &text)?.replace('\n', "\\n");
        let line = format!(" {}:0 \"{rendered}\"\n", tooltip_key(id));
        if self.lines.len() + line.len() > 4 * 1024 * 1024 || self.ids.len() >= 16384 {
            return Err("generated tooltip capacity exceeded".into());
        }
        self.ids.insert(id);
        self.lines.push_str(&line);
        Ok(())
    }
}

pub(super) fn plan(plan: &mut Plan, mods: &[DiscoveredMod], loc_path: Option<&str>) {
    let mut names = lua::effect_schemas();
    if names.is_empty() {
        return;
    }
    let owners: BTreeSet<_> = names.values().map(|(id, _)| *id).collect();
    let bound: BTreeSet<_> = names.values().filter(|(_, schema)| schema.has_bindings()).map(|(id, _)| *id).collect();
    let mut scripts = Vec::new();
    for (i, owner) in lua::extension_indices(mods) {
        if !owners.contains(&owner) {
            continue;
        }
        // Only the registering mod's files are candidates. Never scan or
        // rewrite every vanilla event just because a mod declares an effect.
        for folder in ["events", "decisions", "missions", "common/on_actions", "common/scripted_effects"] {
            let Ok(files) = std::fs::read_dir(mods[i].dir.join(folder)) else { continue };
            for entry in files.flatten() {
                if !entry.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) {
                    continue;
                }
                let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
                scripts.push(Script { owner, mod_id: mods[i].manifest.id.clone(), dir: mods[i].dir.clone(), path: format!("{folder}/{file}") });
            }
        }
    }

    // The first localisation or script read sees the mounted playset.
    // Both splices must use the same catalog even for concurrent reads.
    let paths: Vec<_> = scripts.iter().map(|s| (s.path.clone(), s.dir.clone(), s.owner, s.mod_id.clone())).collect();
    let target = loc_path.filter(|_| scripts.iter().any(|s| bound.contains(&s.owner)));
    let registry = Arc::new(LazyLock::new(move || {
        if let Err(why) = exclude_conflicts(&mut names) {
            log!("effects: could not check for conflicts, leaving scripts unchanged: {why}");
            names.clear();
        }
        let tips = if !names.is_empty() { Tooltips::collect(&scripts, &names) } else { Tooltips::default() };
        Arc::new(Registry { names, tips })
    }));
    for (path, dir, owner, mod_id) in paths {
        let registry = registry.clone();
        plan.add(
            &path,
            Addition::DynamicEdit {
                what: "Lua effect",
                edit: Arc::new(move |path, text| {
                    if !visible(path, &dir) {
                        return Ok(text.to_owned());
                    }
                    let registry = LazyLock::force(&registry);
                    if registry.names.is_empty() {
                        return Ok(text.to_owned());
                    }
                    let edited = rewrite(path, text, &registry.names, owner, |schema, source, blocks, line| {
                        let root = blocks[0];
                        let origin = format!("{mod_id} {path}:{line} ({:.127})", root);
                        let build = || {
                            if let Some(scope) = known_scope(path, blocks) {
                                schema.check_scope(scope)?;
                            }
                            if parameters::dynamic(path, source) {
                                return parameters::defer(registry, owner, schema.name(), source, &origin);
                            }
                            compile(owner, schema, source, &registry.tips, &origin)
                        };
                        build().map_err(|why| format!("{mod_id} ({root:.127}): {why}"))
                    });
                    if edited != text {
                        log!("effects: prepared effects in {path}");
                    }
                    if path.starts_with("common/scripted_effects/") && edited.contains("[[") {
                        return Ok(parameters::protect_conditions(edited, registry, owner, path));
                    }
                    Ok(edited)
                }),
            },
        );
    }
    if let Some(path) = target {
        plan.add(
            path,
            Addition::DynamicEdit {
                what: "Lua effect tooltips",
                edit: Arc::new(move |_, text| {
                    let tips = &LazyLock::force(&registry).tips;
                    Ok(format!("{text}\n{}", tips.lines))
                }),
            },
        );
    }
}

// Only descend through known effect containers. In particular neither
// triggers, limits nor the contents of a custom argument block are scripts.
fn effects_allowed(file: &str, path: &[&str]) -> bool {
    let nested = match path {
        [_, _, "effect", rest @ ..] if file.starts_with("missions/") => rest,
        [key, rest @ ..] if !key.is_empty() && (file.starts_with("common/on_actions/") || file.starts_with("common/scripted_effects/")) => rest,
        ["country_event" | "province_event", "immediate" | "after" | "option", rest @ ..] | ["country_decisions", _, "effect", rest @ ..] => rest,
        _ => return false,
    };
    nested.iter().enumerate().all(|(index, &key)| {
        if index > 0 && nested[index - 1] == "random_list" {
            return key.parse::<u32>().is_ok();
        }
        matches!(
            key,
            "hidden_effect"
                | "if"
                | "else_if"
                | "else"
                | "while"
                | "random"
                | "random_list"
                | "owner"
                | "controller"
                | "overlord"
                | "emperor"
                | "capital_scope"
                | "ROOT"
                | "FROM"
                | "PREV"
                | "every_owned_province"
                | "every_country"
                | "every_province"
                | "every_neighbor_country"
                | "every_neighbor_province"
                | "every_subject_country"
                | "random_country"
                | "random_province"
                | "random_neighbor_country"
                | "random_neighbor_province"
                | "random_subject_country"
                | "random_owned_province"
        ) || key.starts_with("event_target:")
            || key.parse::<NonZeroU32>().is_ok()
            || (key.len() == 3 && key.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
    }) && nested.last() != Some(&"random_list")
}

// Only reject a call before producing a tooltip when the effect position
// fixes its scope. Scripted effects and on actions inherit their caller.
fn known_scope(file: &str, blocks: &[&str]) -> Option<EffectScopeKind> {
    use EffectScopeKind::{Country, Province};
    let (root, nested) = match blocks {
        [_, rest @ ..] if file.starts_with("common/") => (None, rest),
        [_, _, "effect", rest @ ..] => (Some(Country), rest),
        ["country_event", _, rest @ ..] => (Some(Country), rest),
        ["province_event", _, rest @ ..] => (Some(Province), rest),
        _ => return None,
    };
    let mut current = root;
    for (i, &key) in nested.iter().enumerate() {
        if i > 0 && nested[i - 1] == "random_list" {
            continue;
        }
        current = match key {
            "ROOT" => root,
            "FROM" | "PREV" => None,
            k if k.starts_with("event_target:") => None,
            "owner" | "controller" | "overlord" | "emperor" => Some(Country),
            "capital_scope" => Some(Province),
            k if k.ends_with("_province") || k.parse::<NonZeroU32>().is_ok() => Some(Province),
            k if k.ends_with("_country") || k.len() == 3 && k.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) => Some(Country),
            _ => current,
        };
    }
    current
}

fn rewrite<T>(
    path: &str,
    text: &str,
    names: &BTreeMap<String, (usize, T)>,
    owner: usize,
    mut compile: impl FnMut(&T, &str, &[&str], usize) -> Result<String, String>,
) -> String {
    let mut out = String::new();
    let mut copied = 0;
    let mut line = 1;
    let complete = visit_statements(path, text, names, owner, |root, name, schema, span| {
        let before = &text[copied..span.start];
        line += before.bytes().filter(|&b| b == b'\n').count();
        out.push_str(before);
        copied = span.end;
        let source = &text[span];
        match compile(schema, source, root, line) {
            Ok(code) => out.push_str(&code),
            Err(why) => {
                log!("effects: {path}:{line}: skipped {name}: {why}");
                out.push(' ');
            }
        }
        let lines = source.bytes().filter(|&b| b == b'\n').count();
        line += lines;
        out.extend(std::iter::repeat_n('\n', lines));
    });
    if !complete {
        return text.to_owned();
    }
    out.push_str(&text[copied..]);
    out
}

fn visit_statements<'a, T>(
    path: &str,
    text: &str,
    names: &'a BTreeMap<String, (usize, T)>,
    owner: usize,
    mut visit: impl FnMut(&[&str], &str, &'a T, std::ops::Range<usize>),
) -> bool {
    // Conditional delimiters can touch the first key and the last
    // scalar. Keep their original bytes outside the statement span.
    let scripted = path.starts_with("common/scripted_effects/");
    let mut tokens = pdx::tokens(text)
        .filter_map(|mut token| {
            if scripted && token.kind == Kind::Ident {
                let word = &text[token.start..token.end];
                if word.starts_with("[[") {
                    if let Some((head, _)) = word.split_once(']') {
                        token.start += head.len() + 1;
                    }
                }
                if token.start < token.end && word.ends_with(']') {
                    token.end -= 1;
                }
                if token.start == token.end {
                    return None;
                }
            }
            Some(token)
        })
        .peekable();
    let mut blocks = Vec::new();
    let mut retry = None;
    while let Some(token) = retry.take().or_else(|| tokens.next()) {
        match token.kind {
            Kind::Open => blocks.push(""),
            Kind::Close => {
                blocks.pop();
            }
            Kind::Ident if tokens.peek().is_some_and(|t| t.kind == Kind::Eq) => {
                let eq = tokens.next().unwrap();
                let name = &text[token.start..token.end];
                let Some((_, schema)) = names.get(name).filter(|(id, _)| *id == owner && effects_allowed(path, &blocks)) else {
                    if tokens.next_if(|t| t.kind == Kind::Open).is_some() {
                        blocks.push(name);
                    }
                    continue;
                };
                // An empty assignment must not consume the next key or the
                // enclosing brace. The regular reader reports the missing value.
                let Some(value) = tokens.next_if(|t| t.kind != Kind::Close) else {
                    visit(&blocks, name, schema, token.start..eq.end);
                    continue;
                };
                if value.kind == Kind::Ident && tokens.peek().is_some_and(|t| t.kind == Kind::Eq) {
                    retry = Some(value);
                    visit(&blocks, name, schema, token.start..eq.end);
                    continue;
                }
                let mut end = value.end;
                if value.kind == Kind::Open {
                    let mut depth = 1;
                    while depth > 0 {
                        let Some(t) = tokens.next() else { return false };
                        match t.kind {
                            Kind::Open => depth += 1,
                            Kind::Close => depth -= 1,
                            _ => {}
                        }
                        end = t.end;
                    }
                }
                visit(&blocks, name, schema, token.start..end);
            }
            _ => {}
        }
    }
    true
}

fn compile(owner: usize, schema: &EffectSchema, source: &str, tips: &Tooltips, origin: &str) -> Result<String, String> {
    let template = schema.parse(source)?;
    if !schema.has_bindings() {
        return encode(owner, source, template, schema.tooltip(), origin);
    }
    let id = tooltip_id(owner, source);
    let key = tips.ids.contains(&id).then(|| tooltip_key(id));
    if key.is_none() {
        log!("effects: {origin}: no prepared tooltip for {}", schema.name());
    }
    encode(owner, source, template, key.as_deref(), origin)
}

fn encode(owner: usize, source: &str, template: EffectTemplate, tooltip: Option<&str>, origin: &str) -> Result<String, String> {
    let mut statements = STATEMENTS.lock().unwrap_or_else(|e| e.into_inner());
    let id = statements.insert(owner, source, template, origin)?;
    ACTIVE.store(true, Ordering::Release);
    let targets = statements.entries[&id].template.event_targets();
    let mut code = String::new();
    if let Some(key) = tooltip {
        write!(code, "custom_tooltip = {key} ").unwrap();
    }
    code.push_str("hidden_effect = { ");
    let flag = |suffix: &str| format!("set_country_flag = {PREFIX}{id:016x}_{suffix}@ROOT");
    if !targets.is_empty() {
        write!(code, "{} ", flag("begin")).unwrap();
        // Let the game look up event targets at the point of use. Only
        // names validated by the typed reader enter generated script text.
        for (i, key) in targets.iter().enumerate() {
            // Avoid evaluating a missing switch (and its tooltip). The two
            // predicates cover distinct registries in the game.
            write!(
                code,
                "if = {{ limit = {{ OR = {{ has_saved_event_target = {key} has_saved_global_event_target = {key} }} }} event_target:{key} = {{ {} }} }} ",
                flag(&i.to_string())
            )
            .unwrap();
        }
    }
    write!(code, "{} }}", flag("run")).unwrap();
    Ok(code)
}

fn target(m: &Memory, at: usize) -> Option<Target> {
    if at == 0 {
        return None;
    }
    let offset = if m.u8(at.checked_add(HAS_OVERRIDE)?).ok()? != 0 { OVERRIDE } else { COUNTRY };
    let tag = Tag(m.u64(at + offset).ok()?);
    let country = tag.normal().then(|| CountryTag(tag.letters()));
    let province = NonZeroU32::new(m.i32(at + PROVINCE).ok()?.try_into().ok()?);
    (country.is_some() || province.is_some()).then_some(Target { country, province })
}

fn snapshot(m: &Memory, scope: usize) -> Option<EffectScope> {
    let current = target(m, scope)?;
    // A freshly constructed scope links back to itself for missing parents.
    let parent = |offset| {
        let p = m.ptr(scope + offset).ok()?;
        if p == scope {
            None
        } else {
            target(m, p)
        }
    };
    Some(EffectScope {
        country: current.country,
        province: current.province,
        root: parent(ROOT).or(Some(current)),
        from: parent(FROM),
        prev: parent(PREV),
        ..Default::default()
    })
}

struct Capture {
    id: u64,
    targets: BTreeMap<String, Target>,
}

// The generated block is synchronous, contains no user code and ends with
// its own run marker. Never borrow another thread's pending targets.
thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

fn marker(prefix: &[u8]) -> Option<(u64, &str)> {
    let key = std::str::from_utf8(prefix.strip_prefix(PREFIX.as_bytes())?).ok()?;
    let (id, step) = key.split_once('_')?;
    if id.len() != 16 {
        return None;
    }
    Some((u64::from_str_radix(id, 16).ok()?, step))
}

// SAFETY: called at the flag executor entry with the live effect and scope.
unsafe fn consume(node: usize, scope: usize) -> bool {
    let Some(prefix) = (unsafe { game_string::text_bounded((node + FLAG_PREFIX) as *const u8, 64) }) else { return false };
    let Some((id, step)) = marker(prefix) else { return false };
    let Some(statement) = STATEMENTS.lock().unwrap_or_else(|e| e.into_inner()).entries.get(&id).cloned() else { return false };
    let Some(m) = eu4_harmony_core_native::memory() else { return true };
    let keys = statement.template.event_targets();
    match step {
        "begin" if !keys.is_empty() => CAPTURE.with(|slot| {
            slot.replace(Some(Capture { id, targets: BTreeMap::new() }));
        }),
        "run" => {
            let targets = if keys.is_empty() {
                BTreeMap::new()
            } else {
                let Some(captured) = CAPTURE.with(RefCell::take).filter(|capture| capture.id == id) else { return true };
                captured.targets
            };
            if let Some(mut scope) = snapshot(m, scope) {
                scope.targets = targets;
                PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(Call { statement, scope });
            }
        }
        _ => {
            let Some(key) = step.parse::<usize>().ok().and_then(|i| keys.get(i)) else { return false };
            CAPTURE.with(|slot| {
                if let (Some(capture), Some(saved)) = (slot.borrow_mut().as_mut().filter(|c| c.id == id), target(m, scope)) {
                    capture.targets.insert(key.clone(), saved);
                }
            });
        }
    }
    true
}

replace_hook! {
    EXECUTE(ctx) => {
        if ACTIVE.load(Ordering::Acquire) && unsafe { consume(ctx.rcx, ctx.rdx) } {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut points = Vec::from(parameters::points());
    points.extend([
        Point::keep(0x170d2a3usize, "48 8d 1d b6 b3 8c 00 4c 8d 3d b3 b3 8c 00 4c 8d 35 68 73 c1 00", "built-in script keyword bounds").uses(&[
            KEYWORDS,
            KEYWORDS_END,
            KEYWORD_NAMES,
        ]),
        Point::keep(0x170d2d9usize, "48 69 d1 08 02 00 00 49 03 d7", "script keyword record stride").uses(&[RECORD]),
        Point::replace_hook(0x611870usize, "48 89 5c 24 08 55 56 57 41 56 41 57 48 8d ac 24 60 ff ff ff", "country flag effect execution", &EXECUTE),
        Point::keep(0x611891usize, "be 44 00 00 00 8b c6 41 bf 2c 00 00 00 80 7a 4b 00 41 0f 44 c7 48 8b 04 10 48 c1 e8 38", "country effect scope selection")
            .uses(&[OVERRIDE, COUNTRY, HAS_OVERRIDE]),
        Point::keep(0x5edaeausize, "48 8b 42 10 8b 40 28", "effect root province").uses(&[ROOT, PROVINCE]),
        Point::keep(0x5edb06usize, "48 8b 42 20 8b 40 28", "effect previous province").uses(&[PREV, PROVINCE]),
        Point::keep(0x5edb3ausize, "48 8b 42 18 8b 40 28", "effect source province").uses(&[FROM, PROVINCE]),
        Point::keep(0x6114fausize, "49 8d 4e 40 e8 0d 3c a8 ff", "dynamic flag prefix read").uses(&[FLAG_PREFIX]),
    ]);
    points
}

pub(super) fn ended() {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Pending::default();
}

pub(super) fn begin_session(session: u64) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).begin_session(session);
}

// Freeze only the length. Keep carryover charged to the same queue, never
// hold its lock across Lua, and leave calls from Lua for the next frame.
pub(super) fn batch(session: u64) -> impl FnOnce(&[Arc<lua::Extension>]) {
    let mut count = 0;
    if ACTIVE.load(Ordering::Acquire) {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.session == Some(session) {
            count = pending.calls.len();
            if pending.dropped > 0 {
                log!("effects: dropped {} calls above the pending limit", std::mem::take(&mut pending.dropped));
            }
            if count >= lua::WARN_CALLS && !pending.warned {
                pending.warned = true;
                log!("effects: high effect count: {count} calls queued for one frame");
            }
        }
    }
    move |extensions| {
        if count == 0 {
            return;
        }
        let deadline = std::time::Instant::now() + lua::EFFECT_TIME;
        let mut skipped = 0;
        for i in 0..count {
            if i > 0 && std::time::Instant::now() >= deadline {
                break;
            }
            let Some(call) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).pop(session) else { break };
            let run = extensions
                .get(call.statement.owner)
                .ok_or_else(|| "effect owner is unavailable".to_string())
                .and_then(|ext| ext.run_template(&call.statement.template, call.scope));
            if let Err(why) = run {
                if skipped < 5 {
                    log!("effects: {}: skipped {}: {why}", call.statement.origin, call.statement.template.name());
                }
                skipped += 1;
            }
        }
        if skipped > 5 {
            log!("effects: skipped {skipped} calls this frame");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_scopes_distinguish_a_random_weight_from_a_province() {
        use EffectScopeKind::{Country, Province};
        let event = |path: &[&str]| known_scope("events/a.txt", path);
        assert_eq!(event(&["country_event", "option", "183"]), Some(Province));
        assert_eq!(event(&["country_event", "option", "random_list", "183"]), Some(Country));
        assert_eq!(event(&["province_event", "immediate", "owner", "ROOT"]), Some(Province));
        assert_eq!(event(&["country_event", "immediate", "FROM", "if"]), None);
        assert_eq!(known_scope("common/scripted_effects/x.txt", &["grant"]), None);
    }

    #[test]
    fn conditional_effects_keep_their_guards_and_expand_optional_fields() {
        let path = "common/scripted_effects/test.txt";
        let names = BTreeMap::from([("gift".into(), (1, ()))]);
        let text = "grant = {\n [[VALUE]gift = $VALUE$]\n gift = { amount = 100 [[SHOW]notify = yes] [[!SHOW] notify = no ] }\n}";
        let mut lines = Vec::new();
        let out = rewrite(path, text, &names, 1, |_, source, root, line| {
            assert_eq!(root, ["grant"]);
            assert!(parameters::dynamic(path, source));
            lines.push(line);
            Ok(format!("wrapper = {{ {} }}", parameters::joined(source)?))
        });
        assert_eq!(lines, [2, 3]);
        let expand = |args: &[(&str, &str)]| eu4_harmony_core_speed::preview_parameters(&out, args).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(expand(&[]), "grant = { wrapper = { gift = { amount = 100 notify = no } } }");
        assert_eq!(expand(&[("VALUE", "25"), ("SHOW", "yes")]), "grant = { wrapper = { gift = 25 } wrapper = { gift = { amount = 100 notify = yes } } }");
        assert!(!parameters::dynamic(path, "gift = 1 # [[X]$A$]"));
    }

    #[test]
    fn missing_values_do_not_consume_the_next_assignment_or_close() {
        let names = BTreeMap::from([("gift".into(), (0, ()))]);
        let input = "offer = { gift = 1 gift = set_country_flag = vanilla gift = } next = { gift = 2 }";
        let result =
            rewrite(
                "common/scripted_effects/qa.txt",
                input,
                &names,
                0,
                |_, source, _, _| {
                    if source.ends_with('=') {
                        Err("missing value".into())
                    } else {
                        Ok("ok".into())
                    }
                },
            );
        assert_eq!(result.split_whitespace().collect::<Vec<_>>().join(" "), "offer = { ok set_country_flag = vanilla } next = { ok }");
    }

    #[test]
    fn rewrites_whole_statements_only_in_effect_positions() {
        let source = r#"
            country_event = {
                trigger = { my_effect = 20 }
                immediate = {
                    my_effect = 10 # my_effect = 99
                    set_country_flag = ordinary
                    other = 20
                    my_effect = { n = 3 nested = { string = "} # = {" my_effect = 4 } }
                    if = { limit = { my_effect = never } FRA = { my_effect = -1 } }
                }
                option = { name = "my_effect = 7" my_effect = -5 }
            }
            province_event = { immediate = { my_effect = 9 } }
            country_decisions = {
                example = { allow = { my_effect = 3 } effect = { my_effect = 0 } }
            }
        "#;
        let names = BTreeMap::from([("my_effect".into(), (2, ())), ("other".into(), (3, ()))]);
        let run = |s: &str, owner| rewrite("sample", s, &names, owner, |_, _, _, _| Ok("replaced".into()));
        let changed = run(source, 2);
        assert_eq!(changed.matches("replaced").count(), 6);
        assert_eq!(run(&changed, 2), changed);
        assert_eq!(run(source, 8), source);
        assert!(changed.contains("set_country_flag = ordinary"));
        assert!(changed.contains("other = 20"));
        assert!(changed.contains("limit = { my_effect = never }"));
        assert!(!changed.contains("nested"));
        assert!(marker(b"__eu4h_effect_my_effect_10").is_none());
        assert_eq!(marker(b"__eu4h_effect_000000000000000a_run"), Some((10, "run")));
    }

    #[test]
    fn scope_snapshot_owns_the_values_and_does_not_invent_missing_parents() {
        let m = Memory { base: 0 };
        let mut scope = [0u8; 0xd0];
        let mut root = [0u8; 0xd0];
        let mut from = [0u8; 0xd0];
        let mut prev = [0u8; 0xd0];
        let here = scope.as_ptr() as usize;
        for field in [ROOT, FROM, PREV] {
            scope[field..field + 8].copy_from_slice(&here.to_le_bytes());
        }
        scope[COUNTRY..COUNTRY + 8].copy_from_slice(b"FRA\0\x01\0\0\x01");
        let first = snapshot(&m, here).unwrap();
        assert_eq!(first.country, Some(CountryTag(*b"FRA")));
        assert_eq!(first.root.unwrap().country, first.country);
        assert!(first.from.is_none() && first.prev.is_none());

        scope[OVERRIDE..OVERRIDE + 8].copy_from_slice(b"ENG\0\x02\0\0\x01");
        root[COUNTRY..COUNTRY + 8].copy_from_slice(b"CAS\0\x03\0\0\x01");
        from[PROVINCE..PROVINCE + 4].copy_from_slice(&183u32.to_le_bytes());
        prev[PROVINCE..PROVINCE + 4].copy_from_slice(&42u32.to_le_bytes());
        for (field, parent) in [(ROOT, &root), (FROM, &from), (PREV, &prev)] {
            scope[field..field + 8].copy_from_slice(&(parent.as_ptr() as usize).to_le_bytes());
        }
        let saved = snapshot(&m, here).unwrap();
        scope.fill(0);
        from.fill(0);
        assert_eq!(saved.country, Some(CountryTag(*b"ENG")));
        assert_eq!(saved.root.unwrap().country, Some(CountryTag(*b"CAS")));
        assert_eq!(saved.from.unwrap().province, NonZeroU32::new(183));
        assert_eq!(saved.prev.unwrap().province, NonZeroU32::new(42));
    }

    #[test]
    fn native_batches_drop_at_session_boundaries() {
        let mut pending = Pending::default();
        pending.begin_session(1);
        pending.dropped = 2;
        pending.begin_session(1);
        assert_eq!(pending.dropped, 2);
        pending.begin_session(2);
        assert_eq!(pending.dropped, 0);
        assert!(pending.pop(1).is_none());
    }
}
