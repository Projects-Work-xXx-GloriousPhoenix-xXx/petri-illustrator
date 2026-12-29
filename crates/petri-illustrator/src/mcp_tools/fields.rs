//! Reading the fields of an operation.

use eframe::egui::Pos2;
use petri_core::{Delay, ParameterTarget, ParameterValue};
use serde_json::Value;

pub(super) fn number(op: &Value, field: &str) -> Result<Option<f64>, String> {
    match op.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("`{field}` must be a number")),
    }
}

pub(super) fn integer(op: &Value, field: &str) -> Result<Option<i64>, String> {
    match op.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("`{field}` must be a whole number")),
    }
}

/// Whether a place is one for all the copies of its object.
pub(super) fn shared(op: &Value) -> Result<Option<bool>, String> {
    match op.get("shared") {
        None => Ok(None),
        Some(Value::Bool(shared)) => Ok(Some(*shared)),
        Some(_) => Err("`shared` is true or false".to_owned()),
    }
}

/// The `count` of an object.
pub(super) fn count(op: &Value) -> Result<Option<u32>, String> {
    let Some(n) = integer(op, "count")? else {
        return Ok(None);
    };
    (u32::try_from(n).ok().filter(|&n| n > 0))
        .map(Some)
        .ok_or_else(|| "`count` is a whole number from 1".to_owned())
}

pub(crate) fn text<'a>(op: &'a Value, field: &str) -> Option<&'a str> {
    op.get(field).and_then(Value::as_str)
}

pub(crate) fn required<'a>(op: &'a Value, field: &str) -> Result<&'a str, String> {
    text(op, field).ok_or_else(|| format!("`{field}` is required"))
}

pub(crate) fn names(op: &Value, field: &str) -> Result<Vec<String>, String> {
    match op.get(field) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`{field}` must hold strings"))
            })
            .collect(),
        Some(Value::String(one)) => Ok(vec![one.clone()]),
        _ => Err(format!("`{field}` (a list of elements) is required")),
    }
}

pub(super) fn parse_delay(v: &Value) -> Result<Delay, String> {
    let delay = match v {
        Value::Number(n) => Delay::Constant {
            value: n.as_f64().unwrap_or(0.0),
        },
        other => serde_json::from_value(other.clone()).map_err(|e| format!("delay: {e}"))?,
    };
    if delay.is_valid() {
        Ok(delay)
    } else {
        Err(format!(
            "delay {v} is not valid (negative, or not a number)"
        ))
    }
}

pub(super) fn channels(v: &Value) -> Result<Option<u32>, String> {
    match v {
        Value::Null => Ok(None),
        v => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0)
            .map(Some)
            .ok_or_else(|| {
                "`channels` must be a whole number from 1, or null for no limit".to_owned()
            }),
    }
}

pub(super) fn probability(op: &Value) -> Result<Option<f64>, String> {
    match number(op, "probability")? {
        Some(p) if !(0.0..=1.0).contains(&p) => {
            Err("`probability` must be from 0 to 1 (1: an equal share)".to_owned())
        }
        p => Ok(p),
    }
}

/// The bindings `op` asks for in `bind` ({field: parameter name, or null}), each field one of
/// `fields`; the parameters must be `known`.
pub(super) fn bindings(
    op: &Value,
    fields: &[&str],
    known: &[String],
) -> Result<Vec<(String, Option<String>)>, String> {
    let Some(bind) = op.get("bind") else {
        return Ok(Vec::new());
    };
    let bind = bind
        .as_object()
        .ok_or("`bind` must be an object: {field: parameter name or null}")?;
    let mut out = Vec::new();
    for (field, name) in bind {
        if !fields.contains(&field.as_str()) {
            return Err(format!(
                "`bind` has no field `{field}` here; fields: {}",
                fields.join(", ")
            ));
        }
        let name = match name {
            Value::Null => None,
            Value::String(name) if known.contains(name) => Some(name.clone()),
            Value::String(name) => {
                return Err(format!(
                    "no model parameter `{name}`: add it with set_model_parameter first"
                ));
            }
            _ => return Err(format!("`bind.{field}` must be a parameter name or null")),
        };
        out.push((field.clone(), name));
    }
    Ok(out)
}

pub(super) fn bind_transition(
    t: &mut petri_core::Transition,
    binds: Vec<(String, Option<String>)>,
) {
    for (field, name) in binds {
        let slot = match field.as_str() {
            "delay" => &mut t.symbols.delay,
            "priority" => &mut t.symbols.priority,
            "probability" => &mut t.symbols.probability,
            "per_unit" => &mut t.symbols.per_unit,
            _ => &mut t.symbols.channels,
        };
        *slot = name;
    }
}

pub(super) const TRANSITION_BINDS: [&str; 5] =
    ["delay", "priority", "probability", "channels", "per_unit"];

pub(super) fn tokens(v: &Value) -> Result<u64, String> {
    v.as_u64()
        .ok_or_else(|| "`tokens` must be a whole number from 0".to_owned())
}

pub(super) fn at(op: &Value) -> Result<Pos2, String> {
    match (number(op, "x")?, number(op, "y")?) {
        #[allow(clippy::cast_possible_truncation)]
        (Some(x), Some(y)) => Ok(Pos2::new(x as f32, y as f32)),
        _ => Err("`x` and `y` are required".to_owned()),
    }
}

/// The value of a parameter aimed at `target`, from JSON.
/// Points `[[x, y], ...]` of a line.
pub(super) fn points(v: &Value) -> Result<Vec<[f32; 2]>, String> {
    serde_json::from_value::<Vec<[f32; 2]>>(v.clone())
        .ok()
        .filter(|all| all.iter().flatten().all(|x| x.is_finite()))
        .ok_or_else(|| "`bends` is a list of points [[x, y], ...], empty for none".to_owned())
}

/// The `color` of an arc: `#rrggbb`, or null for the drawing's own.
pub(super) fn color(v: &Value) -> Result<Option<petri_core::Rgb>, String> {
    serde_json::from_value(v.clone()).map_err(|_| "`color` is \"#rrggbb\", or null".to_owned())
}

/// The value of a parameter as given. A number for a delay is its mean: the law stays that of
/// the `usual` value, as in the window.
pub(super) fn parameter_value(
    target: ParameterTarget,
    v: &Value,
    usual: Option<&ParameterValue>,
) -> Result<ParameterValue, String> {
    if let (ParameterTarget::Delay { .. }, Some(mean), Some(usual)) = (target, v.as_f64(), usual) {
        return usual.with_number(mean).ok_or_else(|| {
            format!("the law of this delay cannot have a mean of {mean}: give the whole law")
        });
    }
    Ok(match target {
        ParameterTarget::Delay { .. } => ParameterValue::Delay(parse_delay(v)?),
        ParameterTarget::Priority { .. } | ParameterTarget::Weight { .. } => {
            ParameterValue::Number(v.as_i64().ok_or("a whole number is expected")?)
        }
        ParameterTarget::Tokens { .. } => ParameterValue::Tokens(tokens(v)?),
        ParameterTarget::Channels { .. } => ParameterValue::Channels(channels(v)?),
        ParameterTarget::Probability { .. } => ParameterValue::Probability(
            (v.as_f64().filter(|p| (0.0..=1.0).contains(p)))
                .ok_or("a probability is a number from 0 to 1")?,
        ),
    })
}
