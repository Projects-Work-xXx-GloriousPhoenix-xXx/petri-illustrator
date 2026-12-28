//! Inputs and parameters of a template.

use super::super::batch::{Batch, Item};
use super::super::fields::{required, text};
use crate::diagram::Node;
use petri_core::{Net, ParameterTarget, Template};
use serde_json::Value;

/// The index of the template an operation names.
pub(super) fn template_index(net: &Net, op: &Value) -> Result<usize, String> {
    let name = required(op, "template")?;
    (net.templates.iter())
        .position(|t| t.name == name)
        .ok_or_else(|| format!("the net has no template `{name}`"))
}

/// The name an operation gives a template, if it is free.
pub(super) fn new_template_name(net: &Net, op: &Value) -> Result<String, String> {
    let name = required(op, "name")?.trim();
    if name.is_empty() || net.template(name).is_some() {
        return Err(format!("the name `{name}` is empty or taken"));
    }
    Ok(name.to_owned())
}

/// Chooses inputs and parameters of the template whose net is `net`.
pub(super) fn set_role(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    template: &mut Template,
    kind: &str,
) -> Result<(), String> {
    template.net = net.clone();
    crate::templates::tidy_template(template);
    *net = template.net.clone();
    let on = op
        .get(if kind == "set_input" { "input" } else { "on" })
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if kind == "set_input" {
        let p = batch.place(net, required(op, "place")?)?;
        if net.places[p].object.is_some() {
            return Err(format!(
                "p{p} is in an object: inputs are the template's own places"
            ));
        }
        let role = net.places[p].role.ok_or("the place has no role")?;
        if on && !template.inputs.contains(&role) {
            template.inputs.push(role);
        } else if !on {
            template.inputs.retain(|&r| r != role);
        }
    } else {
        let item = batch.item(net, required(op, "item")?)?;
        let field = required(op, "field")?;
        let role_t = |i: usize| net.transitions[i].role.ok_or("no role");
        let target = match (item, field) {
            (Item::Transition(i), "delay") => ParameterTarget::Delay {
                transition: role_t(i)?,
            },
            (Item::Transition(i), "priority") => ParameterTarget::Priority {
                transition: role_t(i)?,
            },
            (Item::Transition(i), "channels") => ParameterTarget::Channels {
                transition: role_t(i)?,
            },
            (Item::Transition(i), "probability") => ParameterTarget::Probability {
                transition: role_t(i)?,
            },
            (Item::Place(i), "tokens") => ParameterTarget::Tokens {
                place: net.places[i].role.ok_or("no role")?,
            },
            (Item::Arc(i), "weight") => {
                let a = &net.arcs[i];
                ParameterTarget::Weight {
                    place: net.places[a.place.0 as usize].role.ok_or("no role")?,
                    transition: role_t(a.transition.0 as usize)?,
                    direction: a.direction,
                }
            }
            _ => {
                return Err(format!(
                    "no parameter `{field}` for {}: delay, priority, channels of a \
                             transition; tokens of a place; weight of an arc",
                    item.id()
                ));
            }
        };
        // A node of an object in the template: the value reaches that object and every
        // other instance of its template there.
        let home = match item {
            Item::Arc(i) => Node::Transition(net.arcs[i].transition).object(net),
            other => other.node().and_then(|n| n.object(net)),
        };
        let objects = match home {
            Some(o) => {
                let kin = crate::templates::kin(net, o);
                if kin.is_empty() {
                    return Err(format!("{} is in an object without a role", item.id()));
                }
                kin
            }
            None => Vec::new(),
        };
        crate::templates::set_parameter(template, target, &objects, on);
        if on
            && let Some(name) = text(op, "name")
            && let Some(k) = crate::templates::parameter_for(template, target, &objects)
        {
            name.clone_into(&mut template.parameters[k].name);
        }
    }
    template.net = net.clone();

    Ok(())
}
