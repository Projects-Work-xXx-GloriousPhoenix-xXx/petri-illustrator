//! Reading PNML.

mod values;

use super::write::{layouts_of, order_objects};
use super::{Imported, OURS, PETRI_OBJ, PnmlError, kebab};
use petri_core::{
    Delay, Net, ObjectId, Orientation, PlaceId, Quantity, TransitionId, TransitionSymbols,
};
use std::collections::HashMap;
use values::{add_missing_symbols, node_colors, read_arc, read_delay, symbol_name};

pub(super) type Node<'a, 'i> = roxmltree::Node<'a, 'i>;

pub(super) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(name))
}

/// The text of `<name><text>…</text></name>` and the like.
fn text_of(node: Node<'_, '_>, name: &str) -> Option<String> {
    let text = child(child(node, name)?, "text")?.text()?;
    Some(text.trim().to_owned())
}

/// `toolspecific` children of `node` for `tool`.
pub(super) fn tool<'a, 'i>(
    node: Node<'a, 'i>,
    tool: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children()
        .filter(move |c| c.has_tag_name("toolspecific") && c.attribute("tool") == Some(tool))
        .flat_map(|t| t.children().filter(Node::is_element))
}

/// The value of the element `name` in the `toolspecific` of `tool`.
pub(super) fn tool_value(node: Node<'_, '_>, tool_name: &str, name: &str) -> Option<String> {
    tool(node, tool_name)
        .find(|c| c.has_tag_name(name))
        .and_then(|c| c.text())
        .map(|t| t.trim().to_owned())
}

pub(super) fn position(node: Node<'_, '_>) -> [f32; 2] {
    let Some(p) = child(node, "graphics").and_then(|g| child(g, "position")) else {
        return [0.0, 0.0];
    };
    let coord = |name| {
        p.attribute(name)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .unwrap_or(0.0)
    };
    [coord("x"), coord("y")]
}

/// Reads a PNML document. Several nets: the first is read. Pages are merged.
///
/// # Errors
/// Not XML, no net, or arcs that do not join a place and a transition.
pub fn from_pnml(text: &str) -> Result<Imported, PnmlError> {
    let doc = roxmltree::Document::parse(text)?;
    let root = doc.root_element();
    if !root.has_tag_name("pnml") {
        return Err(PnmlError::Invalid("the root element is not <pnml>".into()));
    }
    let net_node = child(root, "net").ok_or_else(|| PnmlError::Invalid("no <net>".into()))?;
    let mut warnings = Vec::new();
    if let Some(kind) = net_node.attribute("type")
        && !kind.ends_with("/ptnet")
    {
        warnings.push(format!(
            "The net type is {kind}; it is read as a place/transition net."
        ));
    }

    let name = text_of(net_node, "name")
        .or_else(|| net_node.attribute("id").map(str::to_owned))
        .unwrap_or_default();
    let mut net = Net::new(name);
    if let Some(view) = tool_value(net_node, OURS, "view") {
        net.view = petri_core::View::named(view.trim()).unwrap_or_default();
    }
    if let Some(views) = tool_value(net_node, OURS, "views") {
        net.views = (views.split_whitespace())
            .filter_map(petri_core::View::named)
            .collect();
    }
    if let Some(templates) = tool_value(net_node, OURS, "templates") {
        match serde_json::from_str(&templates) {
            Ok(templates) => net.templates = templates,
            Err(e) => warnings.push(format!("The templates are skipped: {e}")),
        }
    }
    if let Some(symbols) = tool_value(net_node, OURS, "symbols") {
        match serde_json::from_str(&symbols) {
            Ok(symbols) => net.symbols = symbols,
            Err(e) => warnings.push(format!("The parameter values are skipped: {e}")),
        }
    }
    if let Some(colours) = tool_value(net_node, OURS, "colours") {
        match serde_json::from_str(&colours) {
            Ok(colours) => net.colours = colours,
            Err(e) => warnings.push(format!("The colours of tokens are skipped: {e}")),
        }
    }

    // Nodes are in the net itself or in pages, which may nest.
    let nodes: Vec<Node<'_, '_>> = net_node
        .descendants()
        .filter(|n| n.is_element() && n.ancestors().filter(|a| a.has_tag_name("net")).count() == 1)
        .collect();
    // Pages are Petri objects, except PetriObjModelPaint's page of free elements, and a lone
    // page that does not say it is an object.
    let pages: Vec<Node<'_, '_>> = nodes
        .iter()
        .copied()
        .filter(|n| n.has_tag_name("page"))
        .collect();
    let mut objects: HashMap<roxmltree::NodeId, ObjectId> = HashMap::new();
    // PetriObjModelPaint's index of each object's page, in the order the objects were made.
    let mut order: Vec<Option<usize>> = Vec::new();
    let mut models: Vec<(ObjectId, String)> = Vec::new();
    for page in &pages {
        let info = tool(*page, PETRI_OBJ).find(|c| c.has_tag_name("petriObject"));
        if info.and_then(|i| i.attribute("modelId")) == Some("free")
            || (info.is_none() && pages.len() == 1)
        {
            continue;
        }
        let name = info
            .and_then(|i| i.attribute("name"))
            .map(str::to_owned)
            .or_else(|| text_of(*page, "name"))
            .or_else(|| page.attribute("id").map(str::to_owned))
            .unwrap_or_default();
        let priority = info
            .and_then(|i| i.attribute("priority"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        let object = net.add_object(name, priority);
        let o = &mut net.objects[object.0 as usize];
        o.collapsed = info.and_then(|i| i.attribute("contentVisible")) == Some("false");
        o.template = tool_value(*page, OURS, "template");
        o.role = tool_value(*page, OURS, "role").and_then(|v| v.trim().parse().ok());
        o.rotation = tool_value(*page, OURS, "rotation")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0.0);
        if let Some(count) = tool_value(*page, OURS, "count") {
            match count.trim().parse() {
                Ok(count) if count > 0 => o.count = count,
                _ => warnings.push(format!("The count of a page is skipped: {count}")),
            }
        }
        o.count_symbol = tool_value(*page, OURS, "countParameter").filter(|name| !name.is_empty());
        o.folded_offset =
            tool_value(*page, OURS, "foldedOffset").and_then(|v| serde_json::from_str(&v).ok());
        o.folded_size = tool_value(*page, OURS, "foldedSize")
            .and_then(|v| serde_json::from_str::<[f32; 2]>(&v).ok());
        if let Some(values) = tool_value(*page, OURS, "values") {
            match serde_json::from_str(&values) {
                Ok(values) => o.values = values,
                Err(e) => warnings.push(format!("The parameter values of a page are skipped: {e}")),
            }
        }
        if let Some(copies) = tool_value(*page, OURS, "copies") {
            match serde_json::from_str(&copies) {
                Ok(copies) => o.copies = copies,
                Err(e) => warnings.push(format!("The values of the copies are skipped: {e}")),
            }
        }
        o.copy_symbols = tool_value(*page, OURS, "copySymbols")
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        if let Some(model) = info.and_then(|i| i.attribute("modelId")) {
            models.push((object, model.to_owned()));
        }
        objects.insert(page.id(), object);
        order.push(info.and_then(|i| i.attribute("index")?.trim().parse::<usize>().ok()));
    }
    // A page inside the page of an object is an object inside it.
    for page in &pages {
        if let Some(&object) = objects.get(&page.id()) {
            net.objects[object.0 as usize].parent = page
                .ancestors()
                .skip(1)
                .filter(|a| a.has_tag_name("page"))
                .find_map(|a| objects.get(&a.id()).copied());
        }
    }
    // Pages of PetriObjModelPaint made from one model are instances of a template.
    for (object, model) in &models {
        let shared = models.iter().filter(|(_, m)| m == model).count() > 1;
        let o = &mut net.objects[object.0 as usize];
        if shared && o.template.is_none() {
            o.template = Some(model.clone());
        }
    }
    // The object of a node: that of the nearest page that is one.
    let object_of = |node: Node<'_, '_>| {
        node.ancestors()
            .filter(|a| a.has_tag_name("page"))
            .find_map(|a| objects.get(&a.id()).copied())
    };

    let mut place_ids: HashMap<&str, PlaceId> = HashMap::new();
    let mut transition_ids: HashMap<&str, TransitionId> = HashMap::new();

    for node in nodes.iter().filter(|n| n.has_tag_name("place")) {
        let Some(id) = node.attribute("id") else {
            continue;
        };
        let tokens = text_of(*node, "initialMarking")
            .and_then(|t| t.parse::<u64>().ok())
            .unwrap_or(0);
        let name = text_of(*node, "name").unwrap_or_else(|| id.to_owned());
        let place = net.add_place(name, tokens);
        let p = &mut net.places[place.0 as usize];
        p.position = position(*node);
        if let Some(label) = tool_value(*node, OURS, "label").and_then(|v| kebab(&v)) {
            p.label = label;
        }
        p.object = object_of(*node);
        p.role = tool_value(*node, OURS, "role").and_then(|v| v.parse().ok());
        p.layouts = layouts_of(*node);
        p.color = node_colors(*node);
        p.tokens_symbol = symbol_name(*node, "initialMarkingParameter");
        p.coloured = tool_value(*node, OURS, "coloured")
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        p.numbers = tool_value(*node, OURS, "numbers").and_then(|v| serde_json::from_str(&v).ok());
        p.shared = tool_value(*node, OURS, "shared").is_some_and(|v| v.trim() == "true");
        place_ids.insert(id, place);
    }

    // Reference places stand for the place they refer to; references may chain.
    let references: HashMap<&str, &str> = nodes
        .iter()
        .filter(|n| n.has_tag_name("referencePlace"))
        .filter_map(|n| Some((n.attribute("id")?, n.attribute("ref")?)))
        .collect();
    for node in nodes.iter().filter(|n| n.has_tag_name("referencePlace")) {
        let Some(reference) = node.attribute("id") else {
            continue;
        };
        let mut target = reference;
        for _ in 0..=references.len() {
            match references.get(target) {
                Some(next) => target = next,
                None => break,
            }
        }
        let Some(&original) = place_ids.get(target) else {
            warnings.push(format!(
                "Reference place {reference} refers to no place; its arcs are skipped."
            ));
            continue;
        };
        // A name of its own, when it differs from the name of the place it stands for.
        let name = text_of(*node, "name")
            .filter(|n| !n.trim().is_empty() && *n != net.places[original.0 as usize].name)
            .unwrap_or_default();
        let place = net.add_place(name, 0);
        let p = &mut net.places[place.0 as usize];
        p.reference = Some(original);
        p.position = position(*node);
        p.object = object_of(*node);
        p.role = tool_value(*node, OURS, "role").and_then(|v| v.parse().ok());
        p.layouts = layouts_of(*node);
        p.color = node_colors(*node);
        p.next_copy = tool_value(*node, OURS, "nextCopy").is_some_and(|v| v.trim() == "true");
        if let Some(label) = tool_value(*node, OURS, "label").and_then(|v| kebab(&v)) {
            p.label = label;
        }
        place_ids.insert(reference, place);
    }
    // The lines of the links and the links of copies, once every place they may go to is known.
    for node in nodes.iter().filter(|n| n.has_tag_name("referencePlace")) {
        let Some(&place) = node.attribute("id").and_then(|id| place_ids.get(id)) else {
            continue;
        };
        let copies = tool_value(*node, OURS, "copyReferences")
            .and_then(|v| serde_json::from_str::<Vec<Option<PlaceId>>>(&v).ok())
            .unwrap_or_default();
        net.places[place.0 as usize].copy_references = (copies.into_iter())
            .map(|p| place_ids.get(format!("p{}", p?.0).as_str()).copied())
            .collect();
        let line = tool_value(*node, OURS, "link")
            .and_then(|v| serde_json::from_str::<petri_core::LinkLine>(&v).ok());
        if let Some(mut line) = line {
            let chosen = line.to.is_some();
            line.to = line
                .to
                .and_then(|p| place_ids.get(format!("p{}", p.0).as_str()).copied());
            // Its bends are those of the line to that place.
            if chosen == line.to.is_some() {
                net.places[place.0 as usize].line = line;
            }
        }
    }

    for node in nodes.iter().filter(|n| n.has_tag_name("transition")) {
        let Some(id) = node.attribute("id") else {
            continue;
        };
        let name = text_of(*node, "name").unwrap_or_else(|| id.to_owned());
        let priority = tool_value(*node, PETRI_OBJ, "priority")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let transition = net.add_transition(name.clone(), priority);
        let t = &mut net.transitions[transition.0 as usize];
        t.position = position(*node);
        // A law PetriObjModelPaint lacks is kept in our element, as JSON.
        t.delay = match tool_value(*node, OURS, "delay")
            .and_then(|v| serde_json::from_str::<Delay>(&v).ok())
            .filter(Delay::is_valid)
        {
            Some(delay) => delay,
            None => read_delay(*node, &name, &mut warnings),
        };
        if let Some(label) = tool_value(*node, OURS, "label").and_then(|v| kebab(&v)) {
            t.label = label;
        }
        if let Some(orientation) =
            tool_value(*node, OURS, "orientation").and_then(|v| kebab::<Orientation>(&v))
        {
            t.orientation = orientation;
        }
        t.per_unit = tool_value(*node, OURS, "perUnit").and_then(|v| serde_json::from_str(&v).ok());
        t.by_colour = tool_value(*node, OURS, "byColour")
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        t.channels = tool_value(*node, OURS, "channels").and_then(|v| v.parse().ok());
        t.probability = tool_value(*node, PETRI_OBJ, "probability")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|p| (0.0..=1.0).contains(p))
            .unwrap_or(1.0);
        t.symbols = TransitionSymbols {
            delay: symbol_name(*node, "timeDelayParameter"),
            priority: symbol_name(*node, "priorityParameter"),
            probability: symbol_name(*node, "probabilityParameter"),
            channels: tool_value(*node, OURS, "channelsParameter").filter(|v| !v.is_empty()),
            per_unit: tool_value(*node, OURS, "perUnitParameter").filter(|v| !v.is_empty()),
        };
        t.object = object_of(*node);
        t.role = tool_value(*node, OURS, "role").and_then(|v| v.parse().ok());
        t.layouts = layouts_of(*node);
        t.color = node_colors(*node);
        transition_ids.insert(id, transition);
    }

    for node in nodes.iter().filter(|n| n.has_tag_name("arc")) {
        read_arc(*node, &place_ids, &transition_ids, &mut net, &mut warnings)?;
    }

    // Written with the numbers in the ids of the file.
    net.move_number_sources(&|p| place_ids.get(format!("p{}", p.0).as_str()).copied());
    order_objects(&mut net, &order);
    give_missing_roles(&mut net);
    add_missing_symbols(&mut net, &mut warnings);
    if let Some(crossings) = tool_value(net_node, OURS, "crossings") {
        match serde_json::from_str(&crossings) {
            Ok(crossings) => {
                net.crossings = crossings;
                // Written with the numbers in the ids of the file.
                net.move_crossings(
                    &|p| place_ids.get(format!("p{}", p.0).as_str()).copied(),
                    &|t| transition_ids.get(format!("t{}", t.0).as_str()).copied(),
                );
            }
            Err(e) => warnings.push(format!("The styles of single crossings are skipped: {e}")),
        }
    }
    if let Some(condition) = tool_value(net_node, OURS, "stopWhen") {
        match serde_json::from_str::<petri_core::Group>(&condition) {
            Ok(mut condition) => {
                // Written with the numbers in the ids of the file.
                condition.change(&mut |what| match what {
                    Quantity::Tokens(p) => (place_ids.get(format!("p{}", p.0).as_str()))
                        .map_or(Quantity::Unset, |&p| Quantity::Tokens(p)),
                    Quantity::Ended(t) => (transition_ids.get(format!("t{}", t.0).as_str()))
                        .map_or(Quantity::Unset, |&t| Quantity::Ended(t)),
                    Quantity::Firing(t) => (transition_ids.get(format!("t{}", t.0).as_str()))
                        .map_or(Quantity::Unset, |&t| Quantity::Firing(t)),
                    other => other,
                });
                net.stop_when = condition;
            }
            Err(e) => warnings.push(format!("The condition to wind to is skipped: {e}")),
        }
    }
    if let Some(times) = tool_value(net_node, OURS, "tokenTimes") {
        match serde_json::from_str::<Vec<petri_core::TokenTime>>(&times) {
            // Written with the numbers in the ids of the file, too.
            Ok(times) => {
                net.token_times = (times.iter())
                    .filter_map(|time| {
                        time.moved(&|p| place_ids.get(format!("p{}", p.0).as_str()).copied())
                    })
                    .collect();
            }
            Err(e) => warnings.push(format!("The times of tokens are skipped: {e}")),
        }
    }
    Ok(Imported { net, warnings })
}

/// Nodes of template instances without a role (from PetriObjModelPaint) get one by their order
/// in their object: the n-th place of one instance matches the n-th place of another.
fn give_missing_roles(net: &mut Net) {
    for (i, object) in net.objects.iter().enumerate() {
        if object.template.is_none() {
            continue;
        }
        let o = Some(ObjectId(index(i)));
        let places = net.places.iter_mut().filter(|p| p.object == o);
        for (n, place) in places.enumerate() {
            place.role = place.role.or(Some(index(n)));
        }
        let transitions = net.transitions.iter_mut().filter(|t| t.object == o);
        for (n, t) in transitions.enumerate() {
            t.role = t.role.or(Some(index(n)));
        }
    }
}

pub(super) fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}
