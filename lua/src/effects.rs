//! Registered effect arguments. Validate and copy the whole invocation before
//! queuing it. A queued call keeps no Lua objects, even across extension reload.
mod declaration;
pub use declaration::Scope as EffectScopeKind;
mod script;
mod tooltip;
pub use script::{EffectSchema, EffectTemplate};
use tooltip::Tooltip;

use crate::{values::JSON_NODE_COST as NODE, Arg, Extension};
use eu4_harmony_remote::{CountryTag, Date};
use mlua::{Error, Function, Table, Value as LuaValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    num::NonZeroU32,
    sync::Arc,
};

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub country: Option<CountryTag>,
    pub province: Option<NonZeroU32>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EffectScope {
    pub country: Option<CountryTag>,
    pub province: Option<NonZeroU32>,
    pub root: Option<Target>,
    pub from: Option<Target>,
    pub prev: Option<Target>,
    #[serde(default)]
    pub targets: BTreeMap<String, Target>,
}

impl EffectScope {
    /// A country acting now or supplied as a typed argument must be live.
    /// Parent scopes can describe a historical country or a rebel source.
    pub fn check_targets(&self, args: &[Target], mut check: impl FnMut(Target, bool) -> Result<(), String>) -> Result<(), String> {
        let current = Target { country: self.country, province: self.province };
        if current != Target::default() {
            check(current, self.province.is_none())?;
        }
        for target in [self.root, self.from, self.prev].into_iter().flatten().chain(self.targets.values().copied()) {
            if target != current {
                check(target, false)?;
            }
        }
        for &target in args {
            if target != current || self.province.is_some() {
                check(target, true)?;
            }
        }
        Ok(())
    }

    fn target(&self, name: &str) -> Option<Target> {
        let current = Target { country: self.country, province: self.province };
        match name {
            "THIS" => Some(current),
            "ROOT" => Some(self.root.unwrap_or(current)),
            "FROM" => self.from,
            "PREV" => self.prev,
            _ => self.targets.get(name.strip_prefix("event_target:")?).copied(),
        }
    }
}

// Charge shared scopes on every call because each task gets a separate Lua
// copy. The budget estimates work and retained data, not allocator usage.
pub const MAX_CALLS: usize = 4096;
pub const WARN_CALLS: usize = 1024;
pub const BUDGET: usize = 4 * 1024 * 1024;

/// Bound the fake game's Lua input before expanding shared tables.
pub fn effect_input(value: &LuaValue) -> Result<Value, String> {
    crate::values::to_json_bounded(value, BUDGET)
}

fn cost(value: &Value) -> usize {
    NODE + match value {
        Value::String(s) => s.len(),
        Value::Array(items) => items.iter().map(cost).sum(),
        Value::Object(fields) => fields.iter().map(|(k, v)| k.len() + cost(v)).sum(),
        _ => 0,
    }
}

#[derive(Default)]
pub(super) struct Queue {
    calls: VecDeque<Effect>,
    warned: bool,
    cost: usize,
}

struct Effect {
    name: String,
    value: Value,
    scope: Arc<EffectScope>,
    targets: Vec<Target>,
    session: u64,
}

impl Effect {
    fn cost(&self) -> usize {
        self.name.len() + cost(&self.value) + self.scope.targets.keys().map(|k| NODE + k.len()).sum::<usize>()
    }
    fn check(&self, host: &dyn crate::Host) -> Result<(), String> {
        host.check_effect_targets(&self.scope, &self.targets)
    }
}

impl Queue {
    fn push(&mut self, call: Effect, host: &dyn crate::Host) -> Result<(), String> {
        let total = self.cost + call.cost();
        check_capacity(self.calls.len() + 1, total)?;
        call.check(host)?;
        self.cost = total;
        self.calls.push_back(call);
        Ok(())
    }
}

fn check_capacity(count: usize, cost: usize) -> Result<(), String> {
    if count > MAX_CALLS {
        return Err(format!("effect queue exceeds {MAX_CALLS} calls"));
    }
    if cost > BUDGET {
        return Err("effect queue exceeds its 4 MiB argument budget".into());
    }
    Ok(())
}

pub(super) struct Definition {
    scope: Option<declaration::Scope>,
    args: Parameter,
    tooltip: Option<Tooltip>,
    run: Function,
}

#[derive(Clone, PartialEq)]
enum Parameter {
    Scalar(Scalar, Box<declaration::Rules>),
    Block(BTreeMap<String, Field>),
    List(Box<Parameter>),
}

#[derive(Clone, PartialEq)]
struct Field {
    optional: bool,
    default: Option<String>,
    kind: Parameter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scalar {
    Auto,
    Integer,
    Number,
    Boolean,
    String,
    Country,
    Province,
    Date,
}

pub(super) fn read(handlers: &Table, has_text: &dyn Fn(&str) -> bool) -> mlua::Result<BTreeMap<String, Definition>> {
    let mut effects = BTreeMap::new();
    let Some(table) = handlers.raw_get::<Option<Table>>("effects")? else { return Ok(effects) };
    // Independent limits keep one declaration small and bound expansion
    // when many names reuse the same Lua table.
    let mut remaining = 16_384;
    for pair in table.pairs::<LuaValue, LuaValue>() {
        if remaining == 0 {
            return Err(Error::runtime("too many effect declarations"));
        }
        let (LuaValue::String(key), value) = pair? else { return Err(Error::runtime("effect names must be strings")) };
        let name = key.to_str()?;
        if name.len() > 127
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
            || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(Error::runtime(format!("invalid effect name {name:?}, expected [a-z][a-z0-9_]* up to 127 bytes")));
        }
        let definition = match value {
            LuaValue::Function(run) => {
                remaining -= 1;
                Definition { scope: None, args: Parameter::scalar(Scalar::Auto), tooltip: None, run }
            }
            LuaValue::Table(t) => {
                for key in t.pairs::<LuaValue, LuaValue>() {
                    if !matches!(key?.0, LuaValue::String(s) if matches!(s.as_bytes().as_ref(), b"args" | b"run" | b"tooltip" | b"scope")) {
                        return Err(Error::runtime(format!("effect {name:?} accepts only args, scope, tooltip and run")));
                    }
                }
                let LuaValue::Function(run) = t.raw_get("run")? else { return Err(Error::runtime(format!("effect {name:?} needs a run function"))) };
                let limit = remaining.min(1024);
                let mut left = limit;
                let scope = declaration::Scope::read(&t, &name)?;
                let args = Parameter::read(t.raw_get("args")?, &name, &mut left, 0, false)?.kind;
                let tooltip =
                    Tooltip::read(t.raw_get("tooltip")?, &args, has_text, &mut left).map_err(|e| Error::runtime(format!("effect {name:?} tooltip: {e}")))?;
                remaining -= limit - left;
                Definition { scope, args, tooltip, run }
            }
            _ => return Err(Error::runtime(format!("effect {name:?} needs a function or a table with args and run"))),
        };
        effects.insert(name.to_string(), definition);
    }
    Ok(effects)
}

impl Parameter {
    // The same traversal handles script compilation, fake inputs and delivery.
    // Keep script spelling for localisation until an actual scope is available.
    fn convert(&self, value: &mut Value, path: &str, ctx: &mut Conversion) -> Result<(), String> {
        match self {
            Self::Scalar(kind, rules) => {
                ctx.scalar(*kind, rules, value).map_err(|why| format!("{path}: {why}"))?;
            }
            Self::List(item) => {
                if value.as_object().is_some_and(|v| v.is_empty()) {
                    *value = Value::Array(Vec::new());
                }
                let Value::Array(items) = value else { return Err(format!("{path}: expected a list")) };
                for (i, v) in items.iter_mut().enumerate() {
                    item.convert(v, &format!("{path}[{}]", i + 1), ctx)?;
                }
            }
            Self::Block(fields) => {
                let Value::Object(given) = value else { return Err(format!("{path}: expected a block")) };
                if let Some(key) = given.keys().find(|k| !fields.contains_key(*k)) {
                    return Err(format!("{path}.{key}: unknown field"));
                }
                for (key, field) in fields {
                    let here = format!("{path}.{key}");
                    if let Some(default) = &field.default {
                        if !given.contains_key(key) {
                            ctx.remaining = ctx.remaining.checked_sub(NODE + key.len() + default.len()).ok_or("effect defaults exceed the argument budget")?;
                            given.insert(key.clone(), Value::String(default.clone()));
                        }
                    }
                    if let Some(v) = given.get_mut(key) {
                        field.kind.convert(v, &here, ctx)?;
                    } else if !field.optional {
                        return Err(format!("{here}: missing field"));
                    }
                }
            }
        }
        Ok(())
    }
}

struct Conversion<'a> {
    scope: Option<&'a EffectScope>,
    refs: BTreeSet<String>,
    targets: Vec<Target>,
    remaining: usize,
}

impl<'a> Conversion<'a> {
    fn new(scope: Option<&'a EffectScope>) -> Self {
        Self { scope, refs: BTreeSet::new(), targets: Vec::new(), remaining: BUDGET }
    }

    fn scalar(&mut self, kind: Scalar, rules: &declaration::Rules, value: &mut Value) -> Result<(), String> {
        if let (Scalar::Country | Scalar::Province, Value::String(text)) = (kind, &*value) {
            let reference = if let Some(key) = text.strip_prefix("event_target:") {
                if key.is_empty() || key.len() > 127 || !key.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)) {
                    return Err(format!("invalid event target name {key:?}"));
                }
                self.refs.insert(key.to_owned());
                if self.refs.len() > 32 {
                    return Err("more than 32 event targets in one effect".into());
                }
                true
            } else {
                matches!(text.as_str(), "ROOT" | "FROM" | "PREV" | "THIS")
            };
            if reference && self.scope.is_none() {
                return Ok(());
            }
        }
        let converted = if let Some(scope) = self.scope {
            kind.convert(value.take(), scope, &mut self.targets)?
        } else {
            kind.convert(value.clone(), &EffectScope::default(), &mut Vec::new())?
        };
        rules.check(&converted)?;
        if self.scope.is_some() {
            *value = converted;
        }
        Ok(())
    }
}

impl Scalar {
    fn convert(self, value: Value, scope: &EffectScope, targets: &mut Vec<Target>) -> Result<Value, String> {
        let text = match value {
            Value::String(s) => s,
            Value::Number(n) if matches!(self, Self::Auto | Self::Number) => return Ok(Value::Number(n)),
            Value::Number(n) if matches!(self, Self::Integer | Self::Province) => n.to_string(),
            Value::Bool(_) if matches!(self, Self::Boolean) => return Ok(value),
            _ => return Err("expected a scalar of the declared type".into()),
        };
        let number = || text.parse::<i64>().ok().map(Value::from).or_else(|| text.parse::<f64>().ok().filter(|v| v.is_finite()).map(Value::from));
        let result = match self {
            Self::Auto => return Ok(number().unwrap_or(Value::String(text))),
            Self::String => return Ok(Value::String(text)),
            Self::Integer => text.parse::<i64>().ok().map(Value::from),
            Self::Number => number(),
            Self::Boolean => match text.as_str() {
                "yes" => Some(Value::Bool(true)),
                "no" => Some(Value::Bool(false)),
                _ => None,
            },
            Self::Country => CountryTag::parse(&text).or_else(|| scope.target(&text)?.country).map(|tag| {
                targets.push(Target { country: Some(tag), province: None });
                json!(tag)
            }),
            Self::Province => text.parse::<NonZeroU32>().ok().or_else(|| scope.target(&text)?.province).map(|id| {
                targets.push(Target { country: None, province: Some(id) });
                json!(id)
            }),
            Self::Date => Date::parse(&text).map(|date| {
                let (year, month, day) = date.ymd();
                json!({ "year": year, "month": month, "day": day })
            }),
        };
        result.ok_or_else(|| format!("invalid {self:?} value {text:?}"))
    }
}

impl Extension {
    pub(super) fn same_effect_declarations(&self, old: &Self) -> bool {
        self.effects.len() == old.effects.len()
            && self.effects.iter().all(|(name, effect)| {
                old.effects.get(name).is_some_and(|other| other.scope == effect.scope && other.args == effect.args && other.tooltip == effect.tooltip)
            })
    }

    fn active_session(&self) -> Result<u64, String> {
        if self.state().stopped.is_some() {
            return Err("cannot queue an effect for a stopped extension".into());
        }
        self.host.effect_session().ok_or_else(|| "an effect needs a session".into())
    }

    /// Validate a test's Lua arguments by the same rules as a script.
    pub fn queue_effect(&self, name: String, value: Value, scope: EffectScope) -> Result<(), String> {
        let session = self.active_session()?;
        let definition = self.effects.get(&name).ok_or_else(|| format!("no registered effect {name:?}"))?;
        let call = definition.prepare(name, value, Arc::new(scope), session)?;
        let mut batch = Queue::default();
        batch.push(call, self.host.as_ref())?;
        self.enqueue(batch)
    }

    fn enqueue(&self, batch: Queue) -> Result<(), String> {
        let mut state = self.state();
        if state.stopped.is_some() {
            return Err("cannot queue an effect for a stopped extension".into());
        }
        let pending = &mut state.pending_effects;
        check_capacity(pending.calls.len() + batch.calls.len(), pending.cost + batch.cost)?;
        pending.cost += batch.cost;
        pending.calls.extend(batch.calls);
        Ok(())
    }

    pub(super) fn queued_effects(&self) -> usize {
        if self.effects.is_empty() {
            return 0;
        }
        self.state().pending_effects.calls.len()
    }

    // Leave deferred work in the bounded queue. A handler can append work
    // but cannot use the current frame's snapshot to execute it immediately.
    pub(super) fn run_effects(&self, count: usize, deadline: std::time::Instant) {
        let warn = {
            let mut state = self.state();
            let q = &mut state.pending_effects;
            let warn = count >= WARN_CALLS && !q.warned;
            q.warned = count >= WARN_CALLS;
            warn
        };
        if warn {
            self.log(&format!("high effect count: {count} calls queued for one frame"));
        }
        for i in 0..count {
            if i != 0 && std::time::Instant::now() >= deadline {
                break;
            }
            let call = {
                let mut state = self.state();
                if state.stopped.is_some() {
                    break;
                }
                let q = &mut state.pending_effects;
                let Some(call) = q.calls.pop_front() else { break };
                q.cost -= call.cost();
                if q.calls.len() < WARN_CALLS {
                    q.warned = false;
                }
                call
            };
            if self.host.effect_session() != Some(call.session) {
                continue;
            }
            let name = &call.name;
            if let Err(why) = call.check(self.host.as_ref()) {
                self.error(&format!("effects.{name}"), &format!("skipped invalid target: {why}"));
            } else {
                self.invoke_effect(call);
            }
        }
    }

    fn invoke_effect(&self, call: Effect) {
        let handler = self.effects[&call.name].run.clone();
        self.run_handler(&format!("effects.{}", call.name), handler, &[Arg::Json(call.value), Arg::Json(json!(&*call.scope))]);
    }
}

impl Definition {
    fn prepare(&self, name: String, raw: Value, scope: Arc<EffectScope>, session: u64) -> Result<Effect, String> {
        if let Some(required) = self.scope {
            required.check(&scope).map_err(|why| format!("{name}: {why}"))?;
        }
        let mut value = raw;
        let mut ctx = Conversion::new(Some(&scope));
        self.args.convert(&mut value, &name, &mut ctx)?;
        let targets = ctx.targets;
        Ok(Effect { name, value, scope, targets, session })
    }
}
