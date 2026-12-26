//! Preserve each dynamic Lua statement in the game's parameterized text.
//! Only after the game has resolved blocks and arguments for a single use
//! do we compile the enclosed statement. Only the current use's temporary
//! text changes at that point.
use super::{compile, statement_id, Registry};
use eu4_harmony_core_base::pdx::{self, Kind};
use eu4_harmony_core_native::{game_string, hooks::Call, physfs, points::Point};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
};

const PREFIX: &str = "__eu4h_param_";
const EFFECT_RETURN: usize = 0xdd4808;
const MAX_TEXT: usize = 16 * 1024 * 1024;
static REGISTRY: OnceLock<Arc<Registry>> = OnceLock::new();
#[derive(Clone)]
struct Marker {
    owner: usize,
    name: String,
    origin: Arc<str>,
}
static MARKERS: Mutex<BTreeMap<u64, Marker>> = Mutex::new(BTreeMap::new());

pub(super) fn points() -> [Point; 2] {
    [
        Point::observe(0xdb0860usize, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c 24 20", "scripted parameter expansion", 3, None, Some(expanded)),
        Point::keep(0xdd47fbusize, "4c 8d 45 a8 48 8b 49 78 e8 58 c0 fd ff 8b 45 b8", "scripted effect output before its memory stream"),
    ]
}

pub(super) fn dynamic(path: &str, source: &str) -> bool {
    path.starts_with("common/scripted_effects/")
        && (source.contains('$') || source.contains("[["))
        && pdx::tokens(source).any(|t| {
            let word = &source[t.start..t.end];
            word.contains('$') || word.contains("[[")
        })
}

// Read a concrete call, either from a file or from the preceding layer
// of a preview. An unresolved placeholder is never a literal argument.
pub(super) fn literal_arguments(source: &str) -> Option<Vec<(&str, &str)>> {
    let mut tokens = pdx::tokens(source);
    if source.len() > 256 * 1024 || tokens.next()?.kind != Kind::Ident || tokens.next()?.kind != Kind::Eq || tokens.next()?.kind != Kind::Open {
        return None;
    }
    let mut args = Vec::new();
    loop {
        let key = tokens.next()?;
        if key.kind == Kind::Close {
            return tokens.next().is_none().then_some(args);
        }
        if args.len() == 128 || key.kind != Kind::Ident || source[key.start..key.end].contains(['$', '[', ']']) || tokens.next()?.kind != Kind::Eq {
            return None;
        }
        let value = tokens.next()?;
        let text = &source[value.start..value.end];
        if !matches!(value.kind, Kind::Ident | Kind::Str) || text.contains('$') {
            return None;
        }
        args.push((&source[key.start..key.end], text.trim_matches('"')));
    }
}

pub(super) fn joined(source: &str) -> Result<String, String> {
    let mut joined = String::new();
    for token in pdx::tokens(source) {
        let word = &source[token.start..token.end];
        if !word.matches('$').count().is_multiple_of(2) {
            return Err("unpaired $ in scripted effect parameter".into());
        }
        joined.push_str(word);
        joined.push(' ');
    }
    Ok(joined)
}

pub(super) fn defer(registry: &Arc<Registry>, owner: usize, name: &str, source: &str, origin: &str) -> Result<String, String> {
    if source.len() > 256 * 1024 || source.contains('\0') {
        return Err("parameterized statement exceeds 256 KiB or contains a NUL byte".into());
    }
    let body = joined(source)?;
    if body.contains("[[") && guards(&body).is_none() {
        return Err("malformed or nested conditional in effect arguments".into());
    }
    let id = statement_id(owner, source, origin);
    let mut markers = MARKERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = markers.get(&id) {
        if old.owner != owner || old.name != name || &*old.origin != origin {
            return Err("parameterized statement identifier collision".into());
        }
    } else {
        if markers.len() >= 16384 {
            return Err("too many parameterized effect statements".into());
        }
        markers.insert(id, Marker { owner, name: name.to_owned(), origin: origin.into() });
    }
    REGISTRY.get_or_init(|| registry.clone());
    // Retain every placeholder for the game's own name check. A block
    // delimits an empty substitution from the next vanilla statement.
    Ok(format!("{PREFIX}{id:016x} = {{ {body}}}"))
}

// EU4 stops reading an unquoted token at '!'. A truncated "[[" then
// makes the game's block finder restart at zero. Let the game test the
// positive condition and remove the marked body before the effect reader.
const UNLESS: &str = "__eu4h_param_unless";
const SKIP: &str = "__eu4h_param_skip";
const END: &str = "__eu4h_param_end";

pub(super) fn protect_conditions(text: String, registry: &Arc<Registry>, owner: usize, path: &str) -> String {
    if !text.contains("[[") {
        return text;
    }
    let mut output = String::new();
    let mut copied = 0;
    let mut depth = 0usize;
    let mut start = 0;
    let mut root = "";
    for t in pdx::tokens(&text) {
        match t.kind {
            Kind::Ident | Kind::Str if depth == 0 => root = text[t.start..t.end].trim_matches('"'),
            Kind::Open => {
                if depth == 0 {
                    start = t.end;
                }
                depth += 1;
            }
            Kind::Close if depth > 0 => {
                depth -= 1;
                if depth != 0 {
                    continue;
                }
                let body = &text[start..t.start];
                if !body.contains("[[")
                    || !(body.contains(PREFIX) || body.contains(super::PREFIX) || registry.tips.scripted.contains(&super::tooltip_id(owner, root)))
                {
                    continue;
                }
                output.push_str(&text[copied..start]);
                let guarded = guards(body).unwrap_or_else(|| {
                    let line = text[..start].bytes().filter(|b| *b == b'\n').count() + 1;
                    log!("effects: {path}:{line}: {root:.127}: skipping malformed or nested conditional blocks");
                    recover_guards(body)
                });
                REGISTRY.get_or_init(|| registry.clone());
                output.push_str(&guarded);
                copied = t.start;
            }
            _ => {}
        }
    }
    if copied == 0 {
        return text;
    }
    output.push_str(&text[copied..]);
    output
}

// Each [[name] ... ] has balanced square brackets. On error isolate the
// smallest complete outer guard, or stop at its enclosing brace if the
// closing bracket is missing. Never pass a truncated [[ to the game.
fn recover_guards(body: &str) -> String {
    let mut out = String::new();
    let mut copied = 0;
    let mut depth = 0usize;
    let mut braces = 0usize;
    let mut start = 0;
    let mut replace = |start: usize, end: usize, guard: Option<String>| {
        out.push_str(&body[copied..start]);
        if let Some(valid) = guard {
            out.push_str(&valid);
        } else {
            out.push(' ');
            out.extend(body[start..end].chars().filter(|c| *c == '\n'));
        }
        copied = end;
    };
    for t in pdx::tokens(body) {
        if depth > 0 {
            match t.kind {
                Kind::Open => braces += 1,
                Kind::Close if braces > 0 => braces -= 1,
                Kind::Close => {
                    replace(start, t.start, None);
                    depth = 0;
                }
                _ => {}
            }
        }
        for (i, ch) in body[t.start..t.end].match_indices(['[', ']']) {
            let at = t.start + i;
            if depth == 0 {
                if !body[at..].starts_with("[[") {
                    continue;
                }
                braces = 0;
                start = at;
            }
            if ch == "[" {
                depth += 1;
            } else {
                depth -= 1;
                if depth == 0 {
                    replace(start, at + 1, guards(&body[start..=at]));
                }
            }
        }
    }
    if depth > 0 {
        replace(start, body.len(), None);
    }
    out.push_str(&body[copied..]);
    out
}

fn guards(body: &str) -> Option<String> {
    let mut out = String::new();
    let mut copied = 0;
    let mut active = None;
    for t in pdx::tokens(body) {
        let word = &body[t.start..t.end];
        let mut parts = word.match_indices(['[', ']']);
        while let Some((i, delim)) = parts.next() {
            let at = t.start + i;
            if active.is_none() && !word[i..].starts_with("[[") {
                continue;
            }
            if delim == "[" {
                if active.is_some() || parts.next()? != (i + 1, "[") {
                    return None;
                }
                let (close, "]") = parts.next()? else {
                    return None;
                };
                let condition = &word[i + 2..close];
                let name = condition.strip_prefix('!').unwrap_or(condition);
                if name.is_empty() || name.contains('!') {
                    return None;
                }
                let negative = condition.starts_with('!');
                if negative {
                    out.push_str(&body[copied..at]);
                    out.push_str(&format!(" {UNLESS} [[{name}] {SKIP} ] "));
                    copied = t.start + close + 1;
                }
                active = Some(negative);
            } else if active.take()? {
                out.push_str(&body[copied..at]);
                out.push_str(&format!(" {END} "));
                copied = at + 1;
            }
        }
    }
    if active.is_some() {
        return None;
    }
    out.push_str(&body[copied..]);
    Some(out)
}

fn select_guards(text: &str) -> Result<std::borrow::Cow<'_, str>, String> {
    if !text.contains(UNLESS) {
        return Ok(text.into());
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut tokens = pdx::tokens(text).peekable();
    while let Some(t) = tokens.next() {
        if &text[t.start..t.end] != UNLESS {
            continue;
        }
        out.push_str(&text[copied..t.start]);
        let skip = tokens.next_if(|t| &text[t.start..t.end] == SKIP).is_some();
        let end = tokens.find(|t| &text[t.start..t.end] == END).ok_or("missing end of conditional effect")?;
        if !skip {
            out.push_str(&text[t.end..end.start]);
        }
        copied = end.end;
    }
    out.push_str(&text[copied..]);
    Ok(out.into())
}

fn expanded(call: &mut Call) {
    let Some(registry) = REGISTRY.get() else { return };
    if call.faulted() || call.caller() != call.memory().at(EFFECT_RETURN) {
        return;
    }
    let out = call.arg(2) as *mut u8;
    if out.is_null() {
        return;
    }
    // SAFETY: this caller owns an initialized local string from before
    // expansion until after its reader is destroyed. It has not yet taken
    // the pointer or size used to construct the memory stream.
    let Some(bytes) = (unsafe { game_string::text_bounded(out, MAX_TEXT) }) else { return };
    if !bytes.split(|b| *b == b'_').any(|word| word == b"eu4h") {
        return;
    }
    let (text, legacy) = physfs::decode_splice_source(bytes.to_vec());
    match replace(&text, registry) {
        Ok(Some(edited)) => {
            let bytes = physfs::encode_splice_output(edited, legacy);
            // SAFETY: the borrow above has ended and the caller still
            // owns the string. Use the game's string allocator.
            unsafe { game_string::assign(out, &bytes) };
        }
        Ok(None) => {}
        Err(why) => log!("effects: could not compile expanded script: {why}"),
    }
}

fn replace(text: &str, registry: &Registry) -> Result<Option<String>, String> {
    let selected = select_guards(text)?;
    let changed = replace_statements(&selected, registry)?;
    Ok(changed.or(match selected {
        std::borrow::Cow::Borrowed(_) => None,
        std::borrow::Cow::Owned(s) => Some(s),
    }))
}

fn replace_statements(text: &str, registry: &Registry) -> Result<Option<String>, String> {
    let mut tokens = pdx::tokens(text);
    let mut out = String::new();
    let mut copied = 0;
    while let Some(token) = tokens.next() {
        if token.kind != Kind::Ident {
            continue;
        }
        let Some(suffix) = text[token.start..token.end].strip_prefix(PREFIX) else { continue };
        if suffix.len() != 16 {
            continue;
        }
        let Ok(id) = u64::from_str_radix(suffix, 16) else { continue };
        let Some(Marker { owner, name, origin }) = MARKERS.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned() else { continue };
        let Some((registered, schema)) = registry.names.get(&name) else { continue };
        if *registered != owner || tokens.next().is_none_or(|t| t.kind != Kind::Eq) {
            continue;
        }
        let Some(open) = tokens.next().filter(|t| t.kind == Kind::Open) else { continue };
        let mut depth = 1;
        let close = loop {
            let t = tokens.next().ok_or("unclosed parameterized statement")?;
            match t.kind {
                Kind::Open => depth += 1,
                Kind::Close => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break t;
            }
        };
        let source = text[open.end..close.start].trim();
        out.push_str(&text[copied..token.start]);
        match compile(owner, schema, source, &registry.tips, &origin) {
            Ok(code) => out.push_str(&code),
            Err(why) => {
                log!("effects: {origin}: skipped expanded {name}: {why}");
                out.push(' ');
            }
        }
        copied = close.end;
        if out.len() + text.len() - copied > MAX_TEXT {
            return Err("expanded script exceeds 16 MiB".into());
        }
    }
    if copied == 0 {
        return Ok(None);
    }
    out.push_str(&text[copied..]);
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_speed::preview_parameters;

    #[test]
    fn malformed_guards_do_not_erase_vanilla_neighbors() {
        let source = "left = [Root.GetName] [[X] [[Y] bad = 1 ]\n ] right = yes [[!Z]good = yes] if = { [[!X] bad = 2 } tail = yes";
        let fixed = recover_guards(source);
        for kept in ["left = [Root.GetName]", "right", "good", "tail", UNLESS, END, "\n"] {
            assert!(fixed.contains(kept), "{fixed}");
        }
        assert!(!fixed.contains("bad") && !fixed.contains("[[!"));
    }

    #[test]
    fn negated_guards_use_only_positive_tests_in_the_game() {
        let guarded = guards("[[!X]gift = $A$] gift = { [[!X]x = 1] [[X]x = 2] }").unwrap();
        assert!(!guarded.contains('!'));
        let expanded = |args: &[(&str, &str)]| {
            let text = preview_parameters(&guarded, args).unwrap();
            select_guards(&text).unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
        };
        assert_eq!(expanded(&[("A", "10")]), "gift = 10 gift = { x = 1 }");
        assert_eq!(expanded(&[("X", "no")]), "gift = { x = 2 }");
        for s in ["[[!X]", "[[X] [[Y]gift = 1] ]", "[[X] a = 5 # ]"] {
            assert!(guards(s).is_none());
        }
    }
}
