//! One page: the nodes of the net or of an object.

use super::super::OURS;
use super::super::read::{Node, tool_value};
use super::{escape, kebab_name};
use petri_core::{Delay, Direction, LabelPosition, Net, ObjectId, Orientation, PlaceId};

/// Writes the places, transitions and arcs of one page: the nodes of object `page`, or those
/// outside objects. Arcs go with their transitions.
pub(super) fn write_page(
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
            t.color.outline.map(|c| format!("<color>{c}</color>")),
            t.color.fill.map(|c| format!("<fill>{c}</fill>")),
            t.channels.map(|c| format!("<channels>{c}</channels>")),
            t.role.map(|r| format!("<role>{r}</role>")),
            layouts_extra(&t.layouts),
            t.symbols
                .channels
                .as_ref()
                .map(|n| format!("<channelsParameter>{}</channelsParameter>", escape(n))),
            full_law,
            json_extra("perUnit", t.per_unit.is_some(), &t.per_unit),
            t.symbols
                .per_unit
                .as_ref()
                .map(|n| format!("<perUnitParameter>{}</perUnitParameter>", escape(n))),
            json_extra("byColour", !t.by_colour.is_empty(), &t.by_colour),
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
        let dynamic = arc.direction == Direction::Input && arc.kind == "dynamic-priority"
            // With tokens of single colours only the factor is 0, which there means none.
            && arc.weight != 0;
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
                "dynamic-priority" if dynamic => {
                    paint.push("<informational>true</informational>".into());
                    paint.push(format!("<dynamicPriority>{}</dynamicPriority>", arc.weight));
                }
                other => own.push(format!("<kind>{}</kind>", escape(other))),
            }
        } else if arc.kind != "standard" {
            own.push(format!("<kind>{}</kind>", escape(&arc.kind)));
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
        own.extend(json_extra("number", arc.number.is_some(), &arc.number));
        own.extend(json_extra("colours", !arc.colours.is_empty(), &arc.colours));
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

/// An element of this program's own with a value as JSON, if there is something to write.
fn json_extra<T: serde::Serialize>(tag: &str, any: bool, value: &T) -> Option<String> {
    let json = any.then(|| serde_json::to_string(value).ok()).flatten()?;
    Some(format!("<{tag}>{}</{tag}>", escape(&json)))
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

pub(in crate::pnml) fn layouts_of(node: Node<'_, '_>) -> petri_core::Layouts {
    tool_value(node, OURS, "layouts")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

/// The `toolspecific` of this program for a place: label position and role.
fn place_extras(place: &petri_core::Place, line: &mut dyn FnMut(usize, &str), ours: &str) {
    let extras = [
        (place.label != LabelPosition::Auto)
            .then(|| format!("<label>{}</label>", kebab_name(&place.label))),
        (place.color.outline).map(|c| format!("<color>{c}</color>")),
        (place.color.fill).map(|c| format!("<fill>{c}</fill>")),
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
        (place.reference.is_some() && place.next_copy)
            .then(|| "<nextCopy>true</nextCopy>".to_owned()),
        json_extra(
            "numbers",
            place.reference.is_none() && place.numbers.is_some(),
            &place.numbers,
        ),
        json_extra("coloured", !place.coloured.is_empty(), &place.coloured),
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
