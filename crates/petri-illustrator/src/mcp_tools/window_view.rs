//! How the window draws every net, as chosen in its menu *View*: read and changed by a tool.

use super::describe_looks::describe_usual_crossings;
use super::fields::text;
use crate::app::App;
use crate::links::MARK_SIZES;
use crate::mcp::Output;
use petri_core::CrossingStyle;
use serde_json::{Value, json};

/// The style that `field` of `args` names, if it is there.
fn style(args: &Value, field: &str) -> Result<Option<CrossingStyle>, String> {
    if args.get(field).is_none_or(Value::is_null) {
        return Ok(None);
    }
    (text(args, field).and_then(CrossingStyle::from_id))
        .map(Some)
        .ok_or_else(|| format!("`{field}` is hops, dots, circles (hollow dots), crosses or plain"))
}

/// The size of marks in `field` of `args`, if it is there.
fn size(args: &Value, field: &str) -> Result<Option<f32>, String> {
    let Some(value) = args.get(field).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    (serde_json::from_value::<f32>(value.clone()).ok())
        .filter(|s| MARK_SIZES.contains(s))
        .map(Some)
        .ok_or_else(|| format!("`{field}` is a number from 2 to 30"))
}

fn flag(args: &Value, field: &str) -> Result<Option<bool>, String> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("`{field}` is true or false")),
    }
}

impl App {
    /// Changes what is given, all or nothing, and tells how it is then.
    pub(super) fn tool_view(&mut self, args: &Value) -> Result<Output, String> {
        let (arcs, links) = (style(args, "crossings")?, style(args, "link_crossings")?);
        let sizes = [
            size(args, "crossing_size")?,
            size(args, "link_crossing_size")?,
        ];
        let [names, zero, shown] = [
            flag(args, "parameter_names")?,
            flag(args, "zero_parameters")?,
            flag(args, "links")?,
        ];
        self.crossings = arcs.unwrap_or(self.crossings);
        self.link_crossings = links.unwrap_or(self.link_crossings);
        self.crossing_size = sizes[0].unwrap_or(self.crossing_size);
        self.link_crossing_size = sizes[1].unwrap_or(self.link_crossing_size);
        self.parameter_names = names.unwrap_or(self.parameter_names);
        self.show_zero_parameters = zero.unwrap_or(self.show_zero_parameters);
        self.show_links = shown.unwrap_or(self.show_links);
        Ok(Output::Json(json!({
            "crossings": describe_usual_crossings(self.usual_crossings()),
            "parameter_names": self.parameter_names,
            "zero_parameters": self.show_zero_parameters,
            "links": self.show_links,
        })))
    }
}
