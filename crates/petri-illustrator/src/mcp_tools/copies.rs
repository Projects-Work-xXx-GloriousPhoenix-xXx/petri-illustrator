//! Values and links of the copies of an object.

use super::fields::parameter_value;
use super::index;
use crate::diagram;
use crate::diagram::Node;
use petri_core::{Net, ObjectId};
use serde_json::Value;

/// Gives the copies of object `i` values of their own, as given in a list; those of the first
/// are the object's.
pub(super) fn set_copies(
    net: &mut Net,
    whole: &Net,
    i: usize,
    copies: &Value,
) -> Result<(), String> {
    let o = ObjectId(index(i));
    let list = copies
        .as_array()
        .ok_or("`copies` is a list, an object of values for each copy")?;
    if list.is_empty() {
        net.objects[i].copies.clear();
        net.objects[i].copy_symbols.clear();
        return Ok(());
    }
    let object = &net.objects[i];
    let name = object.template.as_deref().ok_or_else(|| {
        format!("o{i} is not a template instance: its copies have no parameters to differ in")
    })?;
    if list.len() > object.count as usize {
        return Err(format!(
            "`copies` has {} entries, but o{i} has a count of {}",
            list.len(),
            object.count
        ));
    }
    let template = (whole.template(name).or_else(|| net.template(name)))
        .ok_or_else(|| format!("template `{name}` is missing"))?
        .clone();
    // A template's own net has neither the templates nor the model parameters at hand.
    let number = |symbol: &str| {
        (whole.symbol(symbol).or_else(|| net.symbol(symbol)))
            .map(|s| s.value)
            .ok_or_else(|| format!("no model parameter `{symbol}`"))
    };
    let mut given = Vec::new();
    for (k, copy) in list.iter().enumerate() {
        let values = match copy {
            Value::Null => continue,
            Value::Object(values) => values,
            _ => return Err("`copies` holds an object of values for each copy".to_owned()),
        };
        for (key, v) in values.iter().filter(|(_, v)| !v.is_null()) {
            let parameter = (template.parameters.iter())
                .find(|p| p.name == *key)
                .ok_or_else(|| format!("`{}` has no parameter `{key}`", template.name))?;
            let usual = (net.objects[i].values.get(key).cloned())
                .or_else(|| crate::templates::template_value(&template, parameter));
            let (value, symbol) = if let Some(symbol) = v.as_str() {
                let usual = usual.ok_or_else(|| format!("parameter `{key}` sets nothing"))?;
                let n = number(symbol)?;
                let value = usual.with_number(n).ok_or_else(|| {
                    format!("parameter `{key}`: the value {n} of `{symbol}` does not fit")
                })?;
                (value, Some(symbol.to_owned()))
            } else {
                let value = parameter_value(parameter.target, v, usual.as_ref())
                    .map_err(|e| format!("parameter `{key}`: {e}"))?;
                (value, None)
            };
            given.push((k, key.clone(), value, symbol));
        }
    }
    net.objects[i].copies.clear();
    net.objects[i].copy_symbols.clear();
    for (k, key, value, symbol) in given {
        crate::copies_ui::set_value(net, o, &key, k, value);
        crate::copies_ui::set_symbol(net, o, &key, k, symbol);
    }
    Ok(())
}

/// Makes reference place `reference` stand for the places `own` in the copies of its object.
pub(super) fn link_copies(
    net: &mut Net,
    reference: usize,
    own: &[Option<usize>],
) -> Result<(), String> {
    let p = diagram::place_id(reference);
    if own.is_empty() {
        net.places[reference].copy_references.clear();
        return Ok(());
    }
    let object = net
        .counted_around(net.places[reference].object)
        .ok_or_else(|| format!("p{reference} is in no object with a count above 1"))?;
    let count = net.objects[object.0 as usize].count as usize;
    if own.len() > count {
        return Err(format!(
            "`places` has {} entries, but o{} has a count of {count}",
            own.len(),
            object.0
        ));
    }
    if !crate::templates::may_unlink(net, p) {
        return Err(format!(
            "the link of p{reference} is made in its template: change the template"
        ));
    }
    let own = (own.iter())
        .map(|to| {
            let Some(to) = to.map(|to| net.resolve(diagram::place_id(to))) else {
                return Ok(None);
            };
            if (Node::Place(to).object(net)).is_some_and(|o| net.within(o, object)) {
                return Err(format!(
                    "p{} is in the object itself: its copies are linked to places outside",
                    to.0
                ));
            }
            Ok(Some(to))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if net.next_copy_of(p).is_some() {
        // In a ring each entry leads its copy out of it.
        net.places[reference].copy_references = vec![None; count];
        for (k, to) in own.into_iter().enumerate() {
            net.places[reference].copy_references[k] = to;
        }
        return Ok(());
    }
    // The first copy is the object itself, whose link is that of the reference.
    let usual = net.resolve(p);
    let first = own.first().copied().flatten().unwrap_or(usual);
    let rest = own.iter().enumerate().skip(1);
    let rest: Vec<_> = rest.map(|(k, to)| (k, to.unwrap_or(usual))).collect();
    net.places[reference].copy_references = vec![None];
    if first != usual {
        diagram::connect_reference(net, p, first);
    }
    for (k, to) in rest {
        crate::copies_ui::set_target(net, p, k, to);
    }
    Ok(())
}
