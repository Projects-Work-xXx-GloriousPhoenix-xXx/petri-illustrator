//! Petri objects and the links between them.

use super::super::batch::{Batch, Item};
use super::super::copies::link_copies;
use super::super::fields::{at, bindings, count, integer, names, number, required, text};
use super::super::index;
use super::super::reading::unconnected_input;
use super::{guard, owner};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::Vec2;
use petri_core::{Net, ObjectId};
use serde_json::Value;

/// Makes a Petri object.
pub(super) fn add_object(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    known: &[String],
) -> Result<(), String> {
    let mut nodes = Vec::new();
    let members = match op.get("members") {
        None => Vec::new(),
        Some(_) => names(op, "members")?,
    };
    for name in members {
        let item = batch.item(net, &name)?;
        guard(net, item)?;
        nodes.push(
            item.node()
                .ok_or_else(|| format!("{} is not a node", item.id()))?,
        );
    }
    let o = diagram::make_object(net, &nodes);
    if let Some(name) = text(op, "name") {
        name.clone_into(&mut net.objects[o.0 as usize].name);
    }
    if let Some(p) = integer(op, "priority")? {
        net.objects[o.0 as usize].priority = p;
    }
    if let Some(n) = count(op)? {
        net.objects[o.0 as usize].count = n;
    }
    for (_, name) in bindings(op, &["count"], known)? {
        net.objects[o.0 as usize].count_symbol = name;
    }
    if let Some(name) = text(op, "parent") {
        net.objects[o.0 as usize].parent = Some(ObjectId(index(batch.object(net, name)?)));
    }
    batch.made.push(Some(o.0 as usize));
    batch.remember(op, Item::Object(o.0 as usize))?;

    Ok(())
}

/// Puts nodes into an object, or out of it.
pub(super) fn set_owner(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let object = match op.get("object") {
        Some(Value::Null) | None => None,
        Some(_) => owner(batch, net, op)?,
    };
    for name in names(op, "items")? {
        let item = batch.item(net, &name)?;
        guard(net, item)?;
        item.node()
            .ok_or_else(|| format!("{} is not a node", item.id()))?
            .set_object(net, object);
    }

    Ok(())
}

/// Adds a place that stands for one of another object.
pub(super) fn add_reference(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let place = batch.place(net, required(op, "place")?)?;
    let object = owner(batch, net, op)?;
    let r = diagram::add_reference(net, diagram::place_id(place), object);
    if op["next_copy"] == true {
        link_next(net, r.0 as usize, place)?;
    }
    if let Some(name) = text(op, "name") {
        name.trim().clone_into(&mut net.places[r.0 as usize].name);
    }
    if let (Some(_), Some(_)) = (number(op, "x")?, number(op, "y")?) {
        Node::Place(r).set_position(net, at(op)?);
    }
    batch.remember(op, Item::Place(r.0 as usize))?;

    Ok(())
}

/// Makes `reference` stand for `place` of the same object in the next copy.
fn link_next(net: &mut Net, reference: usize, place: usize) -> Result<(), String> {
    let (r, to) = (diagram::place_id(reference), diagram::place_id(place));
    let to = net.resolve(to);
    if net.next_copy_between(r, to).is_none() {
        return Err(format!(
            "p{reference} and p{} are not two places of one object with a count above 1: only \
             its copies have a next one",
            to.0
        ));
    }
    if !crate::templates::may_unlink(net, r) {
        return Err(format!(
            "p{reference} is no input of its template: make it one (set_input), or link it there"
        ));
    }
    if !diagram::link_next(net, r, to) {
        return Err(format!(
            "p{reference} and p{} both have tokens, or another place stands for p{reference}",
            to.0
        ));
    }
    Ok(())
}

/// Links places.
pub(super) fn link(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let reference = batch.place(net, required(op, "reference")?)?;
    let mut own = match op.get("places") {
        None => None,
        Some(Value::Array(places)) => Some(
            (places.iter())
                .map(|p| match p {
                    Value::Null => Ok(None),
                    Value::String(p) => batch.place(net, p).map(Some),
                    _ => Err("`places` holds places or nulls".to_owned()),
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some(_) => return Err("`places` is a list, a place for each copy".to_owned()),
    };
    let first = own.iter().flatten().flatten().next().copied();
    let place = match text(op, "place") {
        Some(place) => Some(batch.place(net, place)?),
        None if net.places[reference].reference.is_none() || first.is_some() => first,
        None => None,
    };
    let Some(place) = place else {
        if let Some(own) = &mut own {
            return link_copies(net, reference, own);
        }
        return Err("`place` is required".to_owned());
    };
    if op["next_copy"] == true {
        link_next(net, reference, place)?;
        return own.map_or(Ok(()), |own| link_copies(net, reference, &own));
    }
    if unconnected_input(net, reference) {
        // An input of an instance becomes a reference to the place outside.
        let r = diagram::place_id(reference);
        let target = net.resolve(diagram::place_id(place));
        if Node::Place(target).object(net) == Node::Place(r).object(net) {
            return Err(format!(
                "p{place} is in the same object: an input connects to a place outside, or, in an \
                 object with a count, to one of the next copy (next_copy: true)"
            ));
        }
        diagram::connect_reference(net, r, diagram::place_id(place));
        return own.map_or(Ok(()), |own| link_copies(net, reference, &own));
    }
    if net.places[reference].reference.is_none() {
        return Err(format!(
            "p{reference} is not a reference place nor an unconnected input of an \
                     instance: add a reference place with add_reference"
        ));
    }
    match diagram::link(net, diagram::place_id(reference), diagram::place_id(place)) {
        diagram::Link::BothReal | diagram::Link::BothMarked => {
            return Err("neither place is a reference place".to_owned());
        }
        diagram::Link::Linked { .. }
        | diagram::Link::Joined { .. }
        | diagram::Link::Redrawn { .. }
        | diagram::Link::Already => {}
    }
    if let Some(own) = own {
        link_copies(net, reference, &own)?;
    }

    Ok(())
}

/// Takes a link apart.
pub(super) fn unlink(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let p = diagram::place_id(batch.place(net, required(op, "reference")?)?);
    if net.resolve(p) == p {
        return Err(format!("p{} is not a reference place", p.0));
    }
    if !crate::templates::may_unlink(net, p) {
        return Err(format!(
            "the link of p{} is made in its template: change the template",
            p.0
        ));
    }
    diagram::unlink(net, p);

    Ok(())
}

/// Copies an object.
pub(super) fn duplicate_object(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let o = batch.object(net, required(op, "object")?)?;
    #[allow(clippy::cast_possible_truncation)]
    let d = Vec2::new(
        number(op, "dx")?.unwrap_or(0.0) as f32,
        number(op, "dy")?.unwrap_or(200.0) as f32,
    );
    let copy = diagram::duplicate_object(net, ObjectId(index(o)), d)
        .ok_or_else(|| format!("o{o} could not be copied"))?;
    batch.remember(op, Item::Object(copy.0 as usize))?;

    Ok(())
}

/// Makes instances of one template one object ×N, the first of them.
pub(super) fn merge_objects(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    if net.view == petri_core::View::Net {
        return Err("objects are merged in the objects view: show_view first".to_owned());
    }
    let names = names(op, "objects")?;
    let mut objects = Vec::new();
    for name in &names {
        let object = ObjectId(index(batch.object(net, name)?));
        if objects.contains(&object) {
            return Err(format!("`{name}` is given twice"));
        }
        objects.push(object);
    }
    let left = crate::templates::take_in(net, &objects)?[0];
    for (name, _) in names.iter().zip(&objects).filter(|(_, o)| **o != left) {
        let object = batch.item(net, name)?;
        batch.remove(net, object, true)?;
    }
    Ok(())
}

/// Makes an instance a plain object.
pub(super) fn detach(net: &mut Net, batch: &mut Batch, op: &Value) -> Result<(), String> {
    let name = required(op, "object")?;
    let o = ObjectId(index(batch.object(net, name)?));
    if crate::templates::instance_root(net, o) != Some(o) {
        return Err(format!(
            "`{name}` is not a template instance of its own: nothing to detach"
        ));
    }
    crate::templates::unlink(net, o);

    Ok(())
}
