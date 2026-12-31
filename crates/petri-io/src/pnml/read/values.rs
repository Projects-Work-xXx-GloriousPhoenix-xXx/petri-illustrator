//! Delays, arcs and parameters read from elements.

use super::super::{OURS, PETRI_OBJ, PnmlError};
use super::{Node, text_of, tool_value};
use petri_core::{Delay, Net, PlaceId, Symbol, TransitionId};
use std::collections::HashMap;

/// The name of the PetriObjModelPaint parameter `tag` of a node, if it has one.
pub(super) fn symbol_name(node: Node<'_, '_>, tag: &str) -> Option<String> {
    tool_value(node, PETRI_OBJ, tag)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// PetriObjModelPaint names parameters without values (it asks for them before a run): each
/// one the file names but does not give a value of gets the value its first field has.
pub(super) fn add_missing_symbols(net: &mut Net, warnings: &mut Vec<String>) {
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
    for object in &net.objects {
        if let Some(name) = &object.count_symbol {
            found.push((name.clone(), f64::from(object.count)));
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
pub(super) fn read_delay(node: Node<'_, '_>, name: &str, warnings: &mut Vec<String>) -> Delay {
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

/// The colour an element says in `tag`, if it has one of its own.
fn color_of(node: Node<'_, '_>, tag: &str) -> Option<petri_core::Rgb> {
    tool_value(node, OURS, tag).and_then(|v| v.parse().ok())
}

/// The colours a place or a transition is drawn in.
pub(super) fn node_colors(node: Node<'_, '_>) -> petri_core::NodeColors {
    petri_core::NodeColors {
        outline: color_of(node, "color"),
        fill: color_of(node, "fill"),
    }
}

pub(super) fn read_arc(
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
    let colours: petri_core::ArcColours = tool_value(node, OURS, "colours")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let number = tool_value(node, OURS, "number").and_then(|v| serde_json::from_str(&v).ok());
    let color = color_of(node, "color");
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
                arc.colours = colours;
                arc.bends = bends;
                arc.color = color;
                arc.order = order;
            }
        }
        (_, _, Some(&transition), Some(&place)) => {
            let all = ours.as_deref() == Some(petri_core::All::ID);
            if flag("informational") || dynamic.is_some() || (ours.is_some() && !all) {
                warnings.push(format!(
                    "Arc {}: an output arc can only be standard; it was read as one.",
                    node.attribute("id").unwrap_or("?")
                ));
            }
            // With tokens of single colours there may be no plain ones.
            let least = i64::from(colours.of.is_empty());
            net.add_output(transition, place, weight.max(least));
            if let Some(arc) = net.arcs.last_mut() {
                if all {
                    petri_core::All::ID.clone_into(&mut arc.kind);
                }
                arc.weight_symbol = weight_symbol;
                arc.colours = colours;
                arc.number = number;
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
