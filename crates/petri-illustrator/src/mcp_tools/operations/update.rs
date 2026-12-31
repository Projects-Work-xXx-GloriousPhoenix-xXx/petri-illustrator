//! `update`: changing fields of an element.

use super::super::batch::{Batch, Item};
use super::super::colours;
use super::super::copies::set_copies;
use super::super::fields::{
    TRANSITION_BINDS, bind_transition, bindings, channels, count, integer, number, parameter_value,
    parse_delay, probability, required, shared, text, tokens,
};
use super::super::index;
use super::super::looks::update_look;
use super::super::numbers;
use super::{guard, known_symbols};
use crate::diagram;
use eframe::egui::Vec2;
use petri_core::{Direction, Net, ObjectId, View};
use serde_json::Value;

/// Changes fields of an element.
pub(super) fn update(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    registry: &petri_core::ArcKindRegistry,
    whole: &Net,
) -> Result<(), String> {
    let known = known_symbols(net, whole);
    let known = known.as_slice();
    let kinds = colours::known_in(&net.colours, whole);
    let kinds = kinds.as_slice();

    let item = batch.item(net, required(op, "item")?)?;
    let only_object_fields = op.as_object().is_some_and(|m| {
        m.keys().all(|k| {
            [
                "op", "item", "name", "priority", "count", "folded", "values", "copies",
                "rotation", "size",
            ]
            .contains(&k.as_str())
        })
    });
    // The view of the net draws instances its own way, and a link is drawn as the model
    // has it.
    let only_looks = op.as_object().is_some_and(|m| {
        m.keys().all(|k| match k.as_str() {
            "op" | "item" | "line" => true,
            "x" | "y" | "label" | "orientation" | "bends" | "ends" => net.view == View::Net,
            _ => false,
        })
    });
    if !(matches!(item, Item::Object(_)) && only_object_fields) && !only_looks {
        guard(net, item)?;
    }
    let was = item.node().map(|n| n.position(net));
    match item {
        Item::Place(i) => {
            update_place(net, item, i, op, known, kinds)?;
            numbers::place(op, &mut net.places[i])?;
        }
        Item::Transition(i) => {
            update_transition(net, i, op, known, kinds)?;
            numbers::transition(net, batch, op, i)?;
        }
        Item::Arc(i) => {
            update_arc(net, i, op, registry, known, kinds)?;
            numbers::arc(net, batch, op, i)?;
        }
        Item::Object(i) => update_object(net, batch, i, op, known, whole)?,
    }
    if let (Some(was), Some(node)) = (was, item.node()) {
        let by = node.position(net) - was;
        if by != Vec2::ZERO {
            diagram::hold_bends(net, &[node], by);
        }
    }
    update_look(net, item, op)?;

    Ok(())
}

/// The fields of a place.
fn update_place(
    net: &mut Net,
    item: Item,
    i: usize,
    op: &Value,
    known: &[String],
    kinds: &[String],
) -> Result<(), String> {
    let place = &mut net.places[i];
    if let Some(name) = text(op, "name") {
        name.clone_into(&mut place.name);
    }
    if let Some(v) = op.get("tokens") {
        if place.reference.is_some() {
            return Err(format!(
                "{} is a reference place: give tokens to the place it stands for",
                item.id()
            ));
        }
        place.initial_tokens = tokens(v)?;
    }
    if op.get("coloured").is_some() {
        if place.reference.is_some() {
            return Err(format!(
                "{} is a reference place: give tokens to the place it stands for",
                item.id()
            ));
        }
        colours::tokens_of(op, &mut place.coloured, kinds)?;
    }
    for (_, name) in bindings(op, &["tokens"], known)? {
        if place.reference.is_some() && name.is_some() {
            return Err(format!(
                "{} is a reference place: bind the tokens of the place it \
                                 stands for",
                item.id()
            ));
        }
        place.tokens_symbol = name;
    }
    if let Some(shared) = shared(op)? {
        if shared && place.reference.is_some() {
            return Err(format!(
                "{} is a reference place: it is shared as the place it stands for",
                item.id()
            ));
        }
        place.shared = shared;
    }
    if let Some(x) = number(op, "x")? {
        #[allow(clippy::cast_possible_truncation)]
        let x = x as f32;
        place.position[0] = x;
    }
    if let Some(y) = number(op, "y")? {
        #[allow(clippy::cast_possible_truncation)]
        let y = y as f32;
        place.position[1] = y;
    }

    Ok(())
}

/// The fields of a transition.
fn update_transition(
    net: &mut Net,
    i: usize,
    op: &Value,
    known: &[String],
    kinds: &[String],
) -> Result<(), String> {
    let transition = &mut net.transitions[i];
    if let Some(name) = text(op, "name") {
        name.clone_into(&mut transition.name);
    }
    if let Some(v) = op.get("delay") {
        transition.delay = parse_delay(v)?;
    }
    if let Some(p) = integer(op, "priority")? {
        transition.priority = p;
    }
    if let Some(v) = op.get("channels") {
        transition.channels = channels(v)?;
    }
    if let Some(p) = probability(op)? {
        transition.probability = p;
    }
    colours::transition(op, transition, kinds)?;
    bind_transition(transition, bindings(op, &TRANSITION_BINDS, known)?);
    if let Some(x) = number(op, "x")? {
        #[allow(clippy::cast_possible_truncation)]
        let x = x as f32;
        transition.position[0] = x;
    }
    if let Some(y) = number(op, "y")? {
        #[allow(clippy::cast_possible_truncation)]
        let y = y as f32;
        transition.position[1] = y;
    }

    Ok(())
}

/// The fields of an arc.
fn update_arc(
    net: &mut Net,
    i: usize,
    op: &Value,
    registry: &petri_core::ArcKindRegistry,
    known: &[String],
    kinds: &[String],
) -> Result<(), String> {
    if let Some(w) = integer(op, "weight")? {
        net.arcs[i].weight = w;
    }
    colours::arc(op, &mut net.arcs[i], kinds)?;
    for (_, name) in bindings(op, &["weight"], known)? {
        net.arcs[i].weight_symbol = name;
    }
    if let Some(kind) = text(op, "kind") {
        if registry.get(kind).is_none() {
            return Err(format!("unknown arc kind `{kind}`"));
        }
        if net.arcs[i].direction == Direction::Output
            && kind != "standard"
            && kind != petri_core::All::ID
        {
            return Err("output arcs are standard, or of kind all".to_owned());
        }
        kind.clone_into(&mut net.arcs[i].kind);
    }

    Ok(())
}

/// The fields of a Petri object.
fn update_object(
    net: &mut Net,
    batch: &Batch,
    i: usize,
    op: &Value,
    known: &[String],
    whole: &Net,
) -> Result<(), String> {
    if let Some(name) = text(op, "name") {
        name.clone_into(&mut net.objects[i].name);
    }
    if let Some(p) = integer(op, "priority")? {
        net.objects[i].priority = p;
    }
    if let Some(n) = count(op)? {
        net.objects[i].count = n;
    }
    for (_, name) in bindings(op, &["count"], known)? {
        net.objects[i].count_symbol = name;
    }
    if let Some(folded) = op.get("folded").and_then(Value::as_bool) {
        net.objects[i].collapsed = folded;
    }
    if let Some(degrees) = op.get("rotation") {
        let degrees = degrees
            .as_f64()
            .filter(|d| d.is_finite())
            .ok_or("`rotation` is a number of degrees")?;
        if net.objects[i].template.is_none() {
            return Err(format!(
                "{} is not a template instance: only instances turn",
                Item::Object(i).id()
            ));
        }
        #[allow(clippy::cast_possible_truncation)]
        crate::templates::rotate(net, ObjectId(index(i)), degrees as f32);
    }
    match op.get("parent") {
        None => {}
        Some(Value::Null) => net.objects[i].parent = None,
        Some(Value::String(name)) => {
            let parent = ObjectId(index(batch.object(net, name)?));
            if net.within(parent, ObjectId(index(i))) {
                return Err(format!(
                    "{} cannot lie inside {name}: {name} is in it",
                    Item::Object(i).id()
                ));
            }
            net.objects[i].parent = Some(parent);
        }
        Some(_) => return Err("`parent` is an object id or null".to_owned()),
    }
    if let Some(copies) = op.get("copies") {
        set_copies(net, whole, i, copies)?;
    }
    if let Some(values) = op.get("values").and_then(Value::as_object) {
        set_values(net, whole, i, values)?;
    }

    Ok(())
}

/// The values an instance gives to the parameters of its template.
fn set_values(
    net: &mut Net,
    whole: &Net,
    i: usize,
    values: &serde_json::Map<String, Value>,
) -> Result<(), String> {
    let name = net.objects[i].template.clone().ok_or_else(|| {
        format!(
            "{} is not a template instance: it has no parameters",
            Item::Object(i).id()
        )
    })?;
    let template = whole
        .template(&name)
        .or_else(|| net.template(&name))
        .cloned()
        .ok_or_else(|| format!("template `{name}` is missing"))?;
    for (key, value) in values {
        let Some(parameter) = template.parameters.iter().find(|p| p.name == *key) else {
            let known: Vec<&str> = template
                .parameters
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            return Err(format!(
                "`{name}` has no parameter `{key}`; its parameters: {}",
                known.join(", ")
            ));
        };
        if value.is_null() {
            net.objects[i].values.remove(key);
        } else {
            let usual = (net.objects[i].values.get(key).cloned())
                .or_else(|| crate::templates::template_value(&template, parameter));
            let v = parameter_value(parameter.target, value, usual.as_ref())
                .map_err(|e| format!("parameter `{key}`: {e}"))?;
            net.objects[i].values.insert(key.clone(), v);
        }
    }

    Ok(())
}
