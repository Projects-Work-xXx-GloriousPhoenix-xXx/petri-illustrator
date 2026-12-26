//! Tests of [`super`].

use super::panel::free_spot;
use crate::diagram;
use eframe::egui;
use petri_core::Net;

#[test]
fn a_new_instance_goes_beside_what_is_already_there() {
    let mut pattern = Net::new("Queue");
    diagram::add_place(&mut pattern, egui::Pos2::new(0.0, 0.0));
    diagram::add_place(&mut pattern, egui::Pos2::new(200.0, 0.0));
    let mut net = Net::new("net");
    let at = egui::Pos2::new(500.0, 500.0);
    // An empty net: right there.
    assert_eq!(free_spot(&net, &pattern, at), at);
    diagram::add_place(&mut net, egui::Pos2::new(450.0, 500.0));
    diagram::add_place(&mut net, egui::Pos2::new(550.0, 500.0));
    let spot = free_spot(&net, &pattern, at);
    assert_ne!(spot, at);
    let rect = egui::Rect::from_center_size(spot, egui::Vec2::new(380.0, 180.0));
    assert!(!rect.contains(egui::Pos2::new(450.0, 500.0)));
    assert!(!rect.contains(egui::Pos2::new(550.0, 500.0)));
}
