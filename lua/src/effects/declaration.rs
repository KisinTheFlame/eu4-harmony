//! Read the schema once. Descriptors extend shorthand fields without
//! reserving ordinary field names such as "type" in existing blocks.
use super::{Conversion, EffectScope, Field, Parameter, Scalar};
use mlua::{Error, Result, Table, Value as LuaValue};
use serde_json::{Number, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    Country,
    Province,
}

impl Scope {
    pub(super) fn read(t: &Table, name: &str) -> Result<Option<Self>> {
        Ok(match t.raw_get::<LuaValue>("scope")? {
            LuaValue::Nil => None,
            LuaValue::String(s) if s.as_bytes() == b"country" => Some(Self::Country),
            LuaValue::String(s) if s.as_bytes() == b"province" => Some(Self::Province),
            _ => return Err(Error::runtime(format!("{name}: expected country or province scope"))),
        })
    }

    pub(super) fn check(self, scope: &EffectScope) -> std::result::Result<(), String> {
        // Province scopes may carry the owner's country as well.
        let actual = if scope.province.is_some() {
            "province"
        } else if scope.country.is_some() {
            "country"
        } else {
            "none"
        };
        self.check_name(actual)
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Country => "country",
            Self::Province => "province",
        }
    }

    pub(super) fn check_name(self, actual: &str) -> std::result::Result<(), String> {
        let expected = self.name();
        if actual != expected {
            return Err(format!("expected {expected} scope, got {actual}"));
        }
        Ok(())
    }
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Rules {
    min: Option<Number>,
    max: Option<Number>,
    choices: BTreeSet<String>,
}

fn less(a: &Number, b: &Number) -> bool {
    match (a.as_i64(), b.as_i64()) {
        (Some(a), Some(b)) => a < b,
        _ => a.as_f64() < b.as_f64(),
    }
}

impl Rules {
    pub(super) fn check(&self, value: &Value) -> std::result::Result<(), String> {
        if let Value::Number(n) = value {
            if let Some(min) = &self.min {
                if less(n, min) {
                    return Err(format!("expected at least {min}, got {n}"));
                }
            }
            if let Some(max) = &self.max {
                if less(max, n) {
                    return Err(format!("expected at most {max}, got {n}"));
                }
            }
        }
        if !self.choices.is_empty() && !value.as_str().is_some_and(|s| self.choices.contains(s)) {
            return Err(format!("expected one of {:?}, got {value}", self.choices));
        }
        Ok(())
    }
}

fn scalar(name: &str, path: &str) -> Result<Scalar> {
    Ok(match name {
        "integer" => Scalar::Integer,
        "number" => Scalar::Number,
        "boolean" => Scalar::Boolean,
        "string" => Scalar::String,
        "country" => Scalar::Country,
        "province" => Scalar::Province,
        "date" => Scalar::Date,
        _ => return Err(Error::runtime(format!("{path}: unknown effect parameter type {name:?}"))),
    })
}

fn bound(t: &Table, key: &str, kind: Scalar, path: &str) -> Result<Option<Number>> {
    let value = t.raw_get::<LuaValue>(key)?;
    if value.is_nil() {
        return Ok(None);
    }
    let n = match kind {
        Scalar::Integer => crate::values::as_integer(&value).map(Number::from),
        Scalar::Number => match value {
            LuaValue::Integer(i) => Some(Number::from(i)),
            LuaValue::Number(n) => Number::from_f64(n),
            _ => None,
        },
        _ => None,
    };
    n.map(Some).ok_or_else(|| Error::runtime(format!("{path}: invalid {key} for {kind:?}")))
}

fn charge(left: &mut usize, path: &str) -> Result<()> {
    *left = left.checked_sub(1).ok_or_else(|| Error::runtime(format!("{path}: effect declaration too large or cyclic")))?;
    Ok(())
}

impl Parameter {
    pub(super) fn scalar(kind: Scalar) -> Self {
        Self::Scalar(kind, Box::default())
    }

    pub(super) fn read(value: LuaValue, path: &str, left: &mut usize, depth: usize, named: bool) -> Result<Field> {
        if depth > 16 {
            return Err(Error::runtime(format!("{path}: effect declaration too large or cyclic")));
        }
        charge(left, path)?;
        let mut optional = false;
        let kind = match value {
            LuaValue::String(s) => {
                let ty = s.to_str()?;
                optional = named && ty.ends_with('?');
                Self::scalar(scalar(if optional { &ty[..ty.len() - 1] } else { &ty }, path)?)
            }
            LuaValue::Table(t) => {
                if let LuaValue::String(ty) = t.raw_get("type")? {
                    let ty = ty.to_str()?;
                    // Use raw reads throughout declaration loading. A metatable
                    // must not supply an option or execute during validation.
                    let mut descriptor = matches!(&*ty, "block" | "list" | "enum");
                    for key in ["min", "max", "optional", "default"] {
                        match t.raw_get::<LuaValue>(key)? {
                            LuaValue::Nil | LuaValue::Table(_) => {}
                            LuaValue::String(s) if scalar(s.to_str()?.trim_end_matches('?'), path).is_ok() => {}
                            _ => descriptor = true,
                        }
                    }
                    if descriptor {
                        return Self::descriptor(&t, &ty, path, left, depth, named);
                    }
                }
                Self::fields(t, path, left, depth, true)?
            }
            _ => return Err(Error::runtime(format!("{path}: expected a parameter type or a table of fields"))),
        };
        Ok(Field { kind, optional, default: None })
    }

    fn fields(t: Table, path: &str, left: &mut usize, depth: usize, list: bool) -> Result<Self> {
        let mut fields = BTreeMap::new();
        let mut pairs = t.pairs::<LuaValue, LuaValue>();
        while let Some(pair) = pairs.next() {
            let (key, value) = pair?;
            if list && matches!(key, LuaValue::Integer(1)) && fields.is_empty() && pairs.next().is_none() {
                return Ok(Self::List(Box::new(Self::read(value, path, left, depth + 1, false)?.kind)));
            }
            let LuaValue::String(key) = key else { return Err(Error::runtime(format!("{path}: expected named fields or one list element type"))) };
            let key = key.to_str()?;
            if key.is_empty() || key.len() > 127 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return Err(Error::runtime(format!("{path}: invalid field name {key:?}")));
            }
            let field = Self::read(value, &format!("{path}.{key}"), left, depth + 1, true)?;
            fields.insert(key.to_string(), field);
        }
        Ok(Self::Block(fields))
    }

    fn descriptor(t: &Table, ty: &str, path: &str, left: &mut usize, depth: usize, named: bool) -> Result<Field> {
        for pair in t.pairs::<String, LuaValue>() {
            let (key, _) = pair?;
            let valid = match key.as_str() {
                "type" => true,
                "optional" => named,
                "default" => named && !matches!(ty, "list" | "block"),
                "min" | "max" => matches!(ty, "integer" | "number"),
                "values" => ty == "enum",
                "items" => ty == "list",
                "fields" => ty == "block",
                _ => false,
            };
            if !valid {
                return Err(Error::runtime(format!("{path}: unexpected {key:?} for {ty}")));
            }
        }
        let optional = match t.raw_get("optional")? {
            LuaValue::Nil => false,
            LuaValue::Boolean(v) => v,
            _ => return Err(Error::runtime(format!("{path}: optional must be a boolean"))),
        };
        let kind = match ty {
            "block" => Self::fields(t.raw_get("fields")?, path, left, depth, false)?,
            "list" => Self::List(Box::new(Self::read(t.raw_get("items")?, path, left, depth + 1, false)?.kind)),
            "enum" => {
                let values: Table = t.raw_get("values")?;
                let mut choices = BTreeSet::new();
                for pair in values.pairs::<LuaValue, LuaValue>() {
                    charge(left, path)?;
                    let (key, value) = pair?;
                    let (LuaValue::Integer(i), LuaValue::String(s)) = (key, value) else {
                        return Err(Error::runtime(format!("{path}: expected a list of enum strings")));
                    };
                    let s = s.to_str()?;
                    if i < 1 || i as usize > values.raw_len() || s.is_empty() || s.len() > 127 || !choices.insert(s.to_string()) {
                        return Err(Error::runtime(format!("{path}: invalid or duplicate enum value {s:?}")));
                    }
                }
                if choices.is_empty() || choices.len() != values.raw_len() {
                    return Err(Error::runtime(format!("{path}: expected a nonempty list of enum strings")));
                }
                Self::Scalar(Scalar::String, Box::new(Rules { choices, ..Default::default() }))
            }
            _ => {
                let kind = scalar(ty, path)?;
                let min = bound(t, "min", kind, path)?;
                let max = bound(t, "max", kind, path)?;
                if min.as_ref().zip(max.as_ref()).is_some_and(|(a, b)| less(b, a)) {
                    return Err(Error::runtime(format!("{path}: min exceeds max")));
                }
                Self::Scalar(kind, Box::new(Rules { min, max, ..Default::default() }))
            }
        };
        let default = match t.raw_get("default")? {
            LuaValue::Nil => None,
            LuaValue::Boolean(b) if matches!(kind, Self::Scalar(Scalar::Boolean, _)) => Some(if b { "yes" } else { "no" }.to_owned()),
            LuaValue::String(s) if s.as_bytes().len() <= 512 && !s.as_bytes().contains(&0) => Some(s.to_str()?.to_string()),
            LuaValue::Integer(i) if matches!(kind, Self::Scalar(Scalar::Number | Scalar::Integer | Scalar::Province, _)) => Some(i.to_string()),
            LuaValue::Number(n) if n.is_finite() && matches!(kind, Self::Scalar(Scalar::Number | Scalar::Integer | Scalar::Province, _)) => Some(n.to_string()),
            _ => return Err(Error::runtime(format!("{path}: invalid default"))),
        };
        if let Some(text) = &default {
            kind.convert(&mut Value::String(text.clone()), path, &mut Conversion::new(None)).map_err(Error::runtime)?;
        }
        Ok(Field { kind, optional, default })
    }
}
