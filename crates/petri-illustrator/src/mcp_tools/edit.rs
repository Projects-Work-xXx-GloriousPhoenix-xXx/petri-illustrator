//! `edit_model` and `apply_model`: a batch, all or nothing.

use super::batch::{Batch, unfinished_objects};
use super::fields::text;
use super::operations::apply;
use super::revision;
use crate::app::App;
use crate::mcp::Output;
use petri_core::Net;
use serde_json::{Map, Value, json};

impl App {
    pub(super) fn tool_edit(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let operations = args
            .get("operations")
            .and_then(Value::as_array)
            .ok_or("`operations` (a list) is required")?;
        let mut document = self.document();
        let whole = document.clone();
        let scope = text(args, "template");
        let mut template = match scope {
            Some(name) => Some(
                document
                    .template(name)
                    .cloned()
                    .ok_or_else(|| format!("the net has no template `{name}`"))?,
            ),
            None => None,
        };
        let mut net = template
            .as_ref()
            .map_or_else(|| document.clone(), |t| t.net.clone());
        let mut batch = Batch::new(&net, template.is_some());
        for (k, op) in operations.iter().enumerate() {
            apply(
                &mut net,
                &mut batch,
                op,
                &self.registry,
                template.as_mut(),
                &whole,
            )
            .map_err(|e| {
                format!(
                    "operation {k} ({}) failed: {e}. Nothing was changed.",
                    text(op, "op").unwrap_or("?")
                )
            })?;
        }
        unfinished_objects(&net, &batch, &self.registry)?;
        match (&mut template, scope) {
            (Some(template), Some(name)) => {
                template.net = net;
                crate::templates::tidy_template(template);
                if let Some(slot) = document.templates.iter_mut().find(|t| t.name == name) {
                    *slot = template.clone();
                }
            }
            _ => document = net,
        }
        refuse_objects(&document)?;
        crate::templates::derive_all(&mut document);
        let moved = if scope.is_some() {
            crate::views::make_room(&mut document, &whole)
        } else {
            Vec::new()
        };
        let moved: Vec<String> = moved.iter().map(|o| format!("o{}", o.0)).collect();
        document.validate(&self.registry).map_err(|e| {
            format!("the result would not be a valid net: {e}. Nothing was changed.")
        })?;
        self.replace_document(document);
        let created: Map<String, Value> = batch
            .keys
            .iter()
            .map(|(k, item)| (k.clone(), json!(item.id())))
            .collect();
        let mut result = json!({
            "revision": revision(&self.document()),
            "operations": operations.len(),
            "created": created,
        });
        if !moved.is_empty() {
            result["moved"] = json!(moved);
            result["moved_note"] =
                json!("The instances grew with their template; these objects moved to make room.");
        }
        Ok(Output::Json(result))
    }

    pub(super) fn tool_apply(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let model = args.get("model").ok_or("`model` is required")?;
        let text = match model {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let mut net = petri_io::from_json(&text).map_err(|e| e.to_string())?;
        crate::templates::adopt_linked_copies(&mut net);
        crate::templates::derive_all(&mut net);
        net.validate(&self.registry)
            .map_err(|e| format!("not a valid net: {e}"))?;
        refuse_objects(&net)?;
        let shown = net.view;
        crate::views::settle_views(&mut net);
        if net.has_view(shown) {
            crate::views::show(&mut net, shown);
        }
        self.replace_document(net);
        Ok(Output::Json(
            json!({ "revision": revision(&self.document()) }),
        ))
    }
}

/// Why objects and templates are refused in a document that is only a Petri net.
pub(super) const PLAIN_NET: &str = "this document is a plain Petri net: it can have no Petri objects, \
    references or templates until the objects view is added (edit_model add_view objects; ask the \
    user first)";

fn refuse_objects(document: &Net) -> Result<(), String> {
    if crate::views::objects_unasked(document) {
        return Err(format!("{PLAIN_NET}. Nothing was changed."));
    }
    Ok(())
}
