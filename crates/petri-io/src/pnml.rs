//! PNML (ISO/IEC 15909-2) for place/transition nets, with the extensions of PetriObjModelPaint.
//!
//! Reading takes the standard parts (places, transitions, arcs, names, markings, positions, arc
//! inscriptions) and the `toolspecific` elements of PetriObjModelPaint (`tool="PetriObjModel"`):
//! delays, priorities, and information, hold and dynamic-priority arcs. Pages are Petri objects,
//! and reference places (`referencePlace`) stand for the place they refer to.
//!
//! Writing produces the same PetriObjModelPaint elements, a page per object, so the net opens
//! there too. What PetriObjModelPaint has no element for (inhibitor arcs, channels, label positions,
//! orientation) goes into a separate `toolspecific tool="petri-illustrator"` element, which
//! other tools skip.

use std::collections::HashMap;
use std::fmt::Write as _;

use petri_core::{
    Delay, Direction, LabelPosition, Net, ObjectId, Orientation, PlaceId, Quantity, Symbol,
    TransitionId, TransitionSymbols,
};

const NAMESPACE: &str = "http://www.pnml.org/version-2009/grammar/pnml";
const PT_NET: &str = "http://www.pnml.org/version-2009/grammar/ptnet";
const PETRI_OBJ: &str = "PetriObjModel";
const PETRI_OBJ_VERSION: &str = "2.8.1";
const OURS: &str = "petri-illustrator";

/// Errors when reading PNML.
#[derive(Debug)]
#[non_exhaustive]
pub enum PnmlError {
    /// Not well-formed XML.
    Xml(roxmltree::Error),
    /// Well-formed, but not a PNML net this reader understands.
    Invalid(String),
}

impl std::fmt::Display for PnmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "invalid XML: {e}"),
            Self::Invalid(why) => write!(f, "invalid PNML: {why}"),
        }
    }
}

impl std::error::Error for PnmlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Xml(e) => Some(e),
            Self::Invalid(_) => None,
        }
    }
}

impl From<roxmltree::Error> for PnmlError {
    fn from(e: roxmltree::Error) -> Self {
        Self::Xml(e)
    }
}

/// A net read from PNML, with what could not be carried over.
#[derive(Debug)]
pub struct Imported {
    pub net: Net,
    /// Parts of the file that were skipped or changed, in words, for the user.
    pub warnings: Vec<String>,
}

// ---- reading -----------------------------------------------------------------------------------

type Node<'a, 'i> = roxmltree::Node<'a, 'i>;

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(name))
}

/// The text of `<name><text>…</text></name>` and the like.
fn text_of(node: Node<'_, '_>, name: &str) -> Option<String> {
    let text = child(child(node, name)?, "text")?.text()?;
    Some(text.trim().to_owned())
}

/// `toolspecific` children of `node` for `tool`.
fn tool<'a, 'i>(node: Node<'a, 'i>, tool: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children()
        .filter(move |c| c.has_tag_name("toolspecific") && c.attribute("tool") == Some(tool))
        .flat_map(|t| t.children().filter(Node::is_element))
}

/// The value of the element `name` in the `toolspecific` of `tool`.
fn tool_value(node: Node<'_, '_>, tool_name: &str, name: &str) -> Option<String> {
    tool(node, tool_name)
        .find(|c| c.has_tag_name(name))
        .and_then(|c| c.text())
        .map(|t| t.trim().to_owned())
}

fn position(node: Node<'_, '_>) -> [f32; 2] {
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

fn kebab<T: serde::de::DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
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
        p.tokens_symbol = symbol_name(*node, "initialMarkingParameter");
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
        };
        t.object = object_of(*node);
        t.role = tool_value(*node, OURS, "role").and_then(|v| v.parse().ok());
        t.layouts = layouts_of(*node);
        transition_ids.insert(id, transition);
    }

    for node in nodes.iter().filter(|n| n.has_tag_name("arc")) {
        read_arc(*node, &place_ids, &transition_ids, &mut net, &mut warnings)?;
    }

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
                    other => other,
                });
                net.stop_when = condition;
            }
            Err(e) => warnings.push(format!("The condition to wind to is skipped: {e}")),
        }
    }
    Ok(Imported { net, warnings })
}

/// The name of the PetriObjModelPaint parameter `tag` of a node, if it has one.
fn symbol_name(node: Node<'_, '_>, tag: &str) -> Option<String> {
    tool_value(node, PETRI_OBJ, tag)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// PetriObjModelPaint names parameters without values (it asks for them before a run): each
/// one the file names but does not give a value of gets the value its first field has.
fn add_missing_symbols(net: &mut Net, warnings: &mut Vec<String>) {
    let mut found: Vec<(String, f64)> = Vec::new();
    for place in &net.places {
        if let Some(name) = &place.tokens_symbol {
            #[allow(clippy::cast_precision_loss)]
            found.push((name.clone(), place.initial_tokens as f64));
        }
    }
    for t in &net.transitions {
        let s = &t.symbols;
        #[allow(clippy::cast_precision_loss)]
        let fields = [
            (&s.delay, t.delay.mean()),
            (&s.priority, t.priority as f64),
            (&s.probability, t.probability),
            (&s.channels, f64::from(t.channels.unwrap_or(1))),
        ];
        for (name, value) in fields {
            if let Some(name) = name {
                found.push((name.clone(), value));
            }
        }
    }
    for arc in &net.arcs {
        if let Some(name) = &arc.weight_symbol {
            #[allow(clippy::cast_precision_loss)]
            found.push((name.clone(), arc.weight as f64));
        }
    }
    for (name, value) in found {
        if net.symbol(&name).is_none() {
            warnings.push(format!(
                "Parameter {name} has no value in the file; it starts at {value}."
            ));
            net.symbols.push(Symbol { name, value });
        }
    }
}

/// The delay of a PetriObjModelPaint transition.
fn read_delay(node: Node<'_, '_>, name: &str, warnings: &mut Vec<String>) -> Delay {
    let number = |tag| {
        tool_value(node, PETRI_OBJ, tag)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let mean = number("delayMeanValue").or_else(|| number("timeDelay"));
    let Some(mean) = mean else {
        return Delay::default();
    };
    let deviation = number("standardDeviation").unwrap_or(0.0);
    match tool_value(node, PETRI_OBJ, "distribution").as_deref() {
        None | Some("" | "null" | "const") => Delay::Constant { value: mean },
        Some("exp") => Delay::Exponential { mean },
        Some("unif") => Delay::Uniform {
            mean,
            spread: deviation,
        },
        Some("norm") => Delay::Normal { mean, deviation },
        Some(other) => {
            warnings.push(format!(
                "{name}: the {other} distribution is not supported yet; a constant delay of \
                 {mean} is used."
            ));
            Delay::Constant { value: mean }
        }
    }
}

fn read_arc(
    node: Node<'_, '_>,
    places: &HashMap<&str, PlaceId>,
    transitions: &HashMap<&str, TransitionId>,
    net: &mut Net,
    warnings: &mut Vec<String>,
) -> Result<(), PnmlError> {
    let (Some(source), Some(target)) = (node.attribute("source"), node.attribute("target")) else {
        return Err(PnmlError::Invalid("an arc without source or target".into()));
    };
    let weight = text_of(node, "inscription")
        .and_then(|t| t.parse::<i64>().ok())
        .unwrap_or(1);
    let flag = |tag| tool_value(node, PETRI_OBJ, tag).as_deref() == Some("true");
    let dynamic =
        tool_value(node, PETRI_OBJ, "dynamicPriority").and_then(|v| v.parse::<i64>().ok());
    let ours = tool_value(node, OURS, "kind");
    // The weight's parameter: of a dynamic-priority arc it is the factor's, kept in our element.
    let weight_symbol = tool_value(node, OURS, "weightParameter")
        .filter(|v| !v.is_empty())
        .or_else(|| symbol_name(node, "multiplicityParameter"));

    let bends: petri_core::ArcBends = tool_value(node, OURS, "bends")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let color = tool_value(node, OURS, "color").and_then(|v| v.parse().ok());
    let order = (tool_value(node, OURS, "order"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_default();

    match (
        places.get(source),
        transitions.get(target),
        transitions.get(source),
        places.get(target),
    ) {
        (Some(&place), Some(&transition), _, _) => {
            let (kind, weight) = match (ours.as_deref(), dynamic) {
                (Some(kind), _) => (kind.to_owned(), weight),
                (None, Some(w)) if w != 0 => ("dynamic-priority".to_owned(), w),
                (None, _) if flag("hold") => ("hold".to_owned(), weight),
                (None, _) if flag("informational") => ("information".to_owned(), weight),
                (None, _) => ("standard".to_owned(), weight),
            };
            net.add_input(place, transition, weight, &kind);
            if let Some(arc) = net.arcs.last_mut() {
                arc.weight_symbol = weight_symbol;
                arc.bends = bends;
                arc.color = color;
                arc.order = order;
            }
        }
        (_, _, Some(&transition), Some(&place)) => {
            if flag("informational") || dynamic.is_some() || ours.is_some() {
                warnings.push(format!(
                    "Arc {}: an output arc can only be standard; it was read as one.",
                    node.attribute("id").unwrap_or("?")
                ));
            }
            net.add_output(transition, place, weight.max(1));
            if let Some(arc) = net.arcs.last_mut() {
                arc.weight_symbol = weight_symbol;
                arc.bends = bends;
                arc.color = color;
                arc.order = order;
            }
        }
        _ => {
            if places.contains_key(source) == places.contains_key(target) {
                return Err(PnmlError::Invalid(format!(
                    "arc {} does not join a place and a transition",
                    node.attribute("id").unwrap_or("?")
                )));
            }
            warnings.push(format!(
                "Arc {} has an end that is not in the file; it is skipped.",
                node.attribute("id").unwrap_or("?")
            ));
        }
    }
    Ok(())
}

// ---- writing -----------------------------------------------------------------------------------

/// `text` with the five XML special characters escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn kebab_name<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

/// Writes `net` as PNML, readable by PetriObjModelPaint and by [`from_pnml`].
#[must_use]
pub fn to_pnml(net: &Net) -> String {
    // `write!` to a String cannot fail.
    let mut out = String::new();
    let mut line = |indent: usize, text: &str| {
        let _ = writeln!(out, "{:width$}{text}", "", width = indent * 2);
    };
    line(0, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    line(0, &format!(r#"<pnml xmlns="{NAMESPACE}">"#));
    line(1, &format!(r#"<net id="net" type="{PT_NET}">"#));
    line(
        2,
        &format!("<name><text>{}</text></name>", escape(&net.name)),
    );
    let pobj = format!(r#"<toolspecific tool="{PETRI_OBJ}" version="{PETRI_OBJ_VERSION}">"#);
    let ours = format!(r#"<toolspecific tool="{OURS}" version="1">"#);
    // Templates are this program's own: their instances are pages like any other.
    if !net.templates.is_empty()
        && let Ok(json) = serde_json::to_string(&net.templates)
    {
        line(2, &ours);
        line(3, &format!("<templates>{}</templates>", escape(&json)));
        line(2, "</toolspecific>");
    }
    // Which of the three drawings the positions are of.
    if net.view != petri_core::View::Objects {
        line(2, &ours);
        line(3, &format!("<view>{}</view>", net.view.name()));
        line(2, "</toolspecific>");
    }
    if !net.views.is_empty() {
        let views: Vec<&str> = net.views.iter().map(|v| v.name()).collect();
        line(2, &ours);
        line(3, &format!("<views>{}</views>", views.join(" ")));
        line(2, "</toolspecific>");
    }
    // PetriObjModelPaint names parameters at their fields but keeps no values.
    if !net.symbols.is_empty()
        && let Ok(json) = serde_json::to_string(&net.symbols)
    {
        line(2, &ours);
        line(3, &format!("<symbols>{}</symbols>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.crossings.is_empty()
        && let Ok(json) = serde_json::to_string(&net.crossings)
    {
        line(2, &ours);
        line(3, &format!("<crossings>{}</crossings>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.stop_when.is_empty()
        && let Ok(json) = serde_json::to_string(&net.stop_when)
    {
        line(2, &ours);
        line(3, &format!("<stopWhen>{}</stopWhen>", escape(&json)));
        line(2, "</toolspecific>");
    }
    // A page of the nodes outside objects, then one page per object, the page of an object
    // inside the page of the object around it. PetriObjModelPaint numbers objects by `index`,
    // which runs over the pages written.
    let with_objects = !net.objects.is_empty();
    let free = !with_objects
        || net.places.iter().any(|p| p.object.is_none())
        || net.transitions.iter().any(|t| t.object.is_none());
    let pages = Pages {
        net,
        offset: usize::from(free && with_objects),
        pobj: &pobj,
        ours: &ours,
    };
    if free {
        pages.write(None, 0, &mut line);
    }
    let mut written = vec![false; net.objects.len()];
    for o in net.children(None) {
        pages.write_tree(o, &mut written, &mut line);
    }
    // Objects in a cycle of parents have no way to the top: they go there.
    for i in 0..net.objects.len() {
        if !written[i] {
            pages.write_tree(ObjectId(index(i)), &mut written, &mut line);
        }
    }
    line(1, "</net>");
    line(0, "</pnml>");
    out
}

/// Puts the objects in the order of PetriObjModelPaint's page indices, when every page has a
/// different one: with nested pages, the document's order is not the objects' order.
fn order_objects(net: &mut Net, order: &[Option<usize>]) {
    let Some(keys) = order.iter().copied().collect::<Option<Vec<usize>>>() else {
        return;
    };
    let mut sorted: Vec<usize> = (0..keys.len()).collect();
    sorted.sort_by_key(|&i| keys[i]);
    if sorted.windows(2).any(|w| keys[w[0]] == keys[w[1]]) {
        return;
    }
    // `sorted[new] = old`; `place[old] = new`.
    let mut place = vec![0; sorted.len()];
    for (new, &old) in sorted.iter().enumerate() {
        place[old] = new;
    }
    let map = |o: &mut Option<ObjectId>| {
        if let Some(id) = o {
            id.0 = index(place[id.0 as usize]);
        }
    };
    let mut objects: Vec<_> = sorted.iter().map(|&old| net.objects[old].clone()).collect();
    objects.iter_mut().for_each(|o| map(&mut o.parent));
    net.objects = objects;
    net.places.iter_mut().for_each(|p| map(&mut p.object));
    net.transitions.iter_mut().for_each(|t| map(&mut t.object));
}

/// What writing the pages of a net needs.
struct Pages<'a> {
    net: &'a Net,
    /// Index of the first object's page: 1 after a page of free nodes.
    offset: usize,
    pobj: &'a str,
    ours: &'a str,
}

impl Pages<'_> {
    /// Writes the page of `object` with the pages of the objects inside it.
    fn write_tree(
        &self,
        object: ObjectId,
        written: &mut [bool],
        line: &mut dyn FnMut(usize, &str),
    ) {
        let i = object.0 as usize;
        if std::mem::replace(&mut written[i], true) {
            return;
        }
        let mut inner = |indent: usize, text: &str| line(indent, text);
        self.open(Some(object), i + self.offset, &mut inner);
        for child in self.net.children(Some(object)) {
            let mut deeper = |indent: usize, text: &str| inner(indent + 1, text);
            self.write_tree(child, written, &mut deeper);
        }
        inner(2, "</page>");
    }

    /// Writes a whole page of no nested pages: that of the nodes outside objects.
    fn write(&self, page: Option<ObjectId>, number: usize, line: &mut dyn FnMut(usize, &str)) {
        self.open(page, number, line);
        line(2, "</page>");
    }

    /// Opens the page of `page`, number `number`, and writes its own nodes.
    fn open(&self, page: Option<ObjectId>, number: usize, line: &mut dyn FnMut(usize, &str)) {
        let net = self.net;
        line(2, &format!(r#"<page id="object{number}">"#));
        if !net.objects.is_empty() {
            let (name, priority, model, visible) = match page {
                Some(o) => {
                    let object = &net.objects[o.0 as usize];
                    (
                        object.name.as_str(),
                        object.priority,
                        // The template goes into our own element: a modelId may name a
                        // model PetriObjModelPaint looks for.
                        None,
                        !object.collapsed,
                    )
                }
                None => ("Free elements", 0, Some("free"), true),
            };
            line(3, &format!("<name><text>{}</text></name>", escape(name)));
            line(3, self.pobj);
            let model = model
                .map(|m| format!(r#" modelId="{}""#, escape(m)))
                .unwrap_or_default();
            line(
                4,
                &format!(
                    r#"<petriObject contentVisible="{visible}" index="{number}"{model} name="{}" priority="{priority}"/>"#,
                    escape(name)
                ),
            );
            line(3, "</toolspecific>");
            if let Some(object) = page.map(|o| &net.objects[o.0 as usize])
                && (object.template.is_some()
                    || object.count != 1
                    || object.role.is_some()
                    || object.folded_offset.is_some()
                    || object.folded_size.is_some())
            {
                line(3, self.ours);
                if let Some(template) = &object.template {
                    line(4, &format!("<template>{}</template>", escape(template)));
                }
                if object.count != 1 {
                    line(4, &format!("<count>{}</count>", object.count));
                }
                if !object.values.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.values)
                {
                    line(4, &format!("<values>{}</values>", escape(&json)));
                }
                if !object.copies.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.copies)
                {
                    line(4, &format!("<copies>{}</copies>", escape(&json)));
                }
                if !object.copy_symbols.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.copy_symbols)
                {
                    line(4, &format!("<copySymbols>{}</copySymbols>", escape(&json)));
                }
                if object.rotation != 0.0 {
                    line(4, &format!("<rotation>{}</rotation>", object.rotation));
                }
                if let Some([x, y]) = object.folded_offset {
                    line(4, &format!("<foldedOffset>[{x},{y}]</foldedOffset>"));
                }
                if let Some([w, h]) = object.folded_size {
                    line(4, &format!("<foldedSize>[{w},{h}]</foldedSize>"));
                }
                // Which object of its instance's template it comes from.
                if let Some(role) = object.role {
                    line(4, &format!("<role>{role}</role>"));
                }
                line(3, "</toolspecific>");
            }
        }
        write_page(net, page, line, self.pobj, self.ours);
    }
}

/// Writes the places, transitions and arcs of one page: the nodes of object `page`, or those
/// outside objects. Arcs go with their transitions.
fn write_page(
    net: &Net,
    page: Option<ObjectId>,
    line: &mut dyn FnMut(usize, &str),
    pobj: &str,
    ours: &str,
) {
    let position = |p: [f32; 2]| {
        format!(
            r#"<graphics><position x="{}" y="{}"/></graphics>"#,
            p[0].round(),
            p[1].round()
        )
    };

    for (i, place) in net.places.iter().enumerate() {
        if place.object != page {
            continue;
        }
        if let Some(target) = place.reference {
            line(
                3,
                &format!(r#"<referencePlace id="p{i}" ref="p{}">"#, target.0),
            );
            line(
                4,
                &format!(
                    "<name><text>{}</text></name>",
                    escape(net.place_name(PlaceId(u32::try_from(i).unwrap_or(u32::MAX))))
                ),
            );
            line(4, pobj);
            line(5, "<referenceRole>fusion</referenceRole>");
            line(4, "</toolspecific>");
            place_extras(place, line, ours);
            line(4, &position(place.position));
            line(3, "</referencePlace>");
            continue;
        }
        line(3, &format!(r#"<place id="p{i}">"#));
        line(
            4,
            &format!("<name><text>{}</text></name>", escape(&place.name)),
        );
        if place.initial_tokens > 0 {
            line(
                4,
                &format!(
                    "<initialMarking><text>{}</text></initialMarking>",
                    place.initial_tokens
                ),
            );
        }
        if let Some(name) = &place.tokens_symbol {
            line(4, pobj);
            line(
                5,
                &format!(
                    "<initialMarkingParameter>{}</initialMarkingParameter>",
                    escape(name)
                ),
            );
            line(4, "</toolspecific>");
        }
        place_extras(place, line, ours);
        line(4, &position(place.position));
        line(3, "</place>");
    }

    for (i, t) in net.transitions.iter().enumerate() {
        if t.object != page {
            continue;
        }
        line(3, &format!(r#"<transition id="t{i}">"#));
        line(4, &format!("<name><text>{}</text></name>", escape(&t.name)));
        // Laws PetriObjModelPaint lacks are written there as a constant of their mean, and in
        // full in our element.
        let (mean, deviation, law) = match t.delay {
            Delay::Constant { value } => (value, 0.0, None),
            Delay::Uniform { mean, spread } => (mean, spread, Some("unif")),
            Delay::Exponential { mean } => (mean, 0.0, Some("exp")),
            Delay::Normal { mean, deviation } => (mean, deviation, Some("norm")),
            Delay::Erlang { .. } | Delay::Empirical { .. } => (t.delay.mean(), 0.0, None),
        };
        let full_law = matches!(t.delay, Delay::Erlang { .. } | Delay::Empirical { .. })
            .then(|| serde_json::to_string(&t.delay).ok())
            .flatten()
            .map(|json| format!("<delay>{}</delay>", escape(&json)));
        line(4, pobj);
        line(5, &format!("<timeDelay>{mean:?}</timeDelay>"));
        line(5, &format!("<delayMeanValue>{mean:?}</delayMeanValue>"));
        if deviation != 0.0 {
            line(
                5,
                &format!("<standardDeviation>{deviation:?}</standardDeviation>"),
            );
        }
        if t.priority != 0 {
            line(5, &format!("<priority>{}</priority>", t.priority));
        }
        if let Some(law) = law {
            line(5, &format!("<distribution>{law}</distribution>"));
        }
        #[allow(clippy::float_cmp)]
        if t.probability != 1.0 {
            line(
                5,
                &format!("<probability>{:?}</probability>", t.probability),
            );
        }
        for (tag, name) in [
            ("timeDelayParameter", &t.symbols.delay),
            ("priorityParameter", &t.symbols.priority),
            ("probabilityParameter", &t.symbols.probability),
        ] {
            if let Some(name) = name {
                line(5, &format!("<{tag}>{}</{tag}>", escape(name)));
            }
        }
        line(4, "</toolspecific>");
        let extras = [
            (t.label != LabelPosition::Auto)
                .then(|| format!("<label>{}</label>", kebab_name(&t.label))),
            (t.orientation != Orientation::Vertical)
                .then(|| format!("<orientation>{}</orientation>", kebab_name(&t.orientation))),
            t.channels.map(|c| format!("<channels>{c}</channels>")),
            t.role.map(|r| format!("<role>{r}</role>")),
            layouts_extra(&t.layouts),
            t.symbols
                .channels
                .as_ref()
                .map(|n| format!("<channelsParameter>{}</channelsParameter>", escape(n))),
            full_law,
        ];
        if extras.iter().any(Option::is_some) {
            line(4, ours);
            for extra in extras.into_iter().flatten() {
                line(5, &extra);
            }
            line(4, "</toolspecific>");
        }
        line(4, &position(t.position));
        line(3, "</transition>");
    }

    for (i, arc) in net.arcs.iter().enumerate() {
        // An arc goes with its transition.
        if net
            .transitions
            .get(arc.transition.0 as usize)
            .map(|t| t.object)
            != Some(page)
        {
            continue;
        }
        let (p, t) = (
            format!("p{}", arc.place.0),
            format!("t{}", arc.transition.0),
        );
        let (source, target) = match arc.direction {
            Direction::Input => (p, t),
            Direction::Output => (t, p),
        };
        line(
            3,
            &format!(r#"<arc id="a{i}" source="{source}" target="{target}">"#),
        );
        // PetriObjModelPaint keeps the dynamic-priority factor apart from the inscription.
        let dynamic = arc.direction == Direction::Input && arc.kind == "dynamic-priority";
        let inscription = if dynamic { 1 } else { arc.weight };
        line(
            4,
            &format!("<inscription><text>{inscription}</text></inscription>"),
        );
        let mut paint: Vec<String> = Vec::new();
        let mut own: Vec<String> = Vec::new();
        if arc.direction == Direction::Input {
            match arc.kind.as_str() {
                "standard" => {}
                "information" => paint.push("<informational>true</informational>".into()),
                "hold" => {
                    paint.push("<informational>true</informational>".into());
                    paint.push("<hold>true</hold>".into());
                }
                "dynamic-priority" => {
                    paint.push("<informational>true</informational>".into());
                    paint.push(format!("<dynamicPriority>{}</dynamicPriority>", arc.weight));
                }
                other => own.push(format!("<kind>{}</kind>", escape(other))),
            }
        }
        if let Some(name) = &arc.weight_symbol {
            if dynamic {
                own.push(format!(
                    "<weightParameter>{}</weightParameter>",
                    escape(name)
                ));
            } else {
                paint.push(format!(
                    "<multiplicityParameter>{}</multiplicityParameter>",
                    escape(name)
                ));
            }
        }
        if !arc.bends.is_empty()
            && let Ok(json) = serde_json::to_string(&arc.bends)
        {
            own.push(format!("<bends>{}</bends>", escape(&json)));
        }
        if let Some(color) = arc.color {
            own.push(format!("<color>{color}</color>"));
        }
        if arc.order != 0 {
            own.push(format!("<order>{}</order>", arc.order));
        }
        for (header, lines) in [(pobj, paint), (ours, own)] {
            if !lines.is_empty() {
                line(4, header);
                for l in &lines {
                    line(5, l);
                }
                line(4, "</toolspecific>");
            }
        }
        line(3, "</arc>");
    }
}

/// Where a node is drawn in the views not shown, as this program's own element.
fn layouts_extra(layouts: &petri_core::Layouts) -> Option<String> {
    if layouts.is_empty() {
        return None;
    }
    serde_json::to_string(layouts)
        .ok()
        .map(|json| format!("<layouts>{}</layouts>", escape(&json)))
}

fn layouts_of(node: Node<'_, '_>) -> petri_core::Layouts {
    tool_value(node, OURS, "layouts")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

/// The `toolspecific` of this program for a place: label position and role.
fn place_extras(place: &petri_core::Place, line: &mut dyn FnMut(usize, &str), ours: &str) {
    let extras = [
        (place.label != LabelPosition::Auto)
            .then(|| format!("<label>{}</label>", kebab_name(&place.label))),
        place.role.map(|r| format!("<role>{r}</role>")),
        layouts_extra(&place.layouts),
        // Places in it by their number, as in the ids `p…` of this file.
        (place.reference.is_some() && !place.line.is_empty())
            .then(|| serde_json::to_string(&place.line).ok())
            .flatten()
            .map(|v| format!("<link>{}</link>", escape(&v))),
        (place.reference.is_some() && !place.copy_references.is_empty())
            .then(|| serde_json::to_string(&place.copy_references).ok())
            .flatten()
            .map(|v| format!("<copyReferences>{}</copyReferences>", escape(&v))),
        place.shared.then(|| "<shared>true</shared>".to_owned()),
    ];
    if extras.iter().any(Option::is_some) {
        line(4, ours);
        for extra in extras.into_iter().flatten() {
            line(5, &extra);
        }
        line(4, "</toolspecific>");
    }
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

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use petri_core::ArcKindRegistry;

    use super::*;

    /// A trimmed file as PetriObjModelPaint writes it.
    const PETRI_OBJ_FILE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<pnml xmlns="http://www.pnml.org/version-2009/grammar/pnml">
  <net id="cw" type="http://www.pnml.org/version-2009/grammar/ptnet">
    <name><text>cw &amp; co</text></name>
    <page id="object0">
      <place id="p-ready"><name><text>Ready</text></name>
        <initialMarking><text>1</text></initialMarking>
        <graphics><position x="-540" y="-40"/></graphics></place>
      <place id="p-store"><name><text>Storage</text></name>
        <graphics><position x="-370" y="-42"/></graphics></place>
      <transition id="t-recv"><name><text>Receive</text></name>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <timeDelay>9.0</timeDelay><delayMeanValue>9.0</delayMeanValue>
          <standardDeviation>5.0</standardDeviation><priority>2</priority>
          <distribution>unif</distribution>
        </toolspecific>
        <graphics><position x="-455" y="-41"/></graphics></transition>
      <arc id="a1" source="p-ready" target="t-recv"><inscription><text>1</text></inscription></arc>
      <arc id="a2" source="t-recv" target="p-store"><inscription><text>3</text></inscription></arc>
    </page>
    <page id="object1">
      <referencePlace id="p-ref" ref="p-store"><name><text>Storage</text></name></referencePlace>
      <transition id="t-serve"><name><text>Serve</text></name>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <timeDelay>2.0</timeDelay><delayMeanValue>2.0</delayMeanValue>
          <distribution>exp</distribution>
        </toolspecific></transition>
      <arc id="a3" source="p-ref" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational><hold>true</hold>
        </toolspecific></arc>
      <arc id="a4" source="p-ready" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational><dynamicPriority>-1</dynamicPriority>
        </toolspecific></arc>
      <arc id="a5" source="p-store" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational>
        </toolspecific></arc>
    </page>
  </net>
</pnml>"#;

    #[test]
    fn reads_a_petri_obj_model_paint_file() {
        let Imported { net, warnings } = from_pnml(PETRI_OBJ_FILE).unwrap();
        assert_eq!(net.name, "cw & co");
        // Two pages, so two objects; the reference place is a place of its own.
        assert_eq!(net.objects.len(), 2);
        assert_eq!(net.places.len(), 3);
        assert_eq!(net.places[2].reference, Some(PlaceId(1)));
        assert_eq!(net.places[2].object, Some(ObjectId(1)));
        assert_eq!(net.place_name(PlaceId(2)), "Storage");
        assert_eq!(net.transitions[1].object, Some(ObjectId(1)));
        assert_eq!(net.places[0].initial_tokens, 1);
        assert_eq!(net.places[0].position, [-540.0, -40.0]);
        let receive = &net.transitions[0];
        assert_eq!(receive.priority, 2);
        assert_eq!(
            receive.delay,
            Delay::Uniform {
                mean: 9.0,
                spread: 5.0
            }
        );
        assert_eq!(net.transitions[1].delay, Delay::Exponential { mean: 2.0 });

        let kinds: Vec<(&str, i64)> = net
            .arcs
            .iter()
            .map(|a| (a.kind.as_str(), a.weight))
            .collect();
        assert_eq!(
            kinds,
            [
                ("standard", 1),
                ("standard", 3),
                ("hold", 1),
                ("dynamic-priority", -1),
                ("information", 1)
            ]
        );
        // The hold arc starts at the reference place, which shares the storage's tokens.
        assert_eq!(net.arcs[2].place, PlaceId(2));
        assert_eq!(net.resolve(net.arcs[2].place), PlaceId(1));
        assert!(warnings.is_empty(), "{warnings:?}");
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn round_trip_keeps_the_net() {
        let mut net = Net::new("a <net> & \"quotes\"");
        let p = net.add_place("P1", 4);
        let q = net.add_place("P2", 0);
        let t = net.add_transition("T", -3);
        net.add_input(p, t, 2, "standard");
        net.add_input(q, t, 1, "inhibitor");
        net.add_input(q, t, -2, "dynamic-priority");
        net.add_input(p, t, 1, "hold");
        net.add_input(p, t, 1, "information");
        net.add_output(t, q, 5);
        net.places[0].position = [10.0, -20.0];
        net.places[1].label = LabelPosition::NorthEast;
        let tr = &mut net.transitions[0];
        tr.delay = Delay::Exponential { mean: 0.75 };
        tr.orientation = Orientation::Horizontal;
        tr.channels = Some(2);
        tr.label = LabelPosition::West;

        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net, net);
    }

    #[test]
    fn the_normal_law_is_petri_obj_model_paints_norm() {
        let text = r#"<pnml><net id="n"><transition id="t"><name><text>T</text></name>
            <toolspecific tool="PetriObjModel" version="2.8.1">
            <delayMeanValue>5.0</delayMeanValue><standardDeviation>1.5</standardDeviation>
            <distribution>norm</distribution>
            </toolspecific></transition></net></pnml>"#;
        let imported = from_pnml(text).unwrap();
        let normal = Delay::Normal {
            mean: 5.0,
            deviation: 1.5,
        };
        assert_eq!(imported.net.transitions[0].delay, normal);
        assert!(imported.warnings.is_empty());
        let written = to_pnml(&imported.net);
        assert!(
            written.contains("<distribution>norm</distribution>"),
            "{written}"
        );
        assert!(!written.contains("<delay>"), "{written}");
    }

    #[test]
    fn laws_petri_obj_model_paint_lacks_are_kept_in_our_element() {
        let mut net = Net::new("laws");
        net.add_transition("Erlang", 0);
        net.add_transition("Table", 0);
        net.transitions[0].delay = Delay::Erlang {
            mean: 6.0,
            shape: 3,
        };
        net.transitions[1].delay = Delay::Empirical {
            points: vec![[1.0, 0.0], [2.0, 0.25], [4.0, 1.0]],
        };
        let written = to_pnml(&net);
        // PetriObjModelPaint reads a constant of the mean.
        assert!(
            written.contains("<delayMeanValue>6.0</delayMeanValue>"),
            "{written}"
        );
        let back = from_pnml(&written).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net, net);
    }

    #[test]
    fn nested_objects_are_pages_inside_pages_numbered_as_petri_obj_model_paint_wants() {
        let mut net = Net::new("Bank");
        let cashier = net.add_object("Cashier", 1);
        let bank = net.add_object("Bank", 0);
        let hall = net.add_object("Hall", 3);
        net.objects[cashier.0 as usize].parent = Some(hall);
        net.objects[hall.0 as usize].parent = Some(bank);
        let queue = net.add_place("Queue", 2);
        net.places[queue.0 as usize].object = Some(hall);
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(cashier);
        let reference = net.add_place("Queue", 0);
        net.places[reference.0 as usize].reference = Some(queue);
        net.places[reference.0 as usize].object = Some(cashier);
        net.add_input(reference, serve, 1, "standard");
        let free = net.add_place("Outside", 0);

        let text = to_pnml(&net);
        // Bank's page holds Hall's, which holds Cashier's; the free page is index 0.
        let doc = roxmltree::Document::parse(&text).unwrap();
        let page_of = |name: &str| {
            doc.descendants()
                .find(|n| n.has_tag_name("petriObject") && n.attribute("name") == Some(name))
                .and_then(|n| n.ancestors().find(|a| a.has_tag_name("page")))
                .unwrap()
        };
        let parent_page = |name: &str| {
            page_of(name)
                .ancestors()
                .skip(1)
                .find(|a| a.has_tag_name("page"))
                .map(|p| p.attribute("id").unwrap().to_owned())
        };
        assert_eq!(parent_page("Cashier"), Some("object3".to_owned()));
        assert_eq!(parent_page("Hall"), Some("object2".to_owned()));
        assert_eq!(parent_page("Bank"), None);
        let mut indices: Vec<String> = doc
            .descendants()
            .filter(|n| n.has_tag_name("petriObject"))
            .map(|n| n.attribute("index").unwrap().to_owned())
            .collect();
        indices.sort();
        assert_eq!(indices, ["0", "1", "2", "3"]);

        let back = from_pnml(&text).unwrap().net;
        assert_eq!(back.objects.len(), 3);
        assert_eq!(back.objects[0].name, "Cashier");
        assert_eq!(back.objects[0].parent, Some(ObjectId(2)));
        assert_eq!(back.objects[2].parent, Some(ObjectId(1)));
        assert_eq!(back.objects[1].parent, None);
        assert_eq!(back.objects[2].priority, 3);
        assert_eq!(back.object_path(ObjectId(0)), "Bank.Hall.Cashier");
        let place = |name: &str, reference: bool| {
            let i = (0..back.places.len())
                .find(|&i| {
                    let p = PlaceId(u32::try_from(i).unwrap());
                    back.place_name(p) == name && back.places[i].reference.is_some() == reference
                })
                .unwrap();
            &back.places[i]
        };
        assert_eq!(place("Queue", false).object, Some(ObjectId(2)));
        assert_eq!(place("Queue", true).object, Some(ObjectId(0)));
        assert_eq!(place("Outside", false).object, None);
        assert_eq!(back.transitions[0].object, Some(ObjectId(0)));
        let _ = free;
    }

    #[test]
    fn round_trip_keeps_objects_and_references() {
        let mut net = Net::new("objects");
        let source = net.add_object("Source & Co", 2);
        let sink = net.add_object("Sink", 0);
        net.objects[sink.0 as usize].collapsed = true;
        let free = net.add_place("Free", 1);
        let queue = net.add_place("Queue", 3);
        net.places[queue.0 as usize].object = Some(source);
        // No name of its own: it is called Queue.
        let reference = net.add_place("", 0);
        net.places[reference.0 as usize].object = Some(sink);
        net.places[reference.0 as usize].reference = Some(queue);
        net.places[reference.0 as usize].label = LabelPosition::South;
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(sink);
        net.add_input(reference, serve, 1, "standard");
        net.add_output(serve, free, 1);

        let text = to_pnml(&net);
        assert!(text.contains("<referencePlace"), "{text}");
        let back = from_pnml(&text).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        // Objects keep their ids; places may come back in another order (page by page), so
        // compare them without their ids.
        assert_eq!(back.net.objects, net.objects);
        let summary = |n: &Net| {
            let mut places: Vec<_> = n
                .places
                .iter()
                .map(|p| {
                    (
                        p.name.clone(),
                        p.object,
                        p.reference.map(|r| n.places[r.0 as usize].name.clone()),
                        p.initial_tokens,
                        p.label,
                    )
                })
                .collect();
            places.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
            places
        };
        assert_eq!(summary(&back.net), summary(&net));
        let arc = &back.net.arcs[0];
        assert_eq!(back.net.place_name(arc.place), "Queue");
        assert!(back.net.places[arc.place.0 as usize].reference.is_some());
    }

    #[test]
    fn a_reference_keeps_a_name_of_its_own() {
        let mut net = Net::new("names");
        let target = net.add_place("Position 1", 0);
        let object = net.add_object("Generator", 0);
        let income = net.add_place("Income", 0);
        net.places[income.0 as usize].object = Some(object);
        net.places[income.0 as usize].reference = Some(target);
        let same = net.add_place("", 0);
        net.places[same.0 as usize].object = Some(object);
        net.places[same.0 as usize].reference = Some(target);
        let text = to_pnml(&net);
        assert!(text.contains("<text>Income</text>"), "{text}");
        let back = from_pnml(&text).unwrap().net;
        let mut names: Vec<(String, String)> = (0..back.places.len())
            .map(|i| PlaceId(u32::try_from(i).unwrap()))
            .filter(|&p| back.places[p.0 as usize].reference.is_some())
            .map(|p| {
                (
                    back.places[p.0 as usize].name.clone(),
                    back.place_name(p).to_owned(),
                )
            })
            .collect();
        names.sort();
        // The second is written with the name of its place, and read back without one of its own.
        assert_eq!(
            names,
            [
                (String::new(), "Position 1".to_owned()),
                ("Income".to_owned(), "Income".to_owned())
            ]
        );
    }

    #[test]
    fn probabilities_and_parameters_of_petri_obj_model_paint_are_read() {
        let text = r#"<pnml><net id="n"><name><text>n</text></name>
            <place id="p"><name><text>queue</text></name>
              <initialMarking><text>2</text></initialMarking>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <initialMarkingParameter>N</initialMarkingParameter>
              </toolspecific></place>
            <transition id="a"><name><text>A</text></name>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <timeDelay>3.0</timeDelay><distribution>exp</distribution>
                <probability>0.3</probability>
                <timeDelayParameter>mean</timeDelayParameter>
                <probabilityParameter>share</probabilityParameter>
              </toolspecific></transition>
            <transition id="b"><name><text>B</text></name></transition>
            <arc id="x" source="p" target="a"><inscription><text>1</text></inscription>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <multiplicityParameter>N</multiplicityParameter>
              </toolspecific></arc>
            </net></pnml>"#;
        let imported = from_pnml(text).unwrap();
        let net = &imported.net;
        assert_eq!(net.places[0].tokens_symbol.as_deref(), Some("N"));
        let a = &net.transitions[0];
        assert!((a.probability - 0.3).abs() < 1e-12);
        assert_eq!(a.symbols.delay.as_deref(), Some("mean"));
        assert_eq!(a.symbols.probability.as_deref(), Some("share"));
        assert!((net.transitions[1].probability - 1.0).abs() < 1e-12);
        assert_eq!(net.arcs[0].weight_symbol.as_deref(), Some("N"));
        // PetriObjModelPaint keeps no values: they start at the fields' own.
        let value = |name: &str| net.symbol(name).unwrap().value;
        assert!((value("N") - 2.0).abs() < 1e-12);
        assert!((value("mean") - 3.0).abs() < 1e-12);
        assert!((value("share") - 0.3).abs() < 1e-12);
        assert_eq!(imported.warnings.len(), 3, "{:?}", imported.warnings);
    }

    /// The places of an object come after the free ones in the file: the condition follows them.
    #[test]
    fn round_trip_keeps_the_condition_to_wind_to() {
        use petri_core::{Condition, Group, Quantity, Sign, Test};
        let mut net = Net::new("n");
        let o = net.add_object("Server", 0);
        let done = net.add_place("done", 0);
        net.places[done.0 as usize].object = Some(o);
        net.add_place("free", 0);
        let t = net.add_transition("serve", 0);
        net.transitions[t.0 as usize].object = Some(o);
        net.add_transition("other", 0);
        let test = |what, sign, value| Condition::Test(Test { what, sign, value });
        net.stop_when = Group {
            any: false,
            of: vec![
                test(Quantity::Tokens(done), Sign::AtLeast, 3.0),
                Condition::Group(Group {
                    any: true,
                    of: vec![
                        test(Quantity::Time, Sign::More, 10.5),
                        test(Quantity::Ended(t), Sign::Equal, 2.0),
                        test(Quantity::Unset, Sign::Less, 1.0),
                    ],
                }),
            ],
        };
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert_eq!(back.warnings, Vec::<String>::new());
        let mut seen = Vec::new();
        back.net.stop_when.each(&mut |test| {
            seen.push(match test.what {
                Quantity::Tokens(p) => back.net.places[p.0 as usize].name.clone(),
                Quantity::Ended(t) => back.net.transitions[t.0 as usize].name.clone(),
                other => format!("{other:?} {} {}", test.sign.symbol(), test.value),
            });
        });
        assert_eq!(seen, ["done", "Time > 10.5", "serve", "Unset < 1"]);
        assert_ne!(
            back.net.places[0].name, "done",
            "the file has another order"
        );
    }

    #[test]
    fn round_trip_keeps_probabilities_and_parameters() {
        let mut net = Net::new("n");
        let p = net.add_place("queue", 2);
        let t = net.add_transition("serve", 0);
        let u = net.add_transition("other", 0);
        net.add_input(p, t, 2, "standard");
        net.add_input(p, u, -1, "dynamic-priority");
        net.add_output(t, p, 1);
        net.symbols = vec![
            Symbol {
                name: "N".into(),
                value: 2.0,
            },
            Symbol {
                name: "c".into(),
                value: 3.0,
            },
            Symbol {
                name: "f".into(),
                value: -1.0,
            },
        ];
        net.places[p.0 as usize].tokens_symbol = Some("N".into());
        let serve = &mut net.transitions[t.0 as usize];
        serve.probability = 0.75;
        serve.channels = Some(3);
        serve.symbols.channels = Some("c".into());
        serve.symbols.priority = Some("N".into());
        net.arcs[0].weight_symbol = Some("N".into());
        net.arcs[1].weight_symbol = Some("f".into());
        net.arcs[2].weight_symbol = Some("N".into());

        let text = to_pnml(&net);
        assert!(text.contains("<multiplicityParameter>N</multiplicityParameter>"));
        assert!(text.contains("<probability>0.75</probability>"));
        let back = from_pnml(&text).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net, net);
    }

    #[test]
    fn errors_are_reported() {
        assert!(matches!(from_pnml("<pnml"), Err(PnmlError::Xml(_))));
        assert!(matches!(from_pnml("<other/>"), Err(PnmlError::Invalid(_))));
        let two_places = r#"<pnml><net id="n"><place id="a"/><place id="b"/>
            <arc id="x" source="a" target="b"/></net></pnml>"#;
        assert!(matches!(from_pnml(two_places), Err(PnmlError::Invalid(_))));
    }

    #[test]
    fn an_unsupported_distribution_becomes_a_constant_with_a_warning() {
        let text = r#"<pnml><net id="n"><transition id="t"><name><text>T</text></name>
            <toolspecific tool="PetriObjModel" version="2.8.1">
            <delayMeanValue>4.0</delayMeanValue><distribution>gamma</distribution>
            </toolspecific></transition></net></pnml>"#;
        let imported = from_pnml(text).unwrap();
        assert_eq!(
            imported.net.transitions[0].delay,
            Delay::Constant { value: 4.0 }
        );
        assert_eq!(imported.warnings.len(), 1);
    }

    #[test]
    fn templates_and_roles_survive_and_shared_models_become_templates() {
        let mut net = Net::new("bank");
        for name in ["Cashier 1", "Cashier 2"] {
            let o = net.add_object(name, 0);
            net.objects[o.0 as usize].template = Some("Cashier".into());
            let p = net.add_place("Done", 0);
            net.places[p.0 as usize].object = Some(o);
            net.places[p.0 as usize].role = Some(4);
            let t = net.add_transition("Serve", 0);
            net.transitions[t.0 as usize].object = Some(o);
            net.transitions[t.0 as usize].role = Some(7);
            net.add_output(t, p, 1);
        }
        // A turned instance stays turned; the three views keep their layouts.
        net.objects[1].rotation = 72.5;
        net.objects[0].folded_offset = Some([20.0, -40.0]);
        net.objects[0].folded_size = Some([400.0, 80.0]);
        net.objects[0].count = 200;
        net.places[0].layouts.net = Some([100.0, 60.0]);
        net.places[0].layouts.net_label = Some(LabelPosition::SouthWest);
        net.transitions[1].layouts.objects = Some([-20.0, 0.0]);
        net.view = petri_core::View::Folded;
        net.views = vec![petri_core::View::Objects, petri_core::View::Folded];
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert_eq!(back.net, net);

        // PetriObjModelPaint: two pages from one model, without roles.
        let text = r#"<pnml><net id="n">
            <page id="a"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="One" modelId="m1" priority="0"/></toolspecific>
              <place id="a1"/><transition id="a2"/></page>
            <page id="b"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="Two" modelId="m1" priority="0"/></toolspecific>
              <place id="b1"/><transition id="b2"/></page>
            <page id="c"><toolspecific tool="PetriObjModel" version="2.8.1">
              <petriObject name="Three" modelId="m2" priority="0"/></toolspecific></page>
            </net></pnml>"#;
        let net = from_pnml(text).unwrap().net;
        let templates: Vec<_> = net.objects.iter().map(|o| o.template.as_deref()).collect();
        assert_eq!(templates, [Some("m1"), Some("m1"), None]);
        assert!(net.places.iter().all(|p| p.role == Some(0)));
        assert!(net.transitions.iter().all(|t| t.role == Some(0)));
    }

    #[test]
    fn templates_and_parameter_values_survive() {
        use petri_core::{Parameter, ParameterTarget, ParameterValue, Template};
        let mut net = Net::new("templates");
        let mut pattern = Net::new("Cashier");
        let t = pattern.add_transition("Serve", 0);
        pattern.transitions[t.0 as usize].role = Some(0);
        net.templates.push(Template {
            name: "Cashier".into(),
            net: pattern,
            inputs: Vec::new(),
            parameters: vec![Parameter {
                name: "Serve delay".into(),
                target: ParameterTarget::Delay { transition: 0 },
                objects: Vec::new(),
            }],
        });
        let o = net.add_object("Cashier 1", 2);
        net.objects[o.0 as usize].template = Some("Cashier".into());
        net.objects[o.0 as usize].values.insert(
            "Serve delay".into(),
            ParameterValue::Delay(Delay::Exponential { mean: 4.0 }),
        );
        let t = net.add_transition("Serve", 0);
        net.transitions[t.0 as usize].object = Some(o);
        net.transitions[t.0 as usize].role = Some(0);
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net.templates, net.templates);
        assert_eq!(back.net.objects, net.objects);
    }

    #[test]
    fn a_template_of_objects_and_the_objects_in_its_instances_survive() {
        use petri_core::Template;
        let mut net = Net::new("bank");
        // A hall template holding a cashier, an instance of another template.
        let mut pattern = Net::new("Hall");
        let cashier = pattern.add_object("Cashier", 1);
        pattern.objects[cashier.0 as usize].role = Some(0);
        pattern.objects[cashier.0 as usize].template = Some("Cashier".into());
        let serve = pattern.add_transition("Serve", 0);
        pattern.transitions[serve.0 as usize].object = Some(cashier);
        pattern.transitions[serve.0 as usize].role = Some(0);
        net.templates.push(Template {
            name: "Hall".into(),
            net: pattern,
            ..Template::default()
        });
        let hall = net.add_object("Hall 1", 0);
        net.objects[hall.0 as usize].template = Some("Hall".into());
        let inner = net.add_object("Cashier", 1);
        let o = &mut net.objects[inner.0 as usize];
        o.parent = Some(hall);
        o.role = Some(0);
        o.template = Some("Cashier".into());
        let t = net.add_transition("Serve", 0);
        net.transitions[t.0 as usize].object = Some(inner);
        net.transitions[t.0 as usize].role = Some(0);
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net.templates, net.templates);
        assert_eq!(back.net.objects, net.objects);
        assert_eq!(back.net.transitions, net.transitions);
    }

    #[test]
    fn the_line_of_a_link_survives_whatever_order_the_places_come_in() {
        use petri_core::{PortSpot, Side};
        let mut net = Net::new("links");
        let first = net.add_place("", 0);
        let second = net.add_place("", 0);
        let store = net.add_place("Store", 1);
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            let o = net.add_object(*name, 0);
            net.places[i].object = Some(o);
        }
        for r in [first, second] {
            net.places[r.0 as usize].reference = Some(store);
        }
        assert_eq!(net.draw_link(first, second), Some(first));
        let line = &mut net.places[first.0 as usize].line;
        line.folded.bends = vec![[10.0, 20.0]];
        line.folded.from = Some(PortSpot {
            side: Side::Top,
            along: -30.0,
        });
        line.color = Some(petri_core::Rgb([16, 160, 255]));
        let back = from_pnml(&to_pnml(&net)).unwrap().net;
        let i = (back.places.iter())
            .position(|p| p.line.to.is_some())
            .unwrap();
        let end = back.link_end(PlaceId(index(i))).unwrap();
        assert_eq!(back.places[end.0 as usize].object, Some(ObjectId(1)));
        assert_eq!(back.places[i].line.folded, net.places[0].line.folded);
        assert_eq!(back.places[i].line.color, net.places[0].line.color);
    }

    #[test]
    fn the_bends_of_arcs_both_ways_survive() {
        let mut net = Net::new("bends");
        let p = net.add_place("P", 1);
        let t = net.add_transition("T", 0);
        net.add_input(p, t, 1, "standard");
        net.add_output(t, p, 1);
        net.arcs[0].bends.objects = vec![[-20.0, 40.5], [10.0, 0.0]];
        net.arcs[1].bends.net = Some(vec![[0.0, -60.0]]);
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net.arcs, net.arcs);
    }

    #[test]
    fn what_the_copies_have_of_their_own_survives() {
        let mut net = Net::new("copies");
        let [a, b] = ["A", "B"].map(|n| net.add_place(n, 0));
        let o = net.add_object("Port", 0);
        let r = net.add_place("", 0);
        let out = &mut net.places[r.0 as usize];
        (out.object, out.reference) = (Some(o), Some(b));
        out.copy_references = vec![None, Some(a), None, Some(b)];
        net.places[a.0 as usize].shared = true;
        let object = &mut net.objects[o.0 as usize];
        object.count = 4;
        let value = |n| petri_core::ParameterValue::Number(n);
        object.copies = vec![
            [("p".to_owned(), value(1))].into(),
            std::collections::BTreeMap::new(),
            [("p".to_owned(), value(3))].into(),
        ];
        object.copy_symbols = vec![
            std::collections::BTreeMap::new(),
            [("p".to_owned(), "t2".to_owned())].into(),
        ];
        object.template = Some("Port".to_owned());
        let back = from_pnml(&to_pnml(&net)).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.net.objects[0].copies, net.objects[0].copies);
        assert!(back.net.places[0].shared && !back.net.places[1].shared);
        assert_eq!(
            back.net.objects[0].copy_symbols,
            net.objects[0].copy_symbols
        );
        assert_eq!(
            back.net.places[2].copy_references,
            net.places[2].copy_references
        );
    }

    #[test]
    fn the_styles_of_single_crossings_survive() {
        let mut net = Net::new("crossings");
        // Places in objects are written after the others: their ids change on the way.
        let object = net.add_object("O", 0);
        let (p, q) = (net.add_place("P", 1), net.add_place("Q", 0));
        let t = net.add_transition("T", 0);
        net.add_input(p, t, 1, "standard");
        net.add_output(t, q, 1);
        net.places[p.0 as usize].object = Some(object);
        let lines = [
            petri_core::LineId::from(&net.arcs[0]),
            petri_core::LineId::from(&net.arcs[1]),
        ];
        net.set_crossing(lines, 1, Some(petri_core::CrossingStyle::Plain));
        net.set_crossing_size(lines, 1, Some(12.5));
        let back = from_pnml(&to_pnml(&net)).unwrap().net;
        let mut lines = [
            petri_core::LineId::from(&back.arcs[0]),
            petri_core::LineId::from(&back.arcs[1]),
        ];
        lines.sort_unstable();
        assert_eq!(back.crossings.len(), 1);
        assert_eq!(
            back.crossing(lines, 1),
            Some(petri_core::CrossingStyle::Plain)
        );
        assert_eq!(back.crossing_size(lines, 1), Some(12.5));
        assert_eq!(back.crossing(lines, 0), None);
    }

    #[test]
    fn the_colours_of_arcs_survive() {
        let mut net = Net::new("colours");
        let p = net.add_place("P", 1);
        let t = net.add_transition("T", 0);
        net.add_input(p, t, 1, "inhibitor");
        net.add_output(t, p, 1);
        net.arcs[0].color = Some(petri_core::Rgb([255, 0, 16]));
        net.arcs[1].order = -2;
        let text = to_pnml(&net);
        assert!(text.contains("<color>#ff0010</color>"));
        assert_eq!(from_pnml(&text).unwrap().net.arcs, net.arcs);
        // A colour that is none is left out.
        let back = from_pnml(&text.replace("#ff0010", "reddish")).unwrap();
        assert_eq!(back.net.arcs[0].color, None);
        assert_eq!(back.net.arcs[0].kind, "inhibitor");
    }
}
