//! Tokens with numbers in the code.

use petri_core::{Arc, NumberSource, Place, PlaceId, TakenFirst, Transition};

/// The line that gives the tokens of a place, called `name`, their numbers.
pub(super) fn of_place(place: &Place, name: &str) -> String {
    let Some(numbers) = &place.numbers else {
        return String::new();
    };
    let first = match numbers.first {
        TakenFirst::Arrival => "Arrival",
        TakenFirst::Smallest => "Smallest",
        TakenFirst::Largest => "Largest",
    };
    format!(
        "    net[{name}].numbers = Some(Numbers {{\n        first: TakenFirst::{first},\n        \
         initial: vec!{:?},\n    }});\n",
        numbers.initial
    )
}

/// The line that makes the delay of a transition, called `name`, go by a number; `factor` as it is
/// written there.
pub(super) fn of_transition(
    t: &Transition,
    name: &str,
    factor: &str,
    places: &dyn Fn(PlaceId) -> Option<String>,
) -> String {
    let Some(per_unit) = &t.per_unit else {
        return String::new();
    };
    let of = (per_unit.of.and_then(places)).map_or("None".to_owned(), |p| format!("Some({p})"));
    let factor = if factor == "factor" {
        factor.to_owned()
    } else {
        format!("factor: {factor}")
    };
    format!("    net[{name}].per_unit = Some(PerUnit {{ {factor}, of: {of} }});\n")
}

/// The line that says where the number of the tokens is from, for the arc made last.
pub(super) fn of_arc(arc: &Arc, places: &dyn Fn(PlaceId) -> Option<String>) -> String {
    let source = match &arc.number {
        Some(NumberSource::Of(p)) => places(*p).map(|p| format!("Of({p})")),
        Some(NumberSource::Law(law)) => {
            // As written in the source, but for the list of points.
            let law = format!("{law:?}").replace("points: [", "points: vec![");
            Some(format!("Law(Delay::{law})"))
        }
        None => None,
    };
    source.map_or(String::new(), |source| {
        format!("        arc.number = Some(NumberSource::{source});\n")
    })
}
