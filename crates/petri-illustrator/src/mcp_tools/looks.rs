//! How lines look: labels, bends, colours, order and crossings.

use super::batch::Item;
use super::fields::{color, names, points};
use super::index;
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Vec2};
use petri_core::{CrossingStyle, LineId, Net, ObjectId, View};
use serde_json::Value;

/// The lines `op` names, whose crossings it is about: two, one, or none for all there are.
pub(super) fn crossing_lines(op: &Value) -> Result<Vec<String>, String> {
    let lines = match op.get("lines") {
        None => Vec::new(),
        Some(_) => names(op, "lines")?,
    };
    // An empty list is more likely a mistake than a wish for all.
    if lines.len() > 2 || (lines.is_empty() && op.get("lines").is_some()) {
        return Err(
            "`lines` are the two lines that cross, or one line for all that cross it; \
                    without `lines` all crossings in the view shown are meant"
                .to_owned(),
        );
    }
    Ok(lines)
}

/// Gives crossings a style of their own, or takes it back: those of two `lines`, all of one line,
/// or, without lines, all in the view shown.
pub(super) fn set_crossing(net: &mut Net, lines: &[Item], op: &Value) -> Result<(), String> {
    let mut ids = Vec::new();
    for &item in lines {
        ids.push(match item {
            Item::Arc(a) => LineId::from(&net.arcs[a]),
            Item::Place(p) if net.places[p].reference.is_some() => {
                LineId::Link(diagram::place_id(p))
            }
            _ => {
                return Err(format!(
                    "{} has no line: `lines` are two arcs, or reference places for their links",
                    item.id()
                ));
            }
        });
    }
    ids.sort_unstable();
    // Of those left out nothing changes.
    let style = match op.get("style") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(style) => Some(Some(
            (style.as_str().and_then(CrossingStyle::from_id))
                .ok_or("`style` is hops, dots, circles (hollow dots), crosses, plain, or null for the usual")?,
        )),
    };
    let size = match op.get("size") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(size) => Some(Some(
            (serde_json::from_value::<f32>(size.clone()).ok())
                .filter(|s| crate::links::MARK_SIZES.contains(s))
                .ok_or("`size` is a number from 2 to 30, or null for the usual")?,
        )),
    };
    if style.is_none() && size.is_none() {
        return Err("a `style` or a `size` is required".to_owned());
    }
    let mut found =
        crate::links::crossings_of(net, |_| true, crate::links::UsualCrossings::default());
    match ids[..] {
        [] => {}
        [one] => found.retain(|c| c.ids.contains(&one)),
        _ => found.retain(|c| c.ids[..] == ids[..]),
    }
    if let Some(at) = op.get("at") {
        let at: [f32; 2] = serde_json::from_value(at.clone())
            .map_err(|_| "`at` is a point [x, y]: the crossing nearest to it is meant")?;
        found.sort_by(|a, b| {
            let far = |c: &crate::links::Crossing| c.at.distance(at.into());
            far(a).total_cmp(&far(b))
        });
        // Bends of both at one point may count twice there.
        let nearest = found.first().map(|c| c.at);
        found.retain(|c| nearest.is_some_and(|at| c.at.distance(at) <= 1.0));
    }
    match lines {
        _ if !found.is_empty() => {}
        // All of none.
        [] => {}
        [one] => return Err(format!("{} crosses no line in the view shown", one.id())),
        [a, b, ..] => {
            let (a, b) = (a.id(), b.id());
            return Err(format!("{a} and {b} do not cross in the view shown"));
        }
    }
    for c in found {
        if let Some(style) = style {
            net.set_crossing(c.ids, c.nth, style);
        }
        if let Some(size) = size {
            net.set_crossing_size(c.ids, c.nth, size);
        }
    }
    Ok(())
}

/// The fields of `update` that only change how things are drawn in the view shown.
const LOOKS: [&str; 9] = [
    "label",
    "orientation",
    "bends",
    "ends",
    "color",
    "fill",
    "order",
    "line",
    "size",
];

/// How the copies of `node` are drawn in the view of the net.
fn copies_mut(net: &mut Net, node: Node) -> &mut [petri_core::CopyLook] {
    match node {
        Node::Place(p) => &mut net.places[p.0 as usize].layouts.copies,
        Node::Transition(t) => &mut net.transitions[t.0 as usize].layouts.copies,
    }
}

/// Changes how `item` is drawn in the view shown, by the [`LOOKS`] of `op`.
pub(super) fn update_look(net: &mut Net, item: Item, op: &Value) -> Result<(), String> {
    let id = item.id();
    for field in LOOKS {
        let fits = match field {
            "label" => item.node().is_some(),
            "fill" => item.node().is_some(),
            "orientation" => matches!(item, Item::Transition(_)),
            "color" => !matches!(item, Item::Object(_)),
            "bends" | "ends" | "order" => matches!(item, Item::Arc(_)),
            "line" => matches!(item, Item::Place(p) if net.places[p].reference.is_some()),
            _ => matches!(item, Item::Object(_)),
        };
        if op.get(field).is_some() && !fits {
            return Err(format!(
                "`{field}` is not for {id}: label is of a node, orientation of a transition, \
                 color of a node or an arc, fill of a node, bends, ends and order of an arc, line of a reference place, size of an object"
            ));
        }
    }
    if let (Some(v), Some(node)) = (op.get("label"), item.node()) {
        let label = serde_json::from_value(v.clone()).map_err(|_| {
            "`label` is auto, north, north-east, east, south-east, south, south-west, west or \
             north-west"
                .to_owned()
        })?;
        node.set_label(net, label);
        if net.view == View::Net {
            for copy in copies_mut(net, node) {
                copy.label = Some(label);
            }
        }
    }
    if let (Some(v), Item::Transition(t)) = (op.get("orientation"), item) {
        let orientation = serde_json::from_value(v.clone())
            .map_err(|_| "`orientation` is vertical or horizontal".to_owned())?;
        let (view, made) = (net.view, net.views_made());
        net.transitions[t].set_turn(view, &made, orientation);
        if view == View::Net {
            for copy in &mut net.transitions[t].layouts.copies {
                copy.turn = Some(orientation);
            }
        }
    }
    if let (Some(v), Item::Arc(a)) = (op.get("bends"), item) {
        let arc = &net.arcs[a];
        let ends = [Node::Place(arc.place), Node::Transition(arc.transition)];
        if ends.iter().any(|n| n.folded_into(net).is_some()) {
            return Err(format!(
                "{id} is inside a folded object, where it is not drawn: bend it in the objects \
                 view (show_view)"
            ));
        }
        let bends: Vec<Pos2> = points(v)?.into_iter().map(Pos2::from).collect();
        diagram::set_bends(net, a, &bends);
    }
    if let (Some(v), Item::Arc(a)) = (op.get("ends"), item) {
        update_ends(net, a, v)?;
    }
    if let Some(node) = item.node() {
        if let Some(v) = op.get("color") {
            node.color_mut(net).outline = color(v)?;
            // All the copies.
            for copy in copies_mut(net, node) {
                copy.color.outline = None;
            }
        }
        if let Some(v) = op.get("fill") {
            node.color_mut(net).fill = color(v)?;
            for copy in copies_mut(net, node) {
                copy.color.fill = None;
            }
        }
    }
    if let (Some(v), Item::Arc(a)) = (op.get("color"), item) {
        let color = color(v)?;
        net.arcs[a].color = color;
        for copy in net.arcs[a].bends.copies.iter_mut().flatten() {
            copy.color = color;
        }
    }
    if let (Some(v), Item::Arc(a)) = (op.get("order"), item) {
        let order = (v.as_i64())
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| "`order` is a whole number".to_owned())?;
        net.arcs[a].order = order;
        for copy in net.arcs[a].bends.copies.iter_mut().flatten() {
            copy.order = order;
        }
    }
    if let (Some(v), Item::Place(p)) = (op.get("line"), item) {
        update_line(net, p, v)?;
    }
    if let (Some(v), Item::Object(o)) = (op.get("size"), item) {
        let object = ObjectId(index(o));
        let frame = (diagram::frames(net).into_iter()).find(|f| f.object == object && f.collapsed);
        let Some(frame) = frame else {
            return Err(format!(
                "{id} is not drawn as a box here: its size is set in the folded view (show_view)"
            ));
        };
        if v.is_null() {
            crate::links::reset_size(net, object);
        } else {
            let size = serde_json::from_value::<[f32; 2]>(v.clone())
                .ok()
                .filter(|s| s.iter().all(|x| x.is_finite() && *x > 0.0))
                .ok_or("`size` is [width, height], or null")?;
            crate::links::resize(net, object, [1, 1], frame.rect.min + Vec2::from(size));
        }
    }
    Ok(())
}

/// Changes where the line of arc `a` meets its nodes in the view shown.
fn update_ends(net: &mut Net, a: usize, v: &Value) -> Result<(), String> {
    let fields = (v.as_object())
        .filter(|m| m.keys().all(|k| k == "from" || k == "to"))
        .ok_or("`ends` is an object with any of `from` and `to`")?;
    for (field, target) in [("from", false), ("to", true)] {
        let Some(v) = fields.get(field) else {
            continue;
        };
        let node = diagram::end_node(&net.arcs[a], target);
        if node.folded_into(net).is_some() {
            return Err(format!(
                "a{a} is inside a folded object, where it is not drawn: choose its ends in the \
                 objects view (show_view)"
            ));
        }
        let step: Option<[f32; 2]> = serde_json::from_value(v.clone())
            .ok()
            .filter(|s: &Option<[f32; 2]>| s.is_none_or(|s| s.iter().all(|x| x.is_finite())))
            .ok_or_else(|| {
                format!("`{field}` is [dx, dy], a step from the middle of the node, or null")
            })?;
        let at = step.map(|s| node.position(net) + Vec2::from(s));
        diagram::set_end(net, a, target, at, false);
    }
    Ok(())
}

/// Changes the line of the link of reference place `p` in the view shown.
fn update_line(net: &mut Net, p: usize, v: &Value) -> Result<(), String> {
    let known = ["bends", "from", "to", "color"];
    let fields = (v.as_object())
        .filter(|m| m.keys().all(|k| known.contains(&k.as_str())))
        .ok_or("`line` is an object with any of `bends`, `from`, `to`, `color`")?;
    if net.view == View::Net {
        return Err(
            "the net view draws no links: show the objects or the folded view first (show_view)"
                .to_owned(),
        );
    }
    let reference = diagram::place_id(p);
    let ends = [Some(reference), net.link_end(reference)];
    let mut route = net.places[p].line.route(net.view).clone();
    if let Some(bends) = fields.get("bends") {
        route.bends = points(bends)?;
    }
    for (field, end) in ["from", "to"].into_iter().zip(ends) {
        let Some(v) = fields.get(field) else {
            continue;
        };
        let spot: Option<petri_core::PortSpot> = serde_json::from_value(v.clone())
            .ok()
            .filter(|s: &Option<petri_core::PortSpot>| s.is_none_or(|s| s.along.is_finite()))
            .ok_or_else(|| {
                format!("`{field}` is {{side: left, right, top or bottom, along: number}} or null")
            })?;
        let boxed = end.is_some_and(|p| Node::Place(p).folded_into(net).is_some());
        if spot.is_some() && !boxed {
            return Err(format!(
                "`{field}`: that end of the line is at a place, not at the box of a folded object"
            ));
        }
        if field == "from" {
            route.from = spot;
            route.beside[0] = false;
        } else {
            route.to = spot;
            route.beside[1] = false;
        }
    }
    let view = net.view;
    let color = match fields.get("color") {
        Some(v) => color(v)?,
        None => net.places[p].line.color,
    };
    let line = &mut net.places[p].line;
    line.color = color;
    *line.route_mut(view) = route;
    Ok(())
}
