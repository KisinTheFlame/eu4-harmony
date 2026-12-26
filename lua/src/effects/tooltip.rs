//! Tooltip bindings are field paths, never Lua expressions. Resolve the
//! shape at declaration time and leave scope names to the game's preview.
use super::{Parameter, Scalar};
use mlua::{Error, Value as LuaValue};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
pub(super) struct Tooltip {
    pub key: String,
    pub bindings: BTreeMap<String, Binding>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Binding {
    path: String,
    kind: Scalar,
}

impl Binding {
    fn new(args: &Parameter, path: &str) -> Result<Self, String> {
        if path.is_empty() || path.len() > 256 {
            return Err("expected a field path up to 256 bytes".into());
        }
        let mut current = args;
        if !matches!(args, Parameter::Scalar(..)) || path != "value" {
            for part in path.split('.') {
                current = match current {
                    Parameter::Block(fields) => &fields.get(part).ok_or_else(|| format!("unknown field in {path:?}"))?.kind,
                    Parameter::List(item) if index(part).is_some() => item,
                    Parameter::List(_) => return Err(format!("expected a one-based list index in {path:?}")),
                    Parameter::Scalar(..) => return Err(format!("cannot descend into a scalar in {path:?}")),
                };
            }
        }
        let Parameter::Scalar(kind, _) = current else { return Err(format!("{path:?} must select a scalar")) };
        Ok(Self { path: path.to_owned(), kind: *kind })
    }

    fn display(&self, raw: &Value) -> Result<String, String> {
        let mut value = raw;
        if !raw.is_string() {
            for part in self.path.split('.') {
                let next = if value.is_array() { index(part).and_then(|i| value.get(i)) } else { value.get(part) };
                // An omitted optional field or list element contributes no text.
                let Some(next) = next else { return Ok(String::new()) };
                value = next;
            }
        }
        let text = value.as_str().ok_or("expected a script scalar")?;
        if matches!(self.kind, Scalar::Country | Scalar::Province) {
            // EffectSchema::parse has validated the tag, id or reference.
            let scope = match text {
                "ROOT" => "Root".to_owned(),
                "THIS" => "This".to_owned(),
                "FROM" => "From".to_owned(),
                "PREV" => "Prev".to_owned(),
                _ => match text.strip_prefix("event_target:") {
                    Some(key) if key.contains('.') => return Err("a dotted event target is ambiguous in localisation".into()),
                    Some(key) => key.to_owned(),
                    None if self.kind == Scalar::Country => text.to_ascii_uppercase(),
                    None => text.parse::<u32>().map_err(|_| "invalid province")?.to_string(),
                },
            };
            return Ok(format!("[{scope}.GetName]"));
        }
        // A literal may not add a localisation expression, escape or line.
        if text.len() > 512 || text.chars().any(|c| c.is_control() || matches!(c, '"' | '\\' | '[' | ']' | '$' | '§' | '£' | '\u{e080}'..='\u{e0ff}')) {
            return Err(format!("{} is too long or contains localisation markup", self.path));
        }
        Ok(text.to_owned())
    }
}

fn index(part: &str) -> Option<usize> {
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<usize>().ok()?.checked_sub(1)
}

impl Tooltip {
    pub fn read(value: LuaValue, args: &Parameter, has_text: &dyn Fn(&str) -> bool, left: &mut usize) -> mlua::Result<Option<Self>> {
        let mut bindings = BTreeMap::new();
        let key = match value {
            LuaValue::Nil => return Ok(None),
            LuaValue::String(key) => key,
            LuaValue::Table(t) => {
                for pair in t.pairs::<LuaValue, LuaValue>() {
                    if !matches!(pair?.0, LuaValue::String(s) if matches!(s.as_bytes().as_ref(), b"key" | b"values")) {
                        return Err(Error::runtime("expected only key and values"));
                    }
                }
                let LuaValue::String(key) = t.raw_get("key")? else { return Err(Error::runtime("expected a localisation key")) };
                let LuaValue::Table(values) = t.raw_get("values")? else { return Err(Error::runtime("expected a values table")) };
                for pair in values.pairs::<LuaValue, LuaValue>() {
                    if bindings.len() == 32 || *left == 0 {
                        return Err(Error::runtime("too many tooltip bindings"));
                    }
                    *left -= 1;
                    let (LuaValue::String(name), LuaValue::String(path)) = pair? else {
                        return Err(Error::runtime("expected placeholder names and field paths"));
                    };
                    let name = name.to_str()?;
                    if name.len() > 127 || !eu4_harmony_loc::valid_key(&name) {
                        return Err(Error::runtime("invalid placeholder name"));
                    }
                    let binding = Binding::new(args, &path.to_str()?).map_err(Error::runtime)?;
                    bindings.insert(name.to_string(), binding);
                }
                key
            }
            _ => return Err(Error::runtime("expected a localisation key or a table with key and values")),
        };
        let key = key.to_str()?;
        if key.len() > 127 || !eu4_harmony_loc::valid_key(&key) || !has_text(&key) {
            return Err(Error::runtime("expected a localisation key from this mod up to 127 bytes"));
        }
        Ok(Some(Self { key: key.to_owned(), bindings }))
    }

    pub fn render(&self, text: &str, raw: &Value) -> Result<String, String> {
        if text.len() > 4096 {
            return Err("tooltip template exceeds 4096 bytes".into());
        }
        let values = self.bindings.iter().map(|(name, binding)| Ok((name.as_str(), binding.display(raw)?))).collect::<Result<Vec<_>, String>>()?;
        let args: Vec<_> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let filled = eu4_harmony_loc::fill(text, &args);
        if filled.len() > 4096 {
            return Err("filled tooltip exceeds 4096 bytes".into());
        }
        Ok(filled)
    }
}
