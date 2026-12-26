//! Coloured tokens in the code.

use super::writer::listed;
use petri_core::{Arc, Net, PlaceId, Transition, TransitionId};

/// The line that gives transition `t`, called `name`, what it has of its own for colours.
pub(super) fn of_transition(t: &Transition, name: &str) -> String {
    if t.by_colour.is_empty() {
        return String::new();
    }
    let own: Vec<String> = (t.by_colour.iter())
        .map(|(colour, own)| {
            let delay = own.delay.as_ref().map(|delay| {
                // As written in the source, but for the list of points.
                format!("Delay::{delay:?}").replace("points: [", "points: vec![")
            });
            format!(
                "({colour:?}.into(), ColourValues {{ delay: {}, priority: {} }})",
                delay.map_or("None".to_owned(), |d| format!("Some({d})")),
                own.priority
                    .map_or("None".to_owned(), |p| format!("Some({p})")),
            )
        })
        .collect();
    let open = format!("    net[{name}].by_colour = [");
    listed(&open, &own, "].into();", "    ", 100) + "\n"
}

/// A map by the names of colours: `[("red".into(), 2)].into()`.
pub(super) fn by_name<T: std::fmt::Display>(of: &std::collections::BTreeMap<String, T>) -> String {
    let items: Vec<String> = (of.iter())
        .map(|(name, n)| format!("({name:?}.into(), {n})"))
        .collect();
    format!("[{}].into()", items.join(", "))
}

/// The lines that give the net the colours of tokens it lacks: those that the nodes are about, or
/// `all`.
pub(super) fn list(
    net: &Net,
    places: &[PlaceId],
    transitions: &[TransitionId],
    arcs: &[&Arc],
    all: bool,
) -> String {
    let used = |name: &str| {
        all || (places.iter()).any(|&p| net[p].coloured.contains_key(name))
            || (transitions.iter()).any(|&t| net[t].by_colour.contains_key(name))
            || arcs.iter().any(|a| a.colours.of.contains_key(name))
    };
    let items: Vec<String> = (net.colours.iter().filter(|c| used(&c.name)))
        .map(|c| format!("({:?}, {:?})", c.name, c.color.0))
        .collect();
    if items.is_empty() {
        return String::new();
    }
    let list = listed("    for (name, color) in [", &items, "] {", "    ", 100);
    format!(
        "{list}
        if net.colour(name).is_none() {{
            let name = name.to_owned();
            net.colours.push(TokenColour {{ name, color: Rgb(color) }});
        }}
    }}\n\n"
    )
}
