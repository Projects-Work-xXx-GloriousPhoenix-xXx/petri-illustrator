//! The operations of `edit_model`.

mod nodes;
mod objects;
mod template;
mod update;

use super::batch::{Batch, Item};
use super::fields::{required, text};
use super::index;
use super::looks::{crossing_lines, set_crossing};
use super::pictures::missing_view;
use crate::diagram::Node;
use nodes::{
    add_arc, add_place, add_transition, arrange, move_items, remove_items, set_model_parameter,
};
use objects::{
    add_object, add_reference, detach, duplicate_object, link, merge_objects, set_owner, unlink,
};
use petri_core::View;
use petri_core::{Net, ObjectId, Template};
use serde_json::Value;
use template::{new_template_name, set_role, template_index};
use update::update;

/// Applies one operation of a batch to `net` (the document, or with `template`, a template).
pub(super) fn apply(
    net: &mut Net,
    batch: &mut Batch,
    op: &Value,
    registry: &petri_core::ArcKindRegistry,
    template: Option<&mut Template>,
    whole: &Net,
) -> Result<(), String> {
    let kind = required(op, "op")?;
    if let Some(done) = super::drawn_copies::apply(net, batch, op, kind) {
        return done;
    }
    match kind {
        "add_place" => add_place(net, batch, op, whole)?,
        "add_transition" => add_transition(net, batch, op, whole)?,
        "add_arc" => add_arc(net, batch, op, registry, whole)?,
        "update" => update(net, batch, op, registry, whole)?,
        "move" => move_items(net, batch, op)?,
        "remove" => remove_items(net, batch, op)?,
        "add_object" => add_object(net, batch, op, &known_symbols(net, whole))?,
        "set_owner" => set_owner(net, batch, op)?,
        "crossing" => {
            let lines = crossing_lines(op)?;
            let lines: Result<Vec<_>, _> = lines.iter().map(|l| batch.item(net, l)).collect();
            set_crossing(net, &lines?, op)?;
        }
        "add_reference" => add_reference(net, batch, op)?,
        "show_view" | "add_view" | "remove_view" | "take_layout" => change_view(net, op, kind)?,
        "link" => link(net, batch, op)?,
        "unlink" => unlink(net, batch, op)?,
        "duplicate_object" => duplicate_object(net, batch, op)?,
        "set_stop_condition" if batch.template => {
            return Err("a stop condition is of the net, not of a template".to_owned());
        }
        "set_stop_condition" => {
            let v = op
                .get("condition")
                .ok_or("`condition` is required (null: none)")?;
            net.stop_when = crate::mcp_analysis::stop_condition(v, net, batch)?;
        }
        "set_token_times" if batch.template => {
            return Err("times of tokens are of the net, not of a template".to_owned());
        }
        "set_token_times" => super::token_times::set(net, batch, op)?,
        "rename_model" => {
            required(op, "name")?.clone_into(&mut net.name);
        }
        "add_template" | "rename_template" | "remove_template" if batch.template => {
            return Err(format!(
                "`{kind}` is for the model itself: leave out `template`"
            ));
        }
        "add_template" => {
            let name = new_template_name(net, op)?;
            net.templates.push(Template {
                net: Net::new(name.clone()),
                name,
                ..Template::default()
            });
        }
        "rename_template" => {
            let k = template_index(net, op)?;
            if text(op, "name").map(str::trim) != Some(net.templates[k].name.as_str()) {
                let name = new_template_name(net, op)?;
                crate::templates::rename_template(net, k, &name);
            }
        }
        "remove_template" => {
            let k = template_index(net, op)?;
            crate::templates::remove_template(net, k);
        }
        "merge_objects" => merge_objects(net, batch, op)?,
        "detach" => detach(net, batch, op)?,
        "arrange" => arrange(net, batch, op)?,
        "set_model_parameter" | "remove_model_parameter" if batch.template => {
            return Err(format!(
                "`{kind}` is for the model itself: leave out `template` (a template's fields \
                 may still be bound to the model's parameters)"
            ));
        }
        "set_token_colour" | "remove_token_colour" if batch.template => {
            return Err(format!(
                "`{kind}` is for the model itself: leave out `template` (a template's nets use \
                 the model's colours of tokens)"
            ));
        }
        "set_token_colour" => super::colours::set(net, op)?,
        "remove_token_colour" => super::colours::remove(net, op)?,
        "set_model_parameter" => set_model_parameter(net, op)?,
        "remove_model_parameter" => {
            let name = required(op, "name")?;
            net.remove_symbol(name)
                .ok_or_else(|| format!("no model parameter `{name}`"))?;
        }
        "set_input" | "set_parameter" => {
            let Some(template) = template else {
                return Err(format!("`{kind}` is for a template's net: give `template`"));
            };
            set_role(net, batch, op, template, kind)?;
        }
        other => return Err(format!("unknown operation `{other}`")),
    }
    Ok(())
}

/// Model parameters fields may be bound to: those of the model, and those added in this batch.
fn known_symbols(net: &Net, whole: &Net) -> Vec<String> {
    whole
        .symbols
        .iter()
        .chain(&net.symbols)
        .map(|s| s.name.clone())
        .collect()
}

/// Nodes of instances come from their templates.
fn guard(net: &Net, item: Item) -> Result<(), String> {
    let node = match item {
        Item::Arc(i) => Some(Node::Transition(net.arcs[i].transition)),
        other => other.node(),
    };
    if let Some(node) = node
        && crate::templates::in_instance(net, node)
    {
        let object = node
            .object(net)
            .map(|o| net.objects[o.0 as usize].name.clone());
        return Err(format!(
            "{} belongs to {}, an instance of a template: edit the template instead \
                 (edit_model with `template`)",
            item.id(),
            object.unwrap_or_default()
        ));
    }
    Ok(())
}

/// The object an operation puts its nodes into, which must not be an instance.
fn owner(batch: &Batch, net: &Net, op: &Value) -> Result<Option<ObjectId>, String> {
    match text(op, "object") {
        None => Ok(None),
        Some(name) => {
            let o = batch.object(net, name)?;
            if net.objects[o].template.is_some() {
                return Err(format!(
                    "`{name}` is a template instance: add to the template"
                ));
            }
            Ok(Some(ObjectId(index(o))))
        }
    }
}

/// Shows, adds or removes a view, or takes its layout from another.
fn change_view(net: &mut Net, op: &Value, kind: &str) -> Result<(), String> {
    let name = required(op, "view")?;
    let view = View::named(name)
        .ok_or_else(|| format!("unknown view `{name}`: net, objects or folded"))?;
    match kind {
        "add_view" => {
            if view == View::Folded && !net.has_view(View::Objects) {
                return Err("add the objects view first: the folded view is of its \
                                    objects"
                    .to_owned());
            }
            crate::views::add(net, view);
        }
        "remove_view" => {
            if !crate::views::remove(net, view) {
                return Err(format!(
                    "the {name} view cannot be removed: a document has at least one \
                             view, and one with objects or a folded view has the objects view"
                ));
            }
        }
        _ if !net.has_view(view) => return Err(missing_view(name)),
        "take_layout" => {
            if !crate::view_layouts::take(net, view) {
                return Err(format!(
                    "the {name} view takes its layout from the {} view of a net with \
                             Petri objects, and this net has none",
                    crate::view_layouts::source(view).name()
                ));
            }
        }
        _ => crate::views::show(net, view),
    }

    Ok(())
}
