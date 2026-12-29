//! The copies of objects ×N in the view of the net, each with an id of its own: `t2#3` is the
//! third copy of `t2`. How a copy is drawn is set there; the net itself is that of the model.

use eframe::egui::Vec2;
use petri_core::{Direction, Net, ObjectId, View};
use serde_json::{Value, json};

use super::batch::{Batch, Item};
use super::fields::{names, number, required, text};
use super::index;
use super::looks::{set_crossing, update_look};
use crate::diagram::{self, Node};
use crate::net_copies::{Origin, Origins, drawn, kept};

/// What `update` may change of one copy.
const OF_COPY: [&str; 12] = [
    "op",
    "item",
    "name",
    "x",
    "y",
    "label",
    "orientation",
    "bends",
    "ends",
    "color",
    "fill",
    "order",
];

/// `name` without the number of a copy at its end, and that number from 0.
fn split(name: &str) -> (&str, Option<usize>) {
    let parts = name.rsplit_once('#').and_then(|(name, copy)| {
        let copy = copy.parse::<usize>().ok()?.checked_sub(1)?;
        Some((name, copy))
    });
    parts.map_or((name, None), |(name, copy)| (name, Some(copy)))
}

/// What is drawn for `name`: one copy, or all of them if it does not say which.
fn find(net: &Net, batch: &Batch, from: &Origins, name: &str) -> Result<Vec<Item>, String> {
    // A name of the user's may have the sign too.
    let (item, copy) = match batch.item(net, name) {
        Ok(item) => (item, None),
        Err(e) => match split(name) {
            (name, Some(copy)) => (batch.item(net, name)?, Some(copy)),
            _ => return Err(e),
        },
    };
    let of = |list: &[Origin], index: usize, make: fn(usize) -> Item| {
        let all = (list.iter().enumerate()).filter(|(_, o)| o.index == index);
        let found: Vec<Item> = all
            .filter(|(_, o)| copy.is_none_or(|c| c == o.copy))
            .map(|(i, _)| make(i))
            .collect();
        let many = list.iter().find(|o| o.index == index).map_or(0, |o| o.of);
        match (many, found.is_empty()) {
            (0, _) => Err(format!(
                "{} is not drawn in the net view: it is a reference, drawn as its place",
                item.id()
            )),
            (_, true) if from.sampled && copy.is_some_and(|c| c < many) => Err(format!(
                "{name} is not drawn: of {many} copies only the first two and the last are"
            )),
            (_, true) => Err(format!("{name}: there are {many} of {}", item.id())),
            _ => Ok(found),
        }
    };
    match item {
        Item::Place(i) => of(&from.places, i, Item::Place),
        Item::Transition(i) => of(&from.transitions, i, Item::Transition),
        Item::Arc(i) => of(&from.arcs, i, Item::Arc),
        Item::Object(o) => {
            let count = net.objects[o].count as usize;
            if let Some(copy) = copy.filter(|&c| c >= count) {
                return Err(format!("{name}: there is no copy {} of {count}", copy + 1));
            }
            let mut found = Vec::new();
            for node in diagram::members(net, ObjectId(index(o))) {
                let (list, i, make): (_, _, fn(usize) -> Item) = match node {
                    Node::Place(p) => (&from.places, p.0 as usize, Item::Place),
                    Node::Transition(t) => (&from.transitions, t.0 as usize, Item::Transition),
                };
                for (at, origin) in (list.iter().enumerate()).filter(|(_, x)| x.index == i) {
                    if copy.is_some() && origin.of != 1 && origin.of != count {
                        return Err(format!(
                            "{} holds or is inside other counted objects: name the copies of \
                             its nodes",
                            item.id()
                        ));
                    }
                    // A place all the copies share is of none of them.
                    if copy.is_none_or(|c| origin.of != 1 && c == origin.copy) {
                        found.push(make(at));
                    }
                }
            }
            Ok(found)
        }
    }
}

fn nodes_of(net: &Net, batch: &Batch, from: &Origins, op: &Value) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();
    for name in names(op, "items")? {
        nodes.extend(
            find(net, batch, from, &name)?
                .into_iter()
                .filter_map(Item::node),
        );
    }
    nodes.sort_by_key(|n| super::reading::node_id(*n));
    nodes.dedup();
    Ok(nodes)
}

/// Does `op`, if it is about how copies are drawn, to the net with its copies; `None` if it is to
/// be done to the model.
pub(super) fn apply(
    net: &mut Net,
    batch: &Batch,
    op: &Value,
    kind: &str,
) -> Option<Result<(), String>> {
    if batch.template || !matches!(kind, "update" | "move" | "arrange" | "crossing") {
        return None;
    }
    let Some((shown, from)) = drawn(net, true) else {
        let field = if kind == "crossing" { "lines" } else { "items" };
        let named = match op.get("item").and_then(Value::as_str) {
            Some(name) => vec![name.to_owned()],
            None => names(op, field).unwrap_or_default(),
        };
        let copy = named.iter().find(|n| {
            let (name, copy) = split(n);
            copy.is_some() && batch.item(net, n).is_err() && batch.item(net, name).is_ok()
        })?;
        return Some(Err(format!(
            "`{copy}`: single copies of objects with a count are drawn only in the net view \
             (show_view)"
        )));
    };
    let mut shown = shown;
    let done = match kind {
        "update" => match update(net, &mut shown, batch, &from, op) {
            Ok(true) => Ok(()),
            Ok(false) => return None,
            Err(e) => Err(e),
        },
        "move" => move_nodes(net, &mut shown, batch, &from, op),
        "arrange" => arrange(net, &mut shown, batch, &from, op),
        _ => crossing(net, &mut shown, batch, &from, op),
    };
    Some(done.map(|()| *net = kept(net, &shown, &from)))
}

/// Whether the whole of the update was done here.
fn update(
    net: &Net,
    shown: &mut Net,
    batch: &Batch,
    from: &Origins,
    op: &Value,
) -> Result<bool, String> {
    let name = required(op, "item")?;
    let one = batch.item(net, name).is_err() && split(name).1.is_some();
    let fields = op.as_object().into_iter().flat_map(|m| m.keys());
    if !one {
        // Of all the copies: what is the model's own goes there.
        let many = match batch.item(net, name)? {
            Item::Object(_) => return Ok(false),
            Item::Place(i) => from.places.iter().find(|o| o.index == i),
            Item::Transition(i) => from.transitions.iter().find(|o| o.index == i),
            Item::Arc(i) => from.arcs.iter().find(|o| o.index == i),
        };
        let many = many.map_or(0, |o| o.of);
        let place = ["x", "y", "bends"].iter().find(|f| op.get(**f).is_some());
        return match place {
            Some(field) if many > 1 => Err(format!(
                "{name} is drawn {many} times in the net view: say whose `{field}`, {name}#1 to \
                 {name}#{many}"
            )),
            _ => Ok(false),
        };
    }
    if let Some(field) = fields.into_iter().find(|f| !OF_COPY.contains(&f.as_str())) {
        return Err(format!(
            "`{field}` is not of one copy: only how it is drawn is ({}). The net is changed by \
             the item itself, the values of a copy by `copies` of its object",
            OF_COPY[2..].join(", ")
        ));
    }
    let [item] = find(net, batch, from, name)?[..] else {
        return Err(format!("{name} is an object: `move` it, or name its nodes"));
    };
    if let Some(node) = item.node() {
        let was = node.position(shown);
        #[allow(clippy::cast_possible_truncation)]
        let at = eframe::egui::Pos2::new(
            number(op, "x")?.map_or(was.x, |x| x as f32),
            number(op, "y")?.map_or(was.y, |y| y as f32),
        );
        node.set_position(shown, at);
        diagram::hold_bends(shown, &[node], at - was);
    }
    match (text(op, "name"), item) {
        (Some(name), Item::Place(i)) => name.clone_into(&mut shown.places[i].name),
        (Some(name), Item::Transition(i)) => name.clone_into(&mut shown.transitions[i].name),
        _ => {}
    }
    update_look(shown, item, op)?;
    Ok(true)
}

fn move_nodes(
    net: &Net,
    shown: &mut Net,
    batch: &Batch,
    from: &Origins,
    op: &Value,
) -> Result<(), String> {
    #[allow(clippy::cast_possible_truncation)]
    let by = Vec2::new(
        number(op, "dx")?.unwrap_or(0.0) as f32,
        number(op, "dy")?.unwrap_or(0.0) as f32,
    );
    let nodes = nodes_of(net, batch, from, op)?;
    diagram::hold_bends(shown, &nodes, by);
    for node in nodes {
        let at = node.position(shown);
        node.set_position(shown, at + by);
    }
    Ok(())
}

fn arrange(
    net: &Net,
    shown: &mut Net,
    batch: &Batch,
    from: &Origins,
    op: &Value,
) -> Result<(), String> {
    let nodes = match op.get("items") {
        Some(_) => nodes_of(net, batch, from, op)?,
        None => Vec::new(),
    };
    if op.get("items").is_some() && nodes.is_empty() {
        return Err("`items` names no nodes".to_owned());
    }
    crate::layout::arrange(shown, &nodes);
    Ok(())
}

fn crossing(
    net: &Net,
    shown: &mut Net,
    batch: &Batch,
    from: &Origins,
    op: &Value,
) -> Result<(), String> {
    let mut lines = Vec::new();
    for name in names(op, "lines")? {
        match find(net, batch, from, &name)?[..] {
            [line] => lines.push(line),
            ref all => {
                return Err(format!(
                    "{name} is drawn {} times in the net view: say which, as {name}#1",
                    all.len()
                ));
            }
        }
    }
    let lines = <[Item; 2]>::try_from(lines)
        .map_err(|_| "`lines` are the two lines that cross".to_owned())?;
    set_crossing(shown, lines, op)
}

/// The id of a node or an arc drawn: of the model, with the number of the copy if there are more.
fn id(kind: char, o: Origin) -> String {
    if o.of == 1 {
        format!("{kind}{}", o.index)
    } else {
        format!("{kind}{}#{}", o.index, o.copy + 1)
    }
}

/// Adds to `model`, which describes `net`, how the copies are drawn in the view of the net.
pub(super) fn describe(net: &Net, model: &mut Value) {
    let Some((shown, from)) = drawn(net, true) else {
        return;
    };
    let mut put = |list: &str, o: Origin, v: Value| {
        if o.of > 1
            && let Some(item) = model[list].get_mut(o.index)
        {
            match item["drawn"].as_array_mut() {
                Some(all) => all.push(v),
                None => item["drawn"] = json!([v]),
            }
        }
    };
    let node = |kind: char, o: Origin, n: Node, name: &str| {
        let at = n.position(&shown);
        let mut v = json!({ "id": id(kind, o), "name": name, "x": at.x, "y": at.y });
        super::describe_looks::describe_label(&shown, n, &mut v);
        super::describe_looks::describe_color(&shown, n, &mut v);
        v
    };
    for (i, (p, &o)) in shown.places.iter().zip(&from.places).enumerate() {
        let n = Node::Place(diagram::place_id(i));
        put("places", o, node('p', o, n, &p.name));
    }
    for (i, (t, &o)) in shown.transitions.iter().zip(&from.transitions).enumerate() {
        let n = Node::Transition(diagram::transition_id(i));
        let mut v = node('t', o, n, &t.name);
        v["orientation"] = json!(t.turn(View::Net));
        put("transitions", o, v);
    }
    for (a, &o) in shown.arcs.iter().zip(&from.arcs) {
        let place = id('p', from.places[a.place.0 as usize]);
        let transition = id('t', from.transitions[a.transition.0 as usize]);
        let (source, target) = match a.direction {
            Direction::Input => (place, transition),
            Direction::Output => (transition, place),
        };
        let mut v = json!({ "id": id('a', o), "from": source, "to": target });
        super::describe_looks::describe_arc_look(&shown, a, &mut v);
        put("arcs", o, v);
    }
    if !shown.crossings.is_empty() {
        model["crossings"] =
            super::describe_looks::describe_crossings(&shown, |line| id('a', from.arcs[line]));
    }
    super::describe_looks::describe_all_crossings(&shown, |line| id('a', from.arcs[line]), model);
}
