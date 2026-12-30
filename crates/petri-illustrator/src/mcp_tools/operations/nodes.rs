//! Adding, moving and deleting nodes and arcs.

use super::super::batch::{Batch, Item};
use super::super::colours;
use super::super::fields::{
    TRANSITION_BINDS, at, bind_transition, bindings, channels, integer, names, number, parse_delay,
    probability, required, shared, text, tokens,
};
use super::super::index;
use super::super::looks::update_look;
use super::super::reading::node_id;
use super::{guard, known_symbols, owner};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::Vec2;
use petri_core::{Direction, Net, ObjectId, View};
use serde_json::{Map, Value};

/// Adds a place.
pub(super) fn add_place(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    whole: &Net,
) -> Result<(), String> {
    let known = known_symbols(net, whole);
    let known = known.as_slice();
    let own = net.colours.clone();

    let object = owner(batch, net, op)?;
    let node = diagram::add_place(net, at(op)?);
    let Node::Place(p) = node else { unreachable!() };
    let place = &mut net.places[p.0 as usize];
    if let Some(name) = text(op, "name") {
        name.clone_into(&mut place.name);
    }
    if let Some(v) = op.get("tokens") {
        place.initial_tokens = tokens(v)?;
    }
    colours::tokens_of(op, &mut place.coloured, &colours::known_in(&own, whole))?;
    super::super::numbers::place(op, place)?;
    for (_, name) in bindings(op, &["tokens"], known)? {
        place.tokens_symbol = name;
    }
    if let Some(shared) = shared(op)? {
        place.shared = shared;
    }
    place.object = object;
    batch.remember(op, Item::Place(p.0 as usize))?;
    update_look(net, Item::Place(p.0 as usize), op)
}

/// Adds a transition.
pub(super) fn add_transition(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    whole: &Net,
) -> Result<(), String> {
    let known = known_symbols(net, whole);
    let known = known.as_slice();
    let own = net.colours.clone();

    let object = owner(batch, net, op)?;
    let node = diagram::add_transition(net, at(op)?);
    let Node::Transition(t) = node else {
        unreachable!()
    };
    let transition = &mut net.transitions[t.0 as usize];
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
    colours::transition(op, transition, &colours::known_in(&own, whole))?;
    bind_transition(transition, bindings(op, &TRANSITION_BINDS, known)?);
    transition.object = object;
    super::super::numbers::transition(net, batch, op, t.0 as usize)?;
    batch.remember(op, Item::Transition(t.0 as usize))?;
    update_look(net, Item::Transition(t.0 as usize), op)
}

/// Draws an arc.
pub(super) fn add_arc(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    registry: &petri_core::ArcKindRegistry,
    whole: &Net,
) -> Result<(), String> {
    let known = known_symbols(net, whole);
    let known = known.as_slice();
    let own = net.colours.clone();

    let (from, to) = (
        batch.item(net, required(op, "from")?)?,
        batch.item(net, required(op, "to")?)?,
    );
    // Of single colours only, if nothing else is said.
    let coloured = op.get("coloured").and_then(Value::as_object);
    let usual = i64::from(op.get("any_colour").is_some() || coloured.is_none_or(Map::is_empty));
    let weight = integer(op, "weight")?.unwrap_or(usual);
    let (place, transition, direction) = match (from, to) {
        (Item::Place(p), Item::Transition(t)) => (p, t, Direction::Input),
        (Item::Transition(t), Item::Place(p)) => (p, t, Direction::Output),
        _ => {
            return Err(format!(
                "an arc joins a place and a transition, not {} and {}",
                from.id(),
                to.id()
            ));
        }
    };
    guard(net, Item::Transition(transition))?;
    let (p, t) = (diagram::place_id(place), diagram::transition_id(transition));
    let pn = Node::Place(p).object(net);
    let tn = Node::Transition(t).object(net);
    if pn != tn {
        return Err(format!(
            "{} and {} are in different objects: add a reference place to {}'s object \
                     (add_reference) and draw the arc from it",
            from.id(),
            to.id(),
            Item::Transition(transition).id()
        ));
    }
    let kind = text(op, "kind").unwrap_or("standard");
    if registry.get(kind).is_none() {
        let kinds: Vec<&str> = registry.ids().collect();
        return Err(format!(
            "unknown arc kind `{kind}`; kinds: {}",
            kinds.join(", ")
        ));
    }
    if direction == Direction::Output && kind != "standard" && kind != petri_core::All::ID {
        return Err("output arcs are standard, or of kind all".to_owned());
    }
    if net
        .arcs
        .iter()
        .any(|a| a.place == p && a.transition == t && a.direction == direction && a.kind == kind)
    {
        return Err(format!(
            "this arc ({} → {}, {kind}) is there already: update its weight",
            from.id(),
            to.id()
        ));
    }
    let binds = bindings(op, &["weight"], known)?;
    match direction {
        Direction::Input => net.add_input(p, t, weight, kind),
        Direction::Output => net.add_output(t, p, weight),
    }
    if let Some(arc) = net.arcs.last_mut() {
        kind.clone_into(&mut arc.kind);
        colours::arc(op, arc, &colours::known_in(&own, whole))?;
        for (_, name) in binds {
            arc.weight_symbol = name;
        }
    }
    super::super::numbers::arc(net, batch, op, net.arcs.len() - 1)?;
    let arc = Item::Arc(net.arcs.len() - 1);
    batch.remember(op, arc)?;
    update_look(net, arc, op)
}

/// Moves nodes, with the bends of their lines.
pub(super) fn move_items(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    #[allow(clippy::cast_possible_truncation)]
    let d = Vec2::new(
        number(op, "dx")?.unwrap_or(0.0) as f32,
        number(op, "dy")?.unwrap_or(0.0) as f32,
    );
    let mut nodes = Vec::new();
    for name in names(op, "items")? {
        match batch.item(net, &name)? {
            Item::Object(o) => {
                nodes.extend(diagram::members(net, ObjectId(index(o))));
            }
            item => {
                // The view of the net has a layout of its own, instances included.
                if net.view != View::Net {
                    guard(net, item)?;
                }
                nodes.extend(item.node());
            }
        }
    }
    nodes.sort_by_key(|n| node_id(*n));
    nodes.dedup();
    crate::links::move_bends(net, &nodes, d);
    diagram::hold_bends(net, &nodes, d);
    for node in nodes {
        let p = node.position(net);
        node.set_position(net, p + d);
    }

    Ok(())
}

/// Deletes elements.
pub(super) fn remove_items(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let with_nodes = op
        .get("with_nodes")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    for name in names(op, "items")? {
        // Removed earlier in the batch: nothing more to do.
        let item = match batch.item(net, &name) {
            Ok(item) => item,
            Err(e) if e.contains("removed earlier") => continue,
            Err(e) => return Err(e),
        };
        if !matches!(item, Item::Object(_)) {
            guard(net, item)?;
        }
        batch.remove(net, item, with_nodes)?;
    }

    Ok(())
}

/// Lays the net out along the flow.
pub(super) fn arrange(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let mut nodes = Vec::new();
    if op.get("items").is_some() {
        for name in names(op, "items")? {
            match batch.item(net, &name)? {
                Item::Object(o) => {
                    nodes.extend(diagram::members(net, ObjectId(index(o))));
                }
                Item::Arc(_) => return Err(format!("`{name}` is an arc, not a node")),
                item => nodes.extend(item.node()),
            }
        }
        if nodes.is_empty() {
            return Err("`items` names no nodes".to_owned());
        }
    }
    crate::layout::arrange(net, &nodes);

    Ok(())
}

/// Adds, changes or renames a parameter of the model.
pub(super) fn set_model_parameter(net: &mut Net, op: &Value) -> Result<(), String> {
    let name = required(op, "name")?;
    let value = number(op, "value")?;
    if value.is_some_and(|v| !v.is_finite()) {
        return Err("`value` must be a finite number".to_owned());
    }
    if net.symbol(name).is_none() {
        net.symbols.push(petri_core::Symbol {
            name: name.to_owned(),
            value: value.ok_or("`value` is required for a new parameter")?,
        });
    } else if let Some(value) = value
        && let Some(s) = net.symbols.iter_mut().find(|s| s.name == name)
    {
        s.value = value;
    }
    if let Some(new) = text(op, "rename") {
        if new.trim().is_empty() || (new != name && net.symbol(new).is_some()) {
            return Err(format!("`{new}` is empty or taken"));
        }
        net.rename_symbol(name, new);
    }

    Ok(())
}
