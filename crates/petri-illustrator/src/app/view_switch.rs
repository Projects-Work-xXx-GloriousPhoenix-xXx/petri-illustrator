//! The views of the document and the switch between them.

use super::{App, Mode};
use crate::i18n::{tr, trf};
use eframe::egui;

/// Said of a view that only shows the model.
pub(crate) fn only_shown() -> &'static str {
    tr("This view only shows the model: the net is changed in the Objects view.")
}

impl App {
    /// Whether Petri objects can be made here: a document that is only a Petri net has none until
    /// the view of the objects is added.
    pub(crate) fn allows_objects(&self) -> bool {
        self.tab.is_some() || self.net.has_view(petri_core::View::Objects)
    }

    /// The whole net: that behind the copies drawn, or the one shown.
    fn whole(&self) -> &petri_core::Net {
        self.stash.as_ref().unwrap_or(&self.net)
    }

    /// Whether the tabs of the net and of its templates are over the canvas: templates are drawn
    /// as the objects are, so only beside those.
    pub(super) fn shows_tabs(&self) -> bool {
        self.shows_templates_panel() && !self.all_templates().is_empty()
    }

    /// Whether what is shown has Petri objects: the view of the net is one of nodes and arcs only.
    pub(crate) fn shows_objects(&self) -> bool {
        self.tab.is_some() || self.net.view != petri_core::View::Net
    }

    /// Whether the panel of templates and objects is on the left: where their contents are shown,
    /// so not beside the boxes of the folded view.
    pub(super) fn shows_templates_panel(&self) -> bool {
        self.tab.is_some() || self.net.view == petri_core::View::Objects
    }

    /// Whether the net itself is changed here: nodes, arcs, links and objects added or deleted. The
    /// folded view only shows what the model is made of, and so does that of the net beside the
    /// view of the objects: it has no frames to say whose a node is, and an arc could join two
    /// objects.
    pub(crate) fn can_draw(&self) -> bool {
        use petri_core::View as Drawing;
        self.tab.is_some()
            || match self.net.view {
                Drawing::Objects => true,
                Drawing::Net => !self.net.has_view(Drawing::Objects),
                Drawing::Folded => false,
            }
    }

    /// Whether nodes are drawn with their tokens and arcs, not only the boxes they are in.
    pub(crate) fn shows_nodes(&self) -> bool {
        self.tab.is_some() || self.net.view != petri_core::View::Folded
    }

    /// Says where to change the net instead, if not here.
    pub(crate) fn refuses_drawing(&mut self) -> bool {
        if self.can_draw() {
            return false;
        }
        if self.copies_drawn() {
            self.say_copies();
        } else {
            self.info(only_shown());
        }
        true
    }

    /// Why no Petri object can be made here, if so: they are made where they are seen.
    pub(crate) fn no_objects_here(&self) -> Option<&'static str> {
        if !self.allows_objects() {
            Some(super::no_objects())
        } else if self.tab.is_some() || self.net.view == petri_core::View::Objects {
            None
        } else {
            Some(tr(
                "Petri objects are made in the Objects view: choose it at the top.",
            ))
        }
    }

    /// What to do with the tool chosen, or here with none.
    pub(crate) fn tool_hint(&self) -> &'static str {
        if self.can_draw() {
            self.tool.hint()
        } else {
            only_shown()
        }
    }

    /// The drawings of the net that the user has made, each with its own layout, and a ＋ for
    /// each that can be added.
    pub(super) fn view_switch(&mut self, ui: &mut egui::Ui) {
        use petri_core::View as Drawing;
        let in_template = self.tab.is_some();
        let made = self.whole().views_made();
        // A template is drawn as the objects are; its net is gone back to by any of the views.
        let shown_now = if in_template {
            Drawing::Objects
        } else {
            self.net.view
        };
        let mut open = None;
        let editing = self.mode == Mode::Edit;
        let mut add = None;
        let mut remove = None;
        let mut take = None;
        ui.separator();
        for (view, name, hint) in [
            (
                Drawing::Net,
                tr("Petri net"),
                tr("The net the model stands for: no objects, references drawn as their places"),
            ),
            (
                Drawing::Objects,
                tr("Objects"),
                tr("The Petri objects with their contents"),
            ),
            (
                Drawing::Folded,
                tr("Folded"),
                tr("The Petri objects folded into boxes"),
            ),
        ] {
            if made.contains(&view) {
                let label = ui
                    .selectable_label(shown_now == view, name)
                    .on_hover_text(trf!("{hint}. Each view keeps its own layout.", hint));
                if label.clicked() {
                    open = Some(view);
                }
                if in_template {
                    continue;
                }
                let removable = editing && crate::views::removable(self.whole(), view);
                label.context_menu(|ui| {
                    if self.take_layout_button(ui, view) {
                        take = Some(view);
                        ui.close();
                    }
                    if ui
                        .add_enabled(removable, egui::Button::new(tr("Remove this view")))
                        .on_hover_text(tr(
                            "Its layout goes; the net stays as it is. Undo brings it back.",
                        ))
                        .on_disabled_hover_text(tr(
                            "A net has at least one view, and one with Petri objects or their \
                             folded view has the view of the objects",
                        ))
                        .clicked()
                    {
                        remove = Some(view);
                        ui.close();
                    }
                });
            } else if !in_template && (view != Drawing::Folded || made.contains(&Drawing::Objects))
            {
                // The boxes are those of objects: that view comes first.
                if crate::tools_ui::quiet_button(ui, editing, &format!("＋ {name}"))
                    .on_hover_text(trf!("Add this view. {hint}.", hint))
                    .clicked()
                {
                    add = Some(view);
                }
            }
        }
        if let Some(view) = open {
            self.open_tab(None);
            self.show_view(view);
        }
        if let Some(view) = add {
            self.add_view(view);
        }
        if let Some(view) = take {
            self.take_layout(view);
        }
        if let Some(view) = remove {
            self.change_document(|net| {
                crate::views::remove(net, view);
            });
            self.view_changed();
        }
    }

    /// The command that lays `view` out from another view; whether it was clicked.
    pub(super) fn take_layout_button(&self, ui: &mut egui::Ui, view: petri_core::View) -> bool {
        use petri_core::View as Drawing;
        let (name, hint) = match view {
            Drawing::Folded => (
                tr("Take layout from Objects"),
                tr("The boxes lie as the objects do, in line and closer together."),
            ),
            Drawing::Objects => (
                tr("Take layout from Folded"),
                tr("Each object opens where its box is; all spread so that frames stay apart."),
            ),
            Drawing::Net => (
                tr("Take layout from Objects"),
                tr("Each object keeps its shape; the room between them goes."),
            ),
        };
        let can = self.mode == Mode::Edit && crate::view_layouts::can_take(self.whole(), view);
        ui.add_enabled(can, egui::Button::new(name))
            .on_hover_text(trf!(
                "{hint} Lines bent by hand in this view are straightened. Undo puts it back.",
                hint
            ))
            .on_disabled_hover_text(tr(
                "In Edit, for a net with Petri objects that has both views",
            ))
            .clicked()
    }

    /// Lays `view` out from another view (see [`crate::view_layouts`]) and shows it.
    pub(crate) fn take_layout(&mut self, view: petri_core::View) {
        if self.mode != Mode::Edit || !crate::view_layouts::can_take(self.whole(), view) {
            return;
        }
        self.change_document(|net| {
            crate::view_layouts::take(net, view);
        });
        self.view_changed();
        self.info(tr("Layout taken (Ctrl+Z puts it back)."));
    }

    /// Adds `view` to those the net has, and shows it.
    pub(crate) fn add_view(&mut self, view: petri_core::View) {
        let copies = self.copies_drawn();
        self.change_document(|net| crate::views::add(net, view));
        self.view_changed();
        self.restart_for_copies(copies);
    }

    /// Shows one of the three drawings of the net (see [`crate::views`]).
    pub(crate) fn show_view(&mut self, view: petri_core::View) {
        if self.net.view == view {
            return;
        }
        let copies = self.copies_drawn();
        self.change_document(|net| crate::views::show(net, view));
        self.view_changed();
        self.restart_for_copies(copies);
    }

    pub(crate) fn view_changed(&mut self) {
        self.status = None;
        self.link_drag.clear();
        crate::templates::derive_all(&mut self.net);
        crate::views::follow_references(&mut self.net);
        self.synced = self.net.clone();
        self.selection.clear();
        self.crossing = None;
        self.fit_requested = true;
    }
}
