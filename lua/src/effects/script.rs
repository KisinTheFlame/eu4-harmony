//! Read a sequence of registered effect statements, never a whole event or
//! arbitrary game code. The declaration bounds recursion and distinguishes
//! repeated list entries from accidental duplicate keys.
use super::{Conversion, Effect, EffectScope, Extension, Parameter, Queue};
use eu4_harmony_manifest::pdx::{tokenize, Kind, Token};
use serde_json::{Map, Value};
use std::sync::Arc;

/// Plain declaration data for script loading threads. No Lua handles.
pub struct EffectSchema {
    name: String,
    scope: Option<super::EffectScopeKind>,
    args: Parameter,
    tooltip: Option<super::Tooltip>,
}

#[derive(PartialEq)]
pub struct EffectTemplate {
    name: String,
    raw: Value,
    targets: Vec<String>,
}

impl EffectTemplate {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn event_targets(&self) -> &[String] {
        &self.targets
    }
    pub fn cost(&self) -> usize {
        super::cost(&self.raw) + self.name.len() + self.targets.iter().map(|s| s.len() + super::NODE).sum::<usize>()
    }
}

impl EffectSchema {
    pub fn check_scope(&self, actual: super::EffectScopeKind) -> Result<(), String> {
        self.scope.map_or(Ok(()), |required| required.check_name(actual.name()))
    }

    pub fn tooltip(&self) -> Option<&str> {
        self.tooltip.as_ref().map(|tip| tip.key.as_str())
    }

    pub fn has_bindings(&self) -> bool {
        self.tooltip.as_ref().is_some_and(|tip| !tip.bindings.is_empty())
    }

    pub fn render_tooltip(&self, source: &str, text: &str) -> Result<String, String> {
        let tip = self.tooltip.as_ref().ok_or("missing tooltip")?;
        tip.render(text, &self.parse(source)?.raw)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Use the same reader and conversion as a fake game. Defer only typed
    /// references until execution. A quoted string resembling a reference
    /// in a string field must never cause a native scope switch.
    pub fn parse(&self, source: &str) -> Result<EffectTemplate, String> {
        let tokens = checked_tokens(source)?;
        let mut reader = Reader { source, remaining: &tokens };
        if reader.key()? != self.name {
            return Err("effect name differs from its declaration".into());
        }
        let mut raw = reader.value(&self.args)?;
        if !reader.remaining.is_empty() {
            return Err("expected a single effect statement".into());
        }
        let mut ctx = Conversion::new(None);
        self.args.convert(&mut raw, &self.name, &mut ctx)?;
        Ok(EffectTemplate { name: self.name.clone(), raw, targets: ctx.refs.into_iter().collect() })
    }
}

fn checked_tokens(source: &str) -> Result<Vec<Token>, String> {
    if source.len() > 256 * 1024 || source.contains('\0') {
        return Err("effect script exceeds 256 KiB or contains a NUL byte".into());
    }
    Ok(tokenize(source))
}

impl Extension {
    pub fn effect_schemas(&self) -> impl Iterator<Item = EffectSchema> + '_ {
        self.effects.iter().map(|(name, def)| EffectSchema { name: name.clone(), scope: def.scope, args: def.args.clone(), tooltip: def.tooltip.clone() })
    }

    /// The native host owns a single ordered queue across extensions. Resolve
    /// references against the current world only when this call gets its turn.
    pub fn run_template(&self, template: &EffectTemplate, scope: EffectScope) -> Result<(), String> {
        let session = self.active_session()?;
        let definition = self.effects.get(template.name()).ok_or("effect is no longer registered")?;
        let call = definition.prepare(template.name.clone(), template.raw.clone(), Arc::new(scope), session)?;
        call.check(self.host.as_ref())?;
        self.invoke_effect(call);
        Ok(())
    }

    /// Reject the whole submission on any parse, target or capacity error.
    pub fn queue_effect_script(&self, source: &str, scope: EffectScope) -> Result<(), String> {
        let session = self.active_session()?;
        let tokens = checked_tokens(source)?;
        let mut reader = Reader { source, remaining: &tokens };
        let scope = Arc::new(scope);
        let mut batch = Queue::default();
        while let Some(start) = reader.remaining.first() {
            reader.statement(self, scope.clone(), session).and_then(|call| batch.push(call, self.host.as_ref())).map_err(|why| {
                let line = 1 + source[..start.start].bytes().filter(|&b| b == b'\n').count();
                format!("effect script line {line}: {why}")
            })?;
        }
        self.enqueue(batch)
    }
}

struct Reader<'a> {
    source: &'a str,
    remaining: &'a [Token],
}

impl<'a> Reader<'a> {
    fn statement(&mut self, extension: &Extension, scope: Arc<EffectScope>, session: u64) -> Result<Effect, String> {
        let name = self.key()?;
        let definition = extension.effects.get(name).ok_or_else(|| format!("no registered effect {name:?}"))?;
        let raw = self.value(&definition.args).map_err(|why| format!("{name}: {why}"))?;
        definition.prepare(name.to_owned(), raw, scope, session)
    }

    fn consume(&mut self, kind: Kind) -> bool {
        if self.remaining.first().is_some_and(|t| t.kind == kind) {
            self.remaining = &self.remaining[1..];
            true
        } else {
            false
        }
    }

    fn key(&mut self) -> Result<&'a str, String> {
        let Some(key) = self.remaining.first() else { return Err("missing closing brace".into()) };
        if !self.consume(Kind::Ident) {
            return Err("expected a name".into());
        }
        let name = &self.source[key.start..key.end];
        if !self.consume(Kind::Eq) {
            return Err(format!("expected '=' after {name:?}"));
        }
        Ok(name)
    }

    fn value(&mut self, kind: &Parameter) -> Result<Value, String> {
        match kind {
            Parameter::Scalar(..) => {
                let Some(token) = self.remaining.first() else { return Err("missing value".into()) };
                let text = &self.source[token.start..token.end];
                if self.consume(Kind::Str) {
                    return text[1..].strip_suffix('"').map(Value::from).ok_or_else(|| "unterminated string".into());
                }
                if !self.consume(Kind::Ident) {
                    return Err("expected a scalar".into());
                }
                Ok(Value::from(text))
            }
            Parameter::Block(fields) => {
                if !self.consume(Kind::Open) {
                    return Err("expected a block".into());
                }
                let mut given = Map::new();
                while !self.consume(Kind::Close) {
                    let key = self.key()?;
                    let field = fields.get(key).ok_or_else(|| format!("unknown field {key:?}"))?;
                    if let Parameter::List(item) = &field.kind {
                        // A list can be one brace-delimited sequence or
                        // repeated assignments of individual elements.
                        let list = given.entry(key).or_insert_with(|| Value::Array(Vec::new()));
                        let Value::Array(items) = list else { unreachable!() };
                        let one_block = matches!(**item, Parameter::Block(_)) && self.remaining.get(2).is_some_and(|t| t.kind == Kind::Eq);
                        if !one_block && self.consume(Kind::Open) {
                            self.list(item, items).map_err(|why| format!("{key}: {why}"))?;
                        } else {
                            items.push(self.value(item).map_err(|why| format!("{key}: {why}"))?);
                        }
                    } else {
                        if given.contains_key(key) {
                            return Err(format!("duplicate field {key:?}"));
                        }
                        let value = self.value(&field.kind).map_err(|why| format!("{key}: {why}"))?;
                        given.insert(key.to_owned(), value);
                    }
                }
                Ok(Value::Object(given))
            }
            Parameter::List(item) => {
                if !self.consume(Kind::Open) {
                    return Err("expected a list".into());
                }
                let mut items = Vec::new();
                self.list(item, &mut items)?;
                Ok(Value::Array(items))
            }
        }
    }

    fn list(&mut self, item: &Parameter, items: &mut Vec<Value>) -> Result<(), String> {
        while !self.consume(Kind::Close) {
            items.push(self.value(item)?);
        }
        Ok(())
    }
}
