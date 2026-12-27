//! Templates by the tools: placed, made, kept in the library.

use super::batch::Batch;
use super::edit::PLAIN_NET;
use super::fields::{at, count, required, text};
use super::operations::apply;
use super::reading::{node_id, qualified, unconnected_input};
use super::{index, revision};
use crate::app::App;
use crate::diagram;
use crate::diagram::Node;
use crate::library::{Arrivals, Choice};
use crate::mcp::Output;
use eframe::egui;
use petri_core::{Net, ObjectId, View};
use serde_json::{Value, json};
use std::path::Path;

impl App {
    pub(super) fn tool_insert(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let name = required(args, "template")?;
        let mut document = self.document();
        if !document.has_view(View::Objects) {
            return Err(PLAIN_NET.to_owned());
        }
        if document.template(name).is_none() {
            let stored = self
                .library
                .iter()
                .find(|t| t.name == name)
                .cloned()
                .ok_or_else(|| format!("no template `{name}` in the net or the library"))?;
            // The templates it is made of come along, where the net lacks them.
            for inner in crate::templates::inner_templates(&self.library, name) {
                if document.template(&inner).is_none()
                    && let Some(t) = self.library.iter().find(|t| t.name == inner)
                {
                    let mut t = t.clone();
                    crate::templates::bring_colours(&mut document, &mut t);
                    document.templates.push(t);
                }
            }
            let mut stored = stored;
            crate::templates::bring_colours(&mut document, &mut stored);
            document.templates.push(stored);
        }
        let index = document
            .templates
            .iter()
            .position(|t| t.name == name)
            .ok_or("the template is missing")?;
        if let Some(into) = text(args, "into") {
            return self.insert_into(document, index, into, args);
        }
        let object = crate::templates::place_instance(&mut document, index, at(args)?)
            .ok_or("the instance could not be placed")?;
        let o = object.0 as usize;
        if let Some(new_name) = text(args, "name") {
            new_name.clone_into(&mut document.objects[o].name);
        }
        if let Some(n) = count(args)? {
            document.objects[o].count = n;
        }
        if let Some(degrees) = args.get("rotation").and_then(Value::as_f64) {
            #[allow(clippy::cast_possible_truncation)]
            crate::templates::rotate(&mut document, object, degrees as f32);
        }
        if let Some(values) = args.get("values") {
            let mut batch = Batch::new(&document, false);
            let op = json!({ "op": "update", "item": format!("o{o}"), "values": values });
            let whole = document.clone();
            apply(&mut document, &mut batch, &op, &self.registry, None, &whole)?;
            crate::templates::derive_all(&mut document);
        }
        document
            .validate(&self.registry)
            .map_err(|e| e.to_string())?;
        self.replace_document(document);
        let document = self.document();
        let members: Vec<Value> = diagram::members(&document, object)
            .into_iter()
            .map(|n| json!({ "id": node_id(n), "name": qualified(&document, n) }))
            .collect();
        let inputs: Vec<String> = diagram::members(&document, object)
            .into_iter()
            .filter_map(|n| match n {
                Node::Place(p) if unconnected_input(&document, p.0 as usize) => Some(node_id(n)),
                _ => None,
            })
            .collect();
        Ok(Output::Json(json!({
            "object": format!("o{o}"),
            "name": document.objects[o].name,
            "members": members,
            "unconnected_inputs": inputs,
            "inputs_note": "connect each input to a place outside the object with edit_model link {reference: <input>, place: <place>}",
            "revision": revision(&document),
        })))
    }

    /// Places an instance of template `index` in the net of template `into`.
    fn insert_into(
        &mut self,
        mut document: Net,
        index: usize,
        into: &str,
        args: &Value,
    ) -> Result<Output, String> {
        let name = document.templates[index].name.clone();
        let outer = document
            .templates
            .iter()
            .position(|t| t.name == into)
            .ok_or_else(|| format!("the net has no template `{into}`"))?;
        if crate::templates::depends_on(&document, &name, into) {
            return Err(format!(
                "{name} cannot go into {into}: a template would lie inside itself"
            ));
        }
        let before = document.clone();
        let mut net = std::mem::take(&mut document.templates[outer].net);
        net.templates = document.templates.clone();
        let placed = crate::templates::place_instance(&mut net, index, at(args)?);
        net.templates.clear();
        let object = placed.ok_or("the instance could not be placed")?;
        if let Some(new_name) = text(args, "name") {
            new_name.clone_into(&mut net.objects[object.0 as usize].name);
        }
        if let Some(n) = count(args)? {
            net.objects[object.0 as usize].count = n;
        }
        let object_name = net.objects[object.0 as usize].name.clone();
        let template = &mut document.templates[outer];
        template.net = net;
        crate::templates::tidy_template(template);
        crate::templates::derive_all(&mut document);
        crate::views::make_room(&mut document, &before);
        document
            .validate(&self.registry)
            .map_err(|e| e.to_string())?;
        self.replace_document(document);
        Ok(Output::Json(json!({
            "template": into,
            "object": object_name,
            "note": "Instances of the template now hold it too. See it with get_model template.",
        })))
    }

    pub(super) fn tool_make_template(&mut self, args: &Value) -> Result<Output, String> {
        self.check_revision(args)?;
        let mut document = self.document();
        let batch = Batch::new(&document, false);
        let o = batch.object(&document, required(args, "object")?)?;
        if document.objects[o].template.is_some() {
            return Err(format!("o{o} is an instance already"));
        }
        let nodes = crate::diagram::object_nodes(&document, ObjectId(index(o)));
        let problems = crate::diagram::unfinished(&document, &self.registry, &nodes);
        if !problems.is_empty() {
            return Err(format!(
                "o{o} is not a finished Petri object: {}. Every transition needs an input arc \
                 that consumes tokens and an output arc; every place needs an arc",
                problems.join("; ")
            ));
        }
        let (index, carried) = crate::templates::from_object(&mut document, ObjectId(index(o)))
            .ok_or("the object could not become a template")?;
        if let Some(name) = text(args, "name") {
            crate::templates::rename_template(&mut document, index, name);
        }
        crate::templates::derive_all(&mut document);
        let template = document.templates[index].clone();
        self.replace_document(document);
        if args
            .get("library")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            self.keep_in_library(&template.name);
        }
        Ok(Output::Json(json!({
            "template": template.name,
            "dropped_arcs": carried.dropped_arcs,
            "revision": revision(&self.document()),
        })))
    }

    pub(super) fn tool_library(
        &mut self,
        ctx: &egui::Context,
        args: &Value,
    ) -> Result<Output, String> {
        let (keep, remove) = (text(args, "keep"), text(args, "remove"));
        let (import, export) = (text(args, "import"), text(args, "export"));
        if [keep, remove, import, export].iter().all(Option::is_none) {
            return Err("one of `keep`, `remove`, `import`, `export` is required".to_owned());
        }
        if [import, export]
            .iter()
            .flatten()
            .any(|p| !Path::new(p).is_absolute())
        {
            return Err("`import` and `export` must be absolute paths".to_owned());
        }
        if let Some(name) = remove
            && !self.library.iter().any(|t| t.name == name)
        {
            return Err(format!("the library has no template `{name}`"));
        }
        if let Some(name) = keep {
            let document = self.document();
            let template = (document.template(name))
                .ok_or_else(|| format!("the net has no template `{name}`"))?;
            if let Some(problem) = crate::templates_ui::unfinished(&self.registry, template) {
                return Err(format!("`{name}` is not finished: {problem}"));
            }
            self.keep_in_library(name);
        }
        if let Some(name) = remove {
            self.library.retain(|t| t.name != name);
        }
        if let Some(path) = import {
            let templates = self.read_library(Path::new(path))?;
            let mut arrivals = Arrivals::new(&self.library, templates);
            match text(args, "clashes") {
                Some("replace") => arrivals.choose(Choice::Replace),
                Some("keep-both") => arrivals.choose(Choice::KeepBoth),
                Some("skip") => arrivals.choose(Choice::Skip),
                _ if arrivals.clashes.is_empty() => {}
                _ => {
                    let names: Vec<&str> = arrivals.clashes.iter().map(|c| c.0.as_str()).collect();
                    return Err(format!(
                        "the library has other templates named {}: ask the user, then say in \
                         `clashes` what to do with the new ones",
                        names.join(", ")
                    ));
                }
            }
            arrivals.settle(&mut self.library);
        }
        if let Some(path) = export {
            self.export_library(ctx, None, Path::new(path))?;
        }
        let names: Vec<&str> = self.library.iter().map(|t| t.name.as_str()).collect();
        Ok(Output::Json(json!({ "library": names })))
    }
}
