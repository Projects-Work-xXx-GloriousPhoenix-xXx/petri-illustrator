//! The net as the tools give it: `get_model`, `list_templates`, `validate_model`.

use super::fields::text;
use super::{index, loose_warning, place_name, revision, transition_name};
use crate::app::App;
use crate::diagram;
use crate::diagram::Node;
use crate::mcp::Output;
use petri_core::{Direction, LineId, Net, ObjectId, ParameterTarget, Template, View};
use serde_json::{Value, json};

fn object_id(o: Option<ObjectId>) -> Value {
    o.map_or(Value::Null, |o| json!(format!("o{}", o.0)))
}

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
    if !ends.is_empty() {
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

/// `net` as the assistant reads it.
fn describe(net: &Net) -> Value {
    let places: Vec<Value> = net
        .places
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut v = json!({
                "id": format!("p{i}"),
                "name": net.place_name(diagram::place_id(i)),
                "tokens": p.initial_tokens,
                "x": p.position[0],
                "y": p.position[1],
                "object": object_id(p.object),
            });
            if net.objects.iter().any(|_| true) {
                v["qualified"] = json!(place_name(net, i));
            }
            if let Some(r) = p.reference {
                v["reference_to"] = json!(format!("p{}", r.0));
                if let Some(to) = net.link_end(diagram::place_id(i)).filter(|&to| to != r) {
                    v["line_to"] = json!(format!("p{}", to.0));
                }
                if net.next_copy_of(diagram::place_id(i)).is_some() {
                    v["next_copy"] = json!(true);
                }
                if !p.copy_references.is_empty() {
                    let own = p.copy_references.iter().map(|to| to.unwrap_or(r));
                    v["copies_to"] = json!(own.map(|to| format!("p{}", to.0)).collect::<Vec<_>>());
                }
            } else if unconnected_input(net, i) {
                v["unconnected_input"] = json!(true);
            }
            if let Some(name) = &p.tokens_symbol {
                v["bind"] = json!({ "tokens": name });
            }
            if !p.coloured.is_empty() {
                v["coloured"] = json!(p.coloured);
            }
            if p.shared {
                v["shared"] = json!(true);
            }
            describe_label(net, Node::Place(diagram::place_id(i)), &mut v);
            describe_color(net, Node::Place(diagram::place_id(i)), &mut v);
            let route = p.line.route(net.view);
            if p.reference.is_some() && net.view != View::Net {
                if !route.is_empty() {
                    v["line"] = json!(route);
                }
                if let Some(color) = p.line.color {
                    v["line"]["color"] = json!(color);
                }
            }
            v
        })
        .collect();
    let transitions: Vec<Value> = net
        .transitions
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut v = json!({
                "id": format!("t{i}"),
                "name": t.name,
                "qualified": transition_name(net, i),
                "x": t.position[0],
                "y": t.position[1],
                "delay": t.delay,
                "priority": t.priority,
                "probability": t.probability,
                "channels": t.channels,
                "object": object_id(t.object),
                "orientation": t.turn(net.view),
            });
            describe_label(net, Node::Transition(diagram::transition_id(i)), &mut v);
            describe_color(net, Node::Transition(diagram::transition_id(i)), &mut v);
            if !t.by_colour.is_empty() {
                v["by_colour"] = json!(t.by_colour);
            }
            if !t.symbols.is_empty() {
                v["bind"] = json!(t.symbols);
            }
            v
        })
        .collect();
    let arcs: Vec<Value> = net
        .arcs
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (p, t) = (format!("p{}", a.place.0), format!("t{}", a.transition.0));
            let (from, to) = match a.direction {
                Direction::Input => (p, t),
                Direction::Output => (t, p),
            };
            let mut v = json!({ "id": format!("a{i}"), "from": from, "to": to, "weight": a.weight, "kind": a.kind });
            if a.colours.any {
                v["any_colour"] = json!(true);
            }
            if !a.colours.of.is_empty() {
                v["coloured"] = json!(a.colours.of);
            }
            if let Some(name) = &a.weight_symbol {
                v["bind"] = json!({ "weight": name });
            }
            describe_arc_look(net, a, &mut v);
            v
        })
        .collect();
    let frames = diagram::frames(net);
    let links = crate::links::drawing(net, &frames);
    let objects: Vec<Value> = net
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let members: Vec<String> = diagram::members(net, ObjectId(index(i)))
                .into_iter()
                .map(node_id)
                .collect();
            let mut v = json!({
                "id": format!("o{i}"),
                "name": o.name,
                "priority": o.priority,
                "count": o.count,
                "template": o.template,
                "values": o.values,
                "folded": o.collapsed,
                "rotation": o.rotation,
                "parent": o.parent.map(|p| format!("o{}", p.0)),
                "members": members,
            });
            if !o.copies.is_empty() {
                v["copies"] = json!(o.copies);
            }
            if !o.copy_symbols.is_empty() {
                v["copies_bind"] = json!(o.copy_symbols);
            }
            if let Some(f) = (frames.iter()).find(|f| f.object.0 as usize == i && f.collapsed) {
                let (at, size) = (f.rect.min, f.rect.size());
                v["box"] = json!({ "left": at.x, "top": at.y, "width": size.x, "height": size.y });
                v["ports"] = describe_ports(&links, f);
            }
            v
        })
        .collect();
    let mut model = json!({
        "name": net.name,
        "stop_when": crate::mcp_analysis::describe_condition(&net.stop_when),
        "parameters": net.symbols,
        "places": places,
        "transitions": transitions,
        "arcs": arcs,
        "objects": objects,
    });
    if !net.colours.is_empty() {
        model["token_colours"] = json!(net.colours);
    }
    if !net.crossings.is_empty() {
        model["crossings"] = describe_crossings(net, |line| format!("a{line}"));
    }
    describe_all_crossings(net, |line| format!("a{line}"), &mut model);
    model
}

/// Where the lines of links end at the box of a folded object, whoever chose it.
fn describe_ports(links: &crate::links::Drawing, frame: &diagram::Frame) -> Value {
    (links.ports.iter())
        .filter(|p| p.object == frame.object)
        .map(|p| {
            let spot = p.spot(frame.rect);
            let lines: Vec<Value> = (links.ends_at_port(p.at, 0.0).into_iter())
                .map(|(line, end)| {
                    let end = if end == crate::links::Handle::From {
                        "from"
                    } else {
                        "to"
                    };
                    json!({ "line": format!("p{}", line.0), "end": end })
                })
                .collect();
            json!({
                "place": format!("p{}", p.place.0),
                "name": p.label,
                "side": spot.side,
                "along": spot.along,
                "lines": lines,
            })
        })
        .collect()
}

/// Where lines cross in the view shown, up to a number of them; nothing if they do not.
pub(super) fn describe_all_crossings(net: &Net, arc: impl Fn(usize) -> String, model: &mut Value) {
    const MOST: usize = 60;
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
    let shown: Vec<Value> = (all.iter().take(MOST))
        .map(|c| {
            json!({
                "lines": [id(c.lines[0], c.ids[0]), id(c.lines[1], c.ids[1])],
                "at": [c.at.x.round(), c.at.y.round()],
            })
        })
        .collect();
    model["lines_cross"] = json!({ "count": all.len(), "at": shown });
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

fn describe_template(template: &Template, net: &Net) -> Value {
    let mut v = describe(&template.net);
    v["inputs"] = json!(
        template
            .inputs
            .iter()
            .filter_map(|&r| crate::templates::own_place(template, r))
            .map(|p| format!("p{}", p.0))
            .collect::<Vec<_>>()
    );
    v["parameters"] = json!(
        template
            .parameters
            .iter()
            .map(|p| {
                let field = match p.target {
                    ParameterTarget::Delay { .. } => "delay",
                    ParameterTarget::Priority { .. } => "priority",
                    ParameterTarget::Channels { .. } => "channels",
                    ParameterTarget::Probability { .. } => "probability",
                    ParameterTarget::Tokens { .. } => "tokens",
                    ParameterTarget::Weight { .. } => "weight",
                };
                let mut items = crate::templates::parameter_items(template, p);
                let mut d = json!({
                    "name": p.name,
                    "field": field,
                    "default": crate::templates::template_value(template, p),
                });
                // One item, or one in each object it reaches.
                if p.objects.is_empty() {
                    d["item"] = json!(items.pop());
                } else {
                    d["items"] = json!(items);
                }
                d
            })
            .collect::<Vec<_>>()
    );
    let instances: Vec<String> = crate::templates::instances(net, &template.name)
        .into_iter()
        .map(|o| format!("o{} {}", o.0, net.objects[o.0 as usize].name))
        .collect();
    v["instances"] = json!(instances);
    v
}

pub(super) fn node_id(node: Node) -> String {
    match node {
        Node::Place(p) => format!("p{}", p.0),
        Node::Transition(t) => format!("t{}", t.0),
    }
}

impl App {
    pub(super) fn tool_get(&self, args: &Value) -> Result<Output, String> {
        let document = self.document();
        if text(args, "format") == Some("native") {
            let native: Value =
                serde_json::from_str(&petri_io::to_json(&document).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            return Ok(Output::Json(json!({
                "revision": revision(&document),
                "model": native,
            })));
        }
        let mut v = match text(args, "template") {
            Some(name) => describe_template(
                document
                    .template(name)
                    .ok_or_else(|| format!("the net has no template `{name}`"))?,
                &document,
            ),
            None => {
                let mut model = describe(&document);
                super::drawn_copies::describe(&document, &mut model);
                model
            }
        };
        v["revision"] = json!(revision(&document));
        v["view"] = json!(document.view.name());
        let views: Vec<&str> = (document.views_made().iter()).map(|v| v.name()).collect();
        v["views"] = json!(views);
        v["file"] = json!(self.file().map(|p| p.display().to_string()));
        v["unsaved"] = json!(self.unsaved());
        v["templates"] = json!(
            document
                .templates
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        );
        v["library"] = json!(
            self.library
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        );
        v["arc_kinds"] = json!(self.registry.ids().collect::<Vec<_>>());
        Ok(Output::Json(v))
    }

    pub(super) fn tool_validate(&self) -> Value {
        let net = self.document();
        let error = net.validate(&self.registry).err().map(|e| e.to_string());
        let mut warnings = Vec::new();
        let stood_for = diagram::stood_for(&net);
        for node in diagram::nodes(&net) {
            let used = net.arcs.iter().any(|a| match node {
                Node::Place(p) => net.resolve(a.place) == net.resolve(p),
                Node::Transition(t) => a.transition == t,
            }) || matches!(node, Node::Place(p) if stood_for.contains(&p));
            if !used {
                warnings.push(format!(
                    "{} ({}) has no arcs",
                    node_id(node),
                    qualified(&net, node)
                ));
            }
        }
        for (i, _) in net.transitions.iter().enumerate() {
            let t = diagram::transition_id(i);
            let fed = net.arcs.iter().any(|a| {
                a.transition == t && a.direction == Direction::Input && a.kind != "inhibitor"
            });
            let feeds = net.arcs.iter().any(|a| a.transition == t);
            if feeds && !fed {
                warnings.push(format!(
                    "t{i} ({}) takes no tokens: it can fire again and again at once unless its \
                     delay holds it",
                    transition_name(&net, i)
                ));
            }
        }
        warnings.extend(loose_warning(&net));
        for (a, b) in crate::views::overlaps(&net) {
            let name = |o: ObjectId| &net.objects[o.0 as usize].name;
            warnings.push(format!(
                "the frames of o{} ({}) and o{} ({}) lie over each other in the view of the \
                 objects: move one",
                a.0,
                name(a),
                b.0,
                name(b)
            ));
        }
        json!({
            "valid": error.is_none(),
            "error": error,
            "warnings": warnings,
            "revision": revision(&net),
        })
    }

    pub(super) fn tool_templates(&self) -> Value {
        let document = self.document();
        let describe = |t: &Template, where_: &str| {
            json!({
                "name": t.name,
                "in": where_,
                "places": t.net.places.len(),
                "transitions": t.net.transitions.len(),
                "inputs": t.inputs.iter().filter_map(|&r| t.net.places.iter().find(|p| p.role == Some(r)).map(|p| p.name.clone())).collect::<Vec<_>>(),
                "parameters": t.parameters.iter().map(|p| json!({
                    "name": p.name,
                    "default": crate::templates::template_value(t, p),
                })).collect::<Vec<_>>(),
                "instances": crate::templates::instances(&document, &t.name).into_iter().map(|o| document.objects[o.0 as usize].name.clone()).collect::<Vec<_>>(),
            })
        };
        let mut list: Vec<Value> = document
            .templates
            .iter()
            .map(|t| describe(t, "net"))
            .collect();
        list.extend(
            self.library
                .iter()
                .filter(|t| document.template(&t.name).is_none())
                .map(|t| describe(t, "library")),
        );
        json!({ "templates": list })
    }
}

/// Whether place `i` is an input of a template instance that is not connected yet (a place of
/// the instance's own until linked to a place outside).
pub(super) fn unconnected_input(net: &Net, i: usize) -> bool {
    let place = &net.places[i];
    place.reference.is_none()
        && place.object.is_some_and(|o| {
            crate::templates::template_of(net, o)
                .is_some_and(|t| place.role.is_some_and(|r| t.inputs.contains(&r)))
        })
}

pub(super) fn qualified(net: &Net, node: Node) -> String {
    match node {
        Node::Place(p) => net.qualified_place_name(p),
        Node::Transition(t) => net.qualified_transition_name(t),
    }
}
