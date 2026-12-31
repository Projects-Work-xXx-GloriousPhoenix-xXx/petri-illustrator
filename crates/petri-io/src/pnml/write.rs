//! Writing PNML.

mod page;

use super::read::index;
use super::{NAMESPACE, OURS, PETRI_OBJ, PETRI_OBJ_VERSION, PT_NET};
use page::write_page;
use petri_core::{Net, ObjectId};
use std::fmt::Write as _;

pub(in crate::pnml) use page::layouts_of;

/// `text` with the five XML special characters escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn kebab_name<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

/// Writes `net` as PNML, readable by PetriObjModelPaint and by [`from_pnml`](crate::pnml::read::from_pnml).
#[must_use]
pub fn to_pnml(net: &Net) -> String {
    // `write!` to a String cannot fail.
    let mut out = String::new();
    let mut line = |indent: usize, text: &str| {
        let _ = writeln!(out, "{:width$}{text}", "", width = indent * 2);
    };
    line(0, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    line(0, &format!(r#"<pnml xmlns="{NAMESPACE}">"#));
    line(1, &format!(r#"<net id="net" type="{PT_NET}">"#));
    line(
        2,
        &format!("<name><text>{}</text></name>", escape(&net.name)),
    );
    let pobj = format!(r#"<toolspecific tool="{PETRI_OBJ}" version="{PETRI_OBJ_VERSION}">"#);
    let ours = format!(r#"<toolspecific tool="{OURS}" version="1">"#);
    // Templates are this program's own: their instances are pages like any other.
    if !net.templates.is_empty()
        && let Ok(json) = serde_json::to_string(&net.templates)
    {
        line(2, &ours);
        line(3, &format!("<templates>{}</templates>", escape(&json)));
        line(2, "</toolspecific>");
    }
    // Which of the three drawings the positions are of.
    if net.view != petri_core::View::Objects {
        line(2, &ours);
        line(3, &format!("<view>{}</view>", net.view.name()));
        line(2, "</toolspecific>");
    }
    if !net.views.is_empty() {
        let views: Vec<&str> = net.views.iter().map(|v| v.name()).collect();
        line(2, &ours);
        line(3, &format!("<views>{}</views>", views.join(" ")));
        line(2, "</toolspecific>");
    }
    // PetriObjModelPaint names parameters at their fields but keeps no values.
    if !net.symbols.is_empty()
        && let Ok(json) = serde_json::to_string(&net.symbols)
    {
        line(2, &ours);
        line(3, &format!("<symbols>{}</symbols>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.colours.is_empty()
        && let Ok(json) = serde_json::to_string(&net.colours)
    {
        line(2, &ours);
        line(3, &format!("<colours>{}</colours>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.crossings.is_empty()
        && let Ok(json) = serde_json::to_string(&net.crossings)
    {
        line(2, &ours);
        line(3, &format!("<crossings>{}</crossings>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.stop_when.is_empty()
        && let Ok(json) = serde_json::to_string(&net.stop_when)
    {
        line(2, &ours);
        line(3, &format!("<stopWhen>{}</stopWhen>", escape(&json)));
        line(2, "</toolspecific>");
    }
    if !net.token_times.is_empty()
        && let Ok(json) = serde_json::to_string(&net.token_times)
    {
        line(2, &ours);
        line(3, &format!("<tokenTimes>{}</tokenTimes>", escape(&json)));
        line(2, "</toolspecific>");
    }
    // A page of the nodes outside objects, then one page per object, the page of an object
    // inside the page of the object around it. PetriObjModelPaint numbers objects by `index`,
    // which runs over the pages written.
    let with_objects = !net.objects.is_empty();
    let free = !with_objects
        || net.places.iter().any(|p| p.object.is_none())
        || net.transitions.iter().any(|t| t.object.is_none());
    let pages = Pages {
        net,
        offset: usize::from(free && with_objects),
        pobj: &pobj,
        ours: &ours,
    };
    if free {
        pages.write(None, 0, &mut line);
    }
    let mut written = vec![false; net.objects.len()];
    for o in net.children(None) {
        pages.write_tree(o, &mut written, &mut line);
    }
    // Objects in a cycle of parents have no way to the top: they go there.
    for i in 0..net.objects.len() {
        if !written[i] {
            pages.write_tree(ObjectId(index(i)), &mut written, &mut line);
        }
    }
    line(1, "</net>");
    line(0, "</pnml>");
    out
}

/// Puts the objects in the order of PetriObjModelPaint's page indices, when every page has a
/// different one: with nested pages, the document's order is not the objects' order.
pub(super) fn order_objects(net: &mut Net, order: &[Option<usize>]) {
    let Some(keys) = order.iter().copied().collect::<Option<Vec<usize>>>() else {
        return;
    };
    let mut sorted: Vec<usize> = (0..keys.len()).collect();
    sorted.sort_by_key(|&i| keys[i]);
    if sorted.windows(2).any(|w| keys[w[0]] == keys[w[1]]) {
        return;
    }
    // `sorted[new] = old`; `place[old] = new`.
    let mut place = vec![0; sorted.len()];
    for (new, &old) in sorted.iter().enumerate() {
        place[old] = new;
    }
    let map = |o: &mut Option<ObjectId>| {
        if let Some(id) = o {
            id.0 = index(place[id.0 as usize]);
        }
    };
    let mut objects: Vec<_> = sorted.iter().map(|&old| net.objects[old].clone()).collect();
    objects.iter_mut().for_each(|o| map(&mut o.parent));
    net.objects = objects;
    net.places.iter_mut().for_each(|p| map(&mut p.object));
    net.transitions.iter_mut().for_each(|t| map(&mut t.object));
}

/// What writing the pages of a net needs.
struct Pages<'a> {
    pub(super) net: &'a Net,
    /// Index of the first object's page: 1 after a page of free nodes.
    offset: usize,
    pobj: &'a str,
    pub(super) ours: &'a str,
}

impl Pages<'_> {
    /// Writes the page of `object` with the pages of the objects inside it.
    fn write_tree(
        &self,
        object: ObjectId,
        written: &mut [bool],
        line: &mut dyn FnMut(usize, &str),
    ) {
        let i = object.0 as usize;
        if std::mem::replace(&mut written[i], true) {
            return;
        }
        let mut inner = |indent: usize, text: &str| line(indent, text);
        self.open(Some(object), i + self.offset, &mut inner);
        for child in self.net.children(Some(object)) {
            let mut deeper = |indent: usize, text: &str| inner(indent + 1, text);
            self.write_tree(child, written, &mut deeper);
        }
        inner(2, "</page>");
    }

    /// Writes a whole page of no nested pages: that of the nodes outside objects.
    pub(super) fn write(
        &self,
        page: Option<ObjectId>,
        number: usize,
        line: &mut dyn FnMut(usize, &str),
    ) {
        self.open(page, number, line);
        line(2, "</page>");
    }

    /// Opens the page of `page`, number `number`, and writes its own nodes.
    fn open(&self, page: Option<ObjectId>, number: usize, line: &mut dyn FnMut(usize, &str)) {
        let net = self.net;
        line(2, &format!(r#"<page id="object{number}">"#));
        if !net.objects.is_empty() {
            let (name, priority, model, visible) = match page {
                Some(o) => {
                    let object = &net.objects[o.0 as usize];
                    (
                        object.name.as_str(),
                        object.priority,
                        // The template goes into our own element: a modelId may name a
                        // model PetriObjModelPaint looks for.
                        None,
                        !object.collapsed,
                    )
                }
                None => ("Free elements", 0, Some("free"), true),
            };
            line(3, &format!("<name><text>{}</text></name>", escape(name)));
            line(3, self.pobj);
            let model = model
                .map(|m| format!(r#" modelId="{}""#, escape(m)))
                .unwrap_or_default();
            line(
                4,
                &format!(
                    r#"<petriObject contentVisible="{visible}" index="{number}"{model} name="{}" priority="{priority}"/>"#,
                    escape(name)
                ),
            );
            line(3, "</toolspecific>");
            if let Some(object) = page.map(|o| &net.objects[o.0 as usize])
                && (object.template.is_some()
                    || object.count != 1
                    || object.count_symbol.is_some()
                    || object.role.is_some()
                    || object.folded_offset.is_some()
                    || object.folded_size.is_some())
            {
                line(3, self.ours);
                if let Some(template) = &object.template {
                    line(4, &format!("<template>{}</template>", escape(template)));
                }
                if object.count != 1 {
                    line(4, &format!("<count>{}</count>", object.count));
                }
                if let Some(name) = &object.count_symbol {
                    let name = escape(name);
                    line(4, &format!("<countParameter>{name}</countParameter>"));
                }
                if !object.values.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.values)
                {
                    line(4, &format!("<values>{}</values>", escape(&json)));
                }
                if !object.copies.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.copies)
                {
                    line(4, &format!("<copies>{}</copies>", escape(&json)));
                }
                if !object.copy_symbols.is_empty()
                    && let Ok(json) = serde_json::to_string(&object.copy_symbols)
                {
                    line(4, &format!("<copySymbols>{}</copySymbols>", escape(&json)));
                }
                if object.rotation != 0.0 {
                    line(4, &format!("<rotation>{}</rotation>", object.rotation));
                }
                if let Some([x, y]) = object.folded_offset {
                    line(4, &format!("<foldedOffset>[{x},{y}]</foldedOffset>"));
                }
                if let Some([w, h]) = object.folded_size {
                    line(4, &format!("<foldedSize>[{w},{h}]</foldedSize>"));
                }
                // Which object of its instance's template it comes from.
                if let Some(role) = object.role {
                    line(4, &format!("<role>{role}</role>"));
                }
                line(3, "</toolspecific>");
            }
        }
        write_page(net, page, line, self.pobj, self.ours);
    }
}
