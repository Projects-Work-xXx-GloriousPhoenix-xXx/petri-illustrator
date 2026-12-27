//! Coloured tokens by the tools.

use super::fields::{color, integer, parse_delay, required, text};
use petri_core::{Arc, Marking, Net, TokenColour, Transition};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The names of the colours of tokens: those of the model, and those added in this batch.
pub(super) fn known_in(own: &[TokenColour], whole: &Net) -> Vec<String> {
    (whole.colours.iter().chain(own))
        .map(|c| c.name.clone())
        .collect()
}

/// The entries of `field`, an object by the names of colours.
fn entries<'a>(
    op: &'a Value,
    field: &str,
    known: &[String],
) -> Result<Vec<(&'a String, &'a Value)>, String> {
    let Some(value) = op.get(field) else {
        return Ok(Vec::new());
    };
    let map = (value.as_object())
        .ok_or_else(|| format!("`{field}` is an object: {{colour of tokens: value}}"))?;
    if let Some(name) = map.keys().find(|name| !known.contains(name)) {
        return Err(if known.is_empty() {
            format!("no colour of tokens `{name}`: add it with set_token_colour first")
        } else {
            format!(
                "no colour of tokens `{name}`; there are: {}",
                known.join(", ")
            )
        });
    }
    Ok(map.iter().collect())
}

/// `coloured` of a place: tokens by colour; 0 or null takes a colour out.
pub(super) fn tokens_of(
    op: &Value,
    tokens: &mut BTreeMap<String, u64>,
    known: &[String],
) -> Result<(), String> {
    for (name, value) in entries(op, "coloured", known)? {
        match value.as_u64() {
            Some(0) => {
                tokens.remove(name);
            }
            Some(n) => {
                tokens.insert(name.clone(), n);
            }
            None if value.is_null() => {
                tokens.remove(name);
            }
            None => return Err(format!("`coloured` {name}: a whole number of tokens")),
        }
    }
    Ok(())
}

/// `any_colour` and `coloured` of an arc.
pub(super) fn arc(op: &Value, arc: &mut Arc, known: &[String]) -> Result<(), String> {
    match op.get("any_colour") {
        None => {}
        Some(Value::Bool(any)) => arc.colours.any = *any,
        Some(_) => return Err("`any_colour` is true or false".to_owned()),
    }
    for (name, value) in entries(op, "coloured", known)? {
        match value.as_i64() {
            Some(0) => {
                arc.colours.of.remove(name);
            }
            Some(n) => {
                arc.colours.of.insert(name.clone(), n);
            }
            None if value.is_null() => {
                arc.colours.of.remove(name);
            }
            None => return Err(format!("`coloured` {name}: a whole number of tokens")),
        }
    }
    Ok(())
}

/// `by_colour` of a transition: the delay and the priority it has for a colour.
pub(super) fn transition(
    op: &Value,
    transition: &mut Transition,
    known: &[String],
) -> Result<(), String> {
    for (name, value) in entries(op, "by_colour", known)? {
        if value.is_null() {
            transition.by_colour.remove(name);
            continue;
        }
        if !value.is_object() {
            return Err(format!(
                "`by_colour` {name}: {{delay?, priority?}}, or null for those of the transition"
            ));
        }
        let own = transition.by_colour.entry(name.clone()).or_default();
        match value.get("delay") {
            None => {}
            Some(Value::Null) => own.delay = None,
            Some(delay) => own.delay = Some(parse_delay(delay)?),
        }
        if value.get("priority").is_some() {
            own.priority = integer(value, "priority")?;
        }
        if own.is_empty() {
            transition.by_colour.remove(name);
        }
    }
    Ok(())
}

/// Adds, changes or renames a colour of tokens.
pub(super) fn set(net: &mut Net, op: &Value) -> Result<(), String> {
    let name = required(op, "name")?;
    if name.trim().is_empty() {
        return Err("`name` is empty".to_owned());
    }
    let wanted = op.get("color").map_or(Ok(None), color)?;
    match (net.colour(name), wanted) {
        (None, None) => return Err("`color` (\"#rrggbb\") is required for a new one".to_owned()),
        (None, Some(color)) => net.colours.push(TokenColour {
            name: name.to_owned(),
            color,
        }),
        (Some(i), Some(color)) => net.colours[i].color = color,
        (Some(_), None) => {}
    }
    if let Some(new) = text(op, "rename") {
        if new.trim().is_empty() || (new != name && net.colour(new).is_some()) {
            return Err(format!("`{new}` is empty or taken"));
        }
        net.rename_colour(name, new);
    }
    Ok(())
}

pub(super) fn remove(net: &mut Net, op: &Value) -> Result<(), String> {
    let name = required(op, "name")?;
    if net.colour(name).is_none() {
        return Err(format!("no colour of tokens `{name}`"));
    }
    net.remove_colour(name);
    Ok(())
}

/// The name of `kind` of tokens (0: plain) in the answers.
pub(crate) fn kind_name(net: &Net, kind: usize) -> &str {
    match kind.checked_sub(1) {
        None => "plain",
        Some(k) => &net.colours[k].name,
    }
}

/// The kinds of tokens of place `i` in a marking of a run, by name; `None` without colours.
pub(super) fn at_end(net: &Net, marking: &Marking, i: usize) -> Option<Value> {
    if !net.has_coloured_tokens() {
        return None;
    }
    let place = crate::diagram::place_id(i);
    let held: Map<String, Value> = (0..=net.colours.len())
        .filter_map(|kind| {
            let n = marking.of_kind(place, kind, net.places.len())?;
            (n > 0).then(|| (kind_name(net, kind).to_owned(), json!(n)))
        })
        .collect();
    Some(Value::Object(held))
}
