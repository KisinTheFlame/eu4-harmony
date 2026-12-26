//! Localisation precedes script loading. Find the scripted effects that
//! lead to a Lua call, then follow concrete uses toward that call.
//! The game still expands and validates the actual statements independently.
use super::{definition_names, parameters, tooltip_id, visit_statements, EffectSchema, Names, Script, Tooltips};
use eu4_harmony_core_speed::preview_parameters;
use std::collections::{BTreeMap, VecDeque};

const MAX_DEPTH: usize = 32;
const MAX_STEPS: usize = 32768;
const MAX_INDEX: usize = 4 * 1024 * 1024;

enum Destination<'a> {
    Lua(&'a EffectSchema),
    Script(String),
}

struct Step<'a> {
    destination: Destination<'a>,
    body: String,
}

type Routes<'a> = BTreeMap<String, (usize, Vec<Step<'a>>)>;

struct Forward {
    caller: String,
    body: String,
}

// Only keep a forwarding call if its destination can reach a Lua effect. Walking backwards makes file order irrelevant and visits
// each group of incoming calls at most once, even in cycles.
fn link(files: &[Script], definitions: &BTreeMap<String, (usize, ())>, routes: &mut Routes, room: &mut usize) {
    let mut incoming: BTreeMap<String, Vec<Forward>> = BTreeMap::new();
    for file in files.iter().filter(|f| f.path.starts_with("common/scripted_effects/")) {
        let Some(text) = file.read() else { continue };
        visit_statements(&file.path, &text, definitions, file.owner, |blocks, callee, _, span| {
            let caller = blocks[0];
            let source = &text[span];
            if caller.len() > 511 || source.len() > 256 * 1024 {
                return;
            }
            // Concrete calls get their own preview in the last pass.
            // Keep the edge for conditional guards around a whole call.
            let body = if parameters::dynamic(&file.path, source) {
                let Ok(body) = parameters::joined(source) else { return };
                body
            } else {
                String::new()
            };
            let Some(left) = room.checked_sub(body.len() + caller.len() + callee.len() + 192) else {
                *room = 0;
                return;
            };
            *room = left;
            incoming.entry(callee.to_owned()).or_default().push(Forward { caller: caller.to_owned(), body });
        });
    }
    let mut queue: VecDeque<_> = routes.keys().cloned().collect();
    while let Some(callee) = queue.pop_front() {
        let Some(calls) = incoming.remove(&callee) else { continue };
        let owner = routes[&callee].0;
        for Forward { caller, body } in calls {
            let (_, steps) = routes.entry(caller.clone()).or_insert_with(|| {
                queue.push_back(caller);
                (owner, Vec::new())
            });
            if !body.is_empty() {
                steps.push(Step { destination: Destination::Script(callee.clone()), body });
            }
        }
    }
}

#[derive(Default)]
struct Lines {
    offset: usize,
    count: usize,
}
impl Lines {
    fn at(&mut self, text: &str, at: usize) -> usize {
        self.count += text[self.offset..at].bytes().filter(|b| *b == b'\n').count();
        self.offset = at;
        self.count + 1
    }
}

struct Expansion<'a> {
    routes: &'a Routes<'a>,
    tips: &'a mut Tooltips,
    remaining: &'a mut usize,
    path: Vec<&'a str>,
    seen: BTreeMap<u64, usize>,
    limited: bool,
}

impl Expansion<'_> {
    fn follow(&mut self, file: &Script, name: &str, source: &str, line: usize) {
        let Some((key, (_, steps))) = self.routes.get_key_value(name) else { return };
        let depth = self.path.len();
        if self.path.contains(&key.as_str()) || depth >= MAX_DEPTH || *self.remaining == 0 {
            self.limited = true;
            return;
        }
        let Some(args) = parameters::literal_arguments(source) else { return };
        // A repeated use with different arguments needs a different preview.
        // A shorter route can also expose leaves beyond an earlier depth limit.
        let id = tooltip_id(file.owner, source);
        if self.seen.get(&id).is_some_and(|&previous| previous <= depth) {
            return;
        }
        self.seen.insert(id, depth);
        self.path.push(key);
        for step in steps {
            if *self.remaining == 0 {
                self.limited = true;
                break;
            }
            *self.remaining -= 1;
            let Some(expanded) = preview_parameters(&step.body, &args) else { continue };
            match &step.destination {
                Destination::Lua(schema) if schema.has_bindings() => self.tips.prepare(file, schema, &expanded, line, &self.path),
                Destination::Lua(schema) => {
                    if let Err(why) = schema.parse(&expanded) {
                        log!("effects: {} {}:{line} via {}: invalid {}: {why}", file.mod_id, file.path, self.path.join(" -> "), schema.name());
                    }
                }
                Destination::Script(next) => self.follow(file, next, &expanded, line),
            }
        }
        self.path.pop();
    }
}

impl Tooltips {
    pub(super) fn collect(files: &[Script], names: &Names) -> Self {
        let mut tips = Self::default();
        let mut remaining = MAX_STEPS;
        // The plan groups files by extension. Drop each temporary index
        // before the next owner, even when both mods use the same names.
        for group in files.chunk_by(|a, b| a.owner == b.owner) {
            tips.collect_owner(group, names, &mut remaining);
        }
        tips
    }

    fn collect_owner(&mut self, files: &[Script], names: &Names, remaining: &mut usize) {
        let mut definitions = BTreeMap::new();
        let mut routes = Routes::new();
        let mut room = MAX_INDEX;
        let bound = names.values().any(|(owner, schema)| *owner == files[0].owner && schema.has_bindings());
        for file in files {
            let scripted = file.path.starts_with("common/scripted_effects/");
            if !scripted && !bound {
                continue;
            }
            let Some(text) = file.read() else { continue };
            if scripted {
                definition_names(&text, |key| {
                    if key.len() <= 511 && !definitions.contains_key(key) {
                        if let Some(left) = room.checked_sub(key.len() + 96) {
                            room = left;
                            definitions.insert(key.to_owned(), (file.owner, ()));
                        }
                    }
                });
            }
            let mut lines = Lines::default();
            visit_statements(&file.path, &text, names, file.owner, |blocks, _, schema, span| {
                let root = blocks[0];
                if super::known_scope(&file.path, blocks).is_some_and(|scope| schema.check_scope(scope).is_err()) {
                    return;
                }
                if scripted && definitions.contains_key(root) && !routes.contains_key(root) {
                    if let Some(left) = room.checked_sub(root.len() + 96) {
                        room = left;
                        routes.insert(root.to_owned(), (file.owner, Vec::new()));
                    }
                }
                let line = lines.at(&text, span.start);
                let source = &text[span];
                if !parameters::dynamic(&file.path, source) {
                    if schema.has_bindings() {
                        self.prepare(file, schema, source, line, &[]);
                    }
                    return;
                }
                if source.len() > 256 * 1024 || root.len() > 511 {
                    return;
                }
                let Ok(body) = parameters::joined(source) else { return };
                let Some(left) = room.checked_sub(body.len() + root.len() + 128) else {
                    room = 0;
                    return;
                };
                room = left;
                let (_, steps) = routes.entry(root.to_owned()).or_insert_with(|| (file.owner, Vec::new()));
                steps.push(Step { destination: Destination::Lua(schema), body });
            });
        }
        if !routes.is_empty() {
            link(files, &definitions, &mut routes, &mut room);
            self.scripted.extend(routes.keys().map(|name| tooltip_id(files[0].owner, name)));
            if routes.values().all(|(_, steps)| steps.is_empty()) {
                return;
            }
            let mut expansion = Expansion { routes: &routes, tips: self, remaining, path: Vec::new(), seen: BTreeMap::new(), limited: false };
            for file in files {
                if *expansion.remaining == 0 {
                    break;
                }
                let Some(text) = file.read() else { continue };
                let mut lines = Lines::default();
                visit_statements(&file.path, &text, &routes, file.owner, |_, name, _, span| {
                    expansion.follow(file, name, &text[span.clone()], lines.at(&text, span.start));
                });
            }
            if expansion.limited {
                log!("effects: {}: skipped cyclic or over-limit tooltip previews", files[0].mod_id);
            }
        }
        if room == 0 {
            log!("effects: {}: tooltip preview index reached its 4 MiB limit", files[0].mod_id);
        }
    }
}
