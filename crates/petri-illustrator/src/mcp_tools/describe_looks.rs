//! How things are drawn in the view shown, as `get_model` gives it.

use crate::diagram;
use crate::diagram::Node;
use petri_core::{LineId, Net};
use serde_json::{Value, json};

/// Where the name of `node` is drawn, unless the program chooses.
pub(super) fn describe_label(net: &Net, node: Node, v: &mut Value) {
    let label = node.label(net);
    if label != petri_core::LabelPosition::Auto {
        v["label"] = json!(label);
    }
}

/// The colours of `node`, those it has of its own.
pub(super) fn describe_color(net: &Net, node: Node, v: &mut Value) {
    let own = node.color(net);
    for (field, color) in [("color", own.outline), ("fill", own.fill)] {
        if let Some(color) = color {
            v[field] = json!(color);
        }
    }
}

/// How `arc` is drawn in the view shown, where not as usual.
pub(super) fn describe_arc_look(net: &Net, arc: &petri_core::Arc, v: &mut Value) {
    let bends = diagram::bends(net, arc);
    if !bends.is_empty() {
        v["bends"] = json!(bends.iter().map(|b| [b.x, b.y]).collect::<Vec<_>>());
    }
    let ends = diagram::ends(net, arc);
    if ends.chosen() {
        let of = |target| match diagram::end_node(arc, target) {
            Node::Place(_) => ends.place,
            Node::Transition(_) => ends.transition,
        };
        v["ends"] = json!({ "from": of(false), "to": of(true) });
    }
    if let Some(color) = arc.color {
        v["color"] = json!(color);
    }
    if arc.order != 0 {
        v["order"] = json!(arc.order);
    }
}

/// Where lines cross in the view shown, up to `most` of them; nothing if they do not.
pub(super) fn describe_all_crossings(
    net: &Net,
    arc: impl Fn(usize) -> String,
    most: usize,
    model: &mut Value,
) {
    let id = |line: usize, id: LineId| match id {
        LineId::Arc { .. } => arc(line),
        LineId::Link(p) => format!("p{}", p.0),
    };
    let all = crate::links::crossings_of(net, |_| true, crate::links::UsualCrossings::default());
    if let Some(o) = model.as_object_mut() {
        o.remove("lines_cross");
    }
    if all.is_empty() {
        return;
    }
    let shown: Vec<Value> = (all.iter().take(most))
        .map(|c| {
            json!({
                "lines": [id(c.lines[0], c.ids[0]), id(c.lines[1], c.ids[1])],
                "at": [c.at.x.round(), c.at.y.round()],
            })
        })
        .collect();
    model["lines_cross"] = json!({ "count": all.len(), "at": shown });
}

/// How crossings without a style of their own are drawn: as chosen for the whole window.
pub(super) fn describe_usual_crossings(usual: crate::links::UsualCrossings) -> Value {
    let one = |(style, size): (petri_core::CrossingStyle, f32)| json!({ "style": style.id(), "size": size });
    json!({ "arcs": one(usual.arcs), "links": one(usual.links) })
}

/// The crossings in the view shown that have a style of their own.
pub(super) fn describe_crossings(net: &Net, arc: impl Fn(usize) -> String) -> Value {
    let id = |line: usize, id: LineId| match id {
        LineId::Arc { .. } => arc(line),
        LineId::Link(p) => format!("p{}", p.0),
    };
    let all = crate::links::crossings_of(net, |_| true, crate::links::UsualCrossings::default());
    (all.iter())
        .filter_map(|c| {
            let style = net.crossing(c.ids, c.nth);
            let size = net.crossing_size(c.ids, c.nth);
            if style.is_none() && size.is_none() {
                return None;
            }
            let mut v = json!({
                "lines": [id(c.lines[0], c.ids[0]), id(c.lines[1], c.ids[1])],
                "at": [c.at.x, c.at.y],
            });
            if let Some(style) = style {
                v["style"] = json!(style.id());
            }
            if let Some(size) = size {
                v["size"] = json!(size);
            }
            Some(v)
        })
        .collect()
}
