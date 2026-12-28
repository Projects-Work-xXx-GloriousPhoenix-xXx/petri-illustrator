//! The columns of the table, and their values as a list.

use crate::diagram::Node;
use crate::{diagram, templates};
use petri_core::{Net, ObjectId, ParameterTarget, ParameterValue, PlaceId};

/// Something the copies may differ in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Column {
    /// A parameter of the object's template.
    Parameter(String),
    /// A reference place: which place it stands for.
    Place(PlaceId),
}

/// What the copies of `o` may differ in: its parameters, then its connected places.
pub(crate) fn columns(net: &Net, o: ObjectId) -> Vec<Column> {
    let parameters = templates::template_of(net, o)
        .filter(|_| !templates::inside_instance(net, o))
        .into_iter()
        .flat_map(|t| {
            // The tokens of a place that is one for all the copies do not differ.
            let one = |p: &&petri_core::Parameter| {
                matches!(p.target, ParameterTarget::Tokens { place }
                    if p.objects.is_empty()
                        && t.net.places.iter().any(|q| q.role == Some(place) && q.shared))
            };
            t.parameters.iter().filter(move |p| !one(p))
        })
        .map(|p| Column::Parameter(p.name.clone()));
    let places = (0..net.places.len())
        .map(diagram::place_id)
        .filter(|&p| {
            let object = net.places[p.0 as usize].object;
            net.places[p.0 as usize].reference.is_some()
                && net.counted_around(object) == Some(o)
                && templates::may_unlink(net, p)
                && (net.next_copy_of(p).is_some()
                    || !(Node::Place(net.resolve(p)).object(net)).is_some_and(|t| net.within(t, o)))
        })
        .map(Column::Place);
    parameters.chain(places).collect()
}

/// Whether the copies of `o` have values of their own in `column`.
pub(crate) fn differs(net: &Net, o: ObjectId, column: &Column) -> bool {
    match column {
        Column::Parameter(name) => {
            (net.objects[o.0 as usize].copies.iter()).any(|c| c.contains_key(name))
        }
        Column::Place(p) => !net.places[p.0 as usize].copy_references.is_empty(),
    }
}

pub(crate) fn title(net: &Net, o: ObjectId, column: &Column) -> String {
    match column {
        Column::Parameter(name) => name.clone(),
        Column::Place(p) => {
            let name = net.place_name(*p);
            match net.places[p.0 as usize].object.filter(|&home| home != o) {
                Some(home) => format!("{}.{name}", net.objects[home.0 as usize].name),
                None => name.to_owned(),
            }
        }
    }
}

/// Gives the copies values of their own in `column`, at first all as the object's, or takes
/// them away.
pub(crate) fn set_differs(net: &mut Net, o: ObjectId, column: &Column, own: bool) {
    let count = net.objects[o.0 as usize].count as usize;
    match column {
        Column::Parameter(name) => {
            if !own {
                let copies = &mut net.objects[o.0 as usize].copies;
                for copy in copies.iter_mut() {
                    copy.remove(name);
                }
                if copies.iter().all(std::collections::BTreeMap::is_empty) {
                    copies.clear();
                }
                for k in 1..net.objects[o.0 as usize].copy_symbols.len() {
                    bind(net, o, name, k, None);
                }
            } else if let Some(value) = value(net, o, name, 0) {
                for k in 1..count {
                    set_value(net, o, name, k, value.clone());
                }
            }
        }
        Column::Place(p) => {
            net.places[p.0 as usize].copy_references =
                if own { vec![None; count] } else { Vec::new() };
        }
    }
}

/// The value of parameter `name` in copy `k` of `o`.
pub(super) fn value(net: &Net, o: ObjectId, name: &str, k: usize) -> Option<ParameterValue> {
    let object = &net.objects[o.0 as usize];
    let own = if k == 0 { None } else { object.copies.get(k) };
    if let Some(value) = (own.and_then(|c| c.get(name))).or_else(|| object.values.get(name)) {
        return Some(value.clone());
    }
    let template = templates::template_of(net, o)?;
    let parameter = template.parameters.iter().find(|p| p.name == name)?;
    templates::template_value(template, parameter)
}

pub(crate) fn set_value(
    net: &mut Net,
    o: ObjectId,
    name: &str,
    k: usize,
    mut value: ParameterValue,
) {
    let target = templates::template_of(net, o)
        .and_then(|t| t.parameters.iter().find(|p| p.name == name))
        .map(|p| p.target);
    if matches!(target, Some(ParameterTarget::Weight { .. })) && value == ParameterValue::Number(0)
    {
        value = ParameterValue::Number(1);
    }
    set_symbol(net, o, name, k, None);
    let object = &mut net.objects[o.0 as usize];
    if k == 0 {
        // The object's own row; its copies keep theirs.
        if let Some(first) = object.copies.first_mut() {
            first.remove(name);
        }
        object.values.insert(name.to_owned(), value);
        return;
    }
    if object.copies.len() <= k {
        object.copies.resize_with(k + 1, Default::default);
    }
    object.copies[k].insert(name.to_owned(), value);
}

/// The model parameter the value of copy `k` is bound to.
pub(super) fn bound<'a>(net: &'a Net, o: ObjectId, name: &str, k: usize) -> Option<&'a String> {
    net.objects[o.0 as usize].copy_symbols.get(k)?.get(name)
}

/// Binds the value of copy `k` to model parameter `symbol`, whose value it takes, or frees it.
/// A model parameter whose value does not fit is passed over.
pub(crate) fn bind(net: &mut Net, o: ObjectId, name: &str, k: usize, symbol: Option<&str>) {
    if let Some(symbol) = symbol {
        let number = net.symbol(symbol).map(|s| s.value);
        let Some(new) = number.and_then(|n| value(net, o, name, k)?.with_number(n)) else {
            return;
        };
        set_value(net, o, name, k, new);
    }
    set_symbol(net, o, name, k, symbol.map(str::to_owned));
}

/// Notes which model parameter the value of copy `k` is bound to.
pub(crate) fn set_symbol(net: &mut Net, o: ObjectId, name: &str, k: usize, symbol: Option<String>) {
    let bound = &mut net.objects[o.0 as usize].copy_symbols;
    if let Some(symbol) = symbol {
        if bound.len() <= k {
            bound.resize_with(k + 1, Default::default);
        }
        bound[k].insert(name.to_owned(), symbol);
    } else if let Some(copy) = bound.get_mut(k) {
        copy.remove(name);
    }
    if bound.iter().all(std::collections::BTreeMap::is_empty) {
        bound.clear();
    }
}

/// The place reference place `p` stands for in copy `k`.
pub(crate) fn target(net: &Net, p: PlaceId, k: usize) -> PlaceId {
    net.resolve_in(p, |_| Some(k))
}

pub(crate) fn set_target(net: &mut Net, p: PlaceId, k: usize, to: PlaceId) {
    let next = net.next_copy_of(p).is_some();
    let place = &mut net.places[p.0 as usize];
    if k == 0 && !next {
        if let Some(first) = place.copy_references.first_mut() {
            *first = None;
        }
        if place.reference != Some(to) {
            place.reference = Some(to);
            place.line = place.line.redrawn(None);
        }
        return;
    }
    if place.copy_references.len() <= k {
        place.copy_references.resize(k + 1, None);
    }
    // In a ring the place of the next copy is no choice of its own.
    place.copy_references[k] = Some(to).filter(|&to| !next || place.reference != Some(to));
}

/// A name without the number at its end, and that number.
pub(super) fn numbered(name: &str) -> (&str, Option<u64>) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem, name[stem.len()..].parse().ok())
}

/// The places numbered like `p` (Output 1, Output 2…) that lie where it does, by number.
pub(super) fn family(net: &Net, p: PlaceId) -> Vec<PlaceId> {
    let first = &net.places[p.0 as usize];
    let (stem, number) = numbered(&first.name);
    if number.is_none() {
        return Vec::new();
    }
    let mut found: Vec<(u64, PlaceId)> = (net.places.iter().enumerate())
        .filter(|(_, q)| q.reference.is_none() && q.object == first.object)
        .filter_map(|(i, q)| {
            let (s, n) = numbered(&q.name);
            (s == stem).then_some((n?, diagram::place_id(i)))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, q)| q).collect()
}

/// Links the copies in turn to the places numbered like that of the first: Output 2, 3, 4, 1
/// from Output 2 on. Returns whether there are any.
pub(crate) fn link_in_turn(net: &mut Net, o: ObjectId, p: PlaceId) -> bool {
    let first = target(net, p, 0);
    let family = family(net, first);
    let Some(at) = family
        .iter()
        .position(|&q| q == first)
        .filter(|_| family.len() > 1)
    else {
        return false;
    };
    for k in 1..net.objects[o.0 as usize].count as usize {
        set_target(net, p, k, family[(at + k) % family.len()]);
    }
    true
}

/// An item of a list of values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Number(f64),
    /// A model parameter to bind the value to.
    Symbol(String),
}

/// The items of a list such as `2 3.5 4`, `2; 3,5; 4`, `2, 3, 4` or `t1, t2, t3`: numbers and
/// model parameters of `net`.
pub(crate) fn parse_list(net: &Net, text: &str) -> Option<Vec<Item>> {
    let text = text.trim();
    let spaced = text.contains(|c: char| c == ';' || c.is_whitespace());
    text.split(|c: char| c == ';' || c.is_whitespace() || (!spaced && c == ','))
        .map(|item| item.trim_matches(','))
        .filter(|item| !item.is_empty())
        .map(|item| {
            if net.symbol(item).is_some() {
                return Some(Item::Symbol(item.to_owned()));
            }
            let number = item.replace(',', ".").parse::<f64>().ok()?;
            number.is_finite().then_some(Item::Number(number))
        })
        .collect()
}

/// Gives the copies the values of a list, one each from the first on; items past the last copy,
/// and copies past the last item, are left.
pub(crate) fn fill(net: &mut Net, o: ObjectId, name: &str, items: &[Item]) {
    let count = net.objects[o.0 as usize].count as usize;
    for (k, item) in items.iter().enumerate().take(count) {
        match item {
            Item::Number(n) => {
                if let Some(new) = value(net, o, name, k).and_then(|v| v.with_number(*n)) {
                    set_value(net, o, name, k, new);
                }
            }
            Item::Symbol(symbol) => bind(net, o, name, k, Some(symbol)),
        }
    }
}
