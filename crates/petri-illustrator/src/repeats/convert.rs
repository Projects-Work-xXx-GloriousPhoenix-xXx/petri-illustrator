//! Turning the parts found into instances of one template.

use super::values::{Field, common_names};
use super::{Found, Link, Part};
use crate::diagram::Node;
use crate::{diagram, templates};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Direction, Net, ObjectId, ParameterTarget, PlaceId, TransitionId, View};
use std::collections::{HashMap, HashSet};

/// Adds a reference place for `p` at `position`, in `object`.
fn refer(net: &mut Net, p: PlaceId, object: Option<ObjectId>, position: [f32; 2]) -> PlaceId {
    // No name of its own: it is called as the place it stands for.
    let r = net.add_place(String::new(), 0);
    let place = &mut net.places[r.0 as usize];
    (place.reference, place.object, place.position) = (Some(p), object, position);
    r
}

/// Gives the transitions outside the parts (`inside` are those of the parts) reference places for
/// the places that go into objects: no arc goes from one object to another, or from outside, but
/// to a place. Returns the new places, each with where it is among the parts.
fn open_doors(
    net: &mut Net,
    parts: &[&Part],
    homes: &[Vec<bool>],
    inside: &HashSet<TransitionId>,
) -> Vec<(PlaceId, Pos2)> {
    const AWAY: f32 = 100.0;
    let going: HashSet<PlaceId> = (parts.iter().zip(homes))
        .flat_map(|(part, home)| part.places.iter().zip(home))
        .filter_map(|(&p, &home)| home.then_some(p))
        .collect();
    let mut doors: HashMap<(PlaceId, Option<ObjectId>), PlaceId> = HashMap::new();
    let mut made = Vec::new();
    for i in 0..net.arcs.len() {
        let (p, t) = (net.arcs[i].place, net.arcs[i].transition);
        if !going.contains(&p) || inside.contains(&t) {
            continue;
        }
        let object = net.transitions[t.0 as usize].object;
        let door = *doors.entry((p, object)).or_insert_with(|| {
            let from = Node::Transition(t).position(net);
            let way = Node::Place(p).position(net) - from;
            let at = from + way * (AWAY / way.length().max(AWAY));
            let r = refer(net, p, object, at.into());
            made.push((r, from + way / 2.0));
            r
        });
        net.arcs[i].place = door;
    }
    made
}

/// Moves the frames of the new `objects`, and all beyond them, apart along the way the parts lie
/// one after another (`centers`), so that nothing lies over anything else and the order stays.
fn make_way(net: &mut Net, objects: &[ObjectId], centers: &[Pos2], doors: &[(PlaceId, Pos2)]) {
    const GAP: f32 = 40.0;
    let mut spread = Rect::NOTHING;
    for &c in centers {
        spread.extend_with(c);
    }
    let axis = usize::from(spread.height() > spread.width());
    let mut items: Vec<(f32, Rect, Vec<Node>, Option<ObjectId>)> = Vec::new();
    for frame in diagram::frames(net) {
        let o = frame.object;
        if net.objects[o.0 as usize].parent.is_some() {
            continue;
        }
        let rect = frame.rect.union(frame.title);
        let new = objects.iter().position(|&x| x == o);
        let at = new.map_or(rect.center(), |i| centers[i]);
        items.push((at[axis], rect, diagram::nodes_within(net, o), Some(o)));
    }
    for n in diagram::nodes(net).filter(|n| n.object(net).is_none()) {
        let door = doors.iter().find(|(p, _)| n == Node::Place(*p));
        let at = door.map_or(n.position(net), |d| d.1);
        items.push((at[axis], n.shape(net).bounds(), vec![n], None));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut far = 0.0_f32;
    let mut placed: Vec<(Rect, bool)> = Vec::new();
    for (_, rect, nodes, object) in items {
        let cross = 1 - axis;
        for (other, framed) in &placed {
            let beside = rect.min[cross] < other.max[cross] + GAP / 2.0
                && other.min[cross] < rect.max[cross] + GAP / 2.0;
            // Nodes outside objects lie as the user put them.
            if beside && (*framed || object.is_some()) {
                far = far.max(other.max[axis] + GAP - rect.min[axis]);
            }
        }
        far = (far / diagram::FRAME_GRID).ceil() * diagram::FRAME_GRID;
        let mut by = Vec2::ZERO;
        by[axis] = far;
        for n in nodes {
            let at = n.position(net) + by;
            n.set_position(net, at);
        }
        if let Some(offset) = object.and_then(|o| net.objects[o.0 as usize].folded_offset.as_mut())
        {
            // Its box stays where it is in the folded view.
            offset[axis] -= far;
        }
        placed.push((rect.translate(by), object.is_some()));
    }
}

/// Draws the inputs of `template` beside its own nodes: each on the side of the transition it is
/// joined to where, over all the parts, its place lies (`ways`). At the place itself the frame
/// would reach over all that is between.
fn draw_inputs_near(
    template: &mut petri_core::Template,
    links: &[Link],
    (transition_roles, place_roles): (&[u32], &[u32]),
    outside: &[bool],
    ways: &[Vec2],
) {
    const AWAY: f32 = 100.0;
    const APART: f32 = 80.0;
    let net = &mut template.net;
    let input = |p: &petri_core::Place| {
        let i = place_roles.iter().position(|r| p.role == Some(*r));
        i.is_some_and(|i| outside[i])
    };
    let mut own = Rect::NOTHING;
    for t in &net.transitions {
        own.extend_with(t.position.into());
    }
    let mut taken: Vec<Pos2> = net.transitions.iter().map(|t| t.position.into()).collect();
    for p in net.places.iter().filter(|p| !input(p)) {
        own.extend_with(p.position.into());
        taken.push(p.position.into());
    }
    for (i, way) in ways.iter().enumerate().filter(|(i, _)| outside[*i]) {
        let Some(link) = links.iter().find(|l| l.place == i) else {
            continue;
        };
        let role = Some(transition_roles[link.transition]);
        let Some(t) = net.transitions.iter().find(|t| t.role == role) else {
            continue;
        };
        let t = Pos2::from(t.position);
        let sideways = way.x.abs() >= way.y.abs();
        let start = match (sideways, way.x < 0.0, way.y < 0.0) {
            (true, true, _) => Pos2::new(own.min.x - AWAY, t.y),
            (true, false, _) => Pos2::new(own.max.x + AWAY, t.y),
            (false, _, true) => Pos2::new(t.x, own.min.y - AWAY),
            (false, _, false) => Pos2::new(t.x, own.max.y + AWAY),
        };
        let along = if sideways {
            Vec2::new(0.0, APART)
        } else {
            Vec2::new(APART, 0.0)
        };
        // The nearest free spot along that side.
        let at = (0..64_u8)
            .map(|k| {
                let steps = f32::from(k.div_ceil(2));
                start + along * if k % 2 == 1 { steps } else { -steps }
            })
            .find(|at| taken.iter().all(|o| o.distance(*at) > APART - 1.0))
            .unwrap_or(start);
        taken.push(at);
        let role = Some(place_roles[i]);
        for p in net.places.iter_mut().filter(|p| p.role == role) {
            p.position = at.into();
        }
    }
}

/// An arc by what stays when its place is replaced by a reference to it.
type ArcKey = (TransitionId, PlaceId, bool, String);

fn arc_key(net: &Net, a: &petri_core::Arc) -> ArcKey {
    (
        a.transition,
        net.resolve(a.place),
        a.direction == Direction::Input,
        a.kind.clone(),
    )
}

/// Makes the parts with a tick instances of a new template called `name`, in the view of the
/// objects (added if the net has none). The net works as before. Returns the objects, in the
/// order of the parts.
pub(crate) fn convert(net: &mut Net, found: &Found, ticks: &[bool], name: &str) -> Vec<ObjectId> {
    crate::views::add(net, View::Objects);
    let parts: Vec<&Part> = found.ticked(ticks).map(|(_, p)| p).collect();
    let sample = &found.parts[found.sample];
    let at_sample = parts.iter().position(|p| *p == sample).unwrap_or(0);
    let (own, homes) = found.homes(net, &parts);
    let varying = found.varying(net, ticks);
    let values: Vec<_> = parts.iter().map(|part| found.values(net, part)).collect();
    let starts: Vec<Pos2> = (parts.iter())
        .map(|part| Node::Transition(part.transitions[0]).position(net))
        .collect();
    let centers: Vec<Pos2> = parts.iter().map(|part| part.center(net)).collect();
    let ways = found.ways(net, &parts);
    let tokens: Vec<(u64, Option<String>)> = (sample.places.iter())
        .map(|p| &net.places[p.0 as usize])
        .map(|p| (p.initial_tokens, p.tokens_symbol.clone()))
        .collect();
    let names: Vec<Vec<String>> = std::iter::once(&sample)
        .chain(&parts)
        .map(|part| {
            part.nodes()
                .map(|n| match n {
                    Node::Transition(t) => net.transitions[t.0 as usize].name.clone(),
                    Node::Place(p) => net.place_name(p).to_owned(),
                })
                .collect()
        })
        .collect();
    let bends: HashMap<ArcKey, Option<Vec<[f32; 2]>>> = (net.arcs.iter())
        .map(|a| (arc_key(net, a), a.bends.net.clone()))
        .collect();

    // Reference places outside objects give way to the ones the objects get.
    let inside: HashSet<TransitionId> = (parts.iter())
        .flat_map(|p| p.transitions.iter().copied())
        .collect();
    let mut left: HashSet<PlaceId> = HashSet::new();
    for i in 0..net.arcs.len() {
        let place = net.arcs[i].place;
        if inside.contains(&net.arcs[i].transition) && net.resolve(place) != place {
            net.arcs[i].place = net.resolve(place);
            left.insert(place);
        }
    }

    let doors = open_doors(net, &parts, &homes, &inside);
    // The places of each object: those that lie in it, and references to the others.
    let places: Vec<Vec<PlaceId>> = (parts.iter().zip(&homes))
        .map(|(part, home)| {
            (part.places.iter().zip(home))
                .map(|(&p, &home)| {
                    if home {
                        return p;
                    }
                    let position = net.places[p.0 as usize].position;
                    let r = refer(net, p, None, position);
                    for a in &mut net.arcs {
                        if a.place == p && part.transitions.contains(&a.transition) {
                            a.place = r;
                        }
                    }
                    r
                })
                .collect()
        })
        .collect();

    let mine = &places[at_sample];
    let nodes: Vec<Node> = (sample.transitions.iter().map(|&t| Node::Transition(t)))
        .chain(mine.iter().map(|&p| Node::Place(p)))
        .collect();
    let first = diagram::make_object(net, &nodes);
    let name = templates::template_name(net, name);
    net.objects[first.0 as usize].name.clone_from(&name);
    let Some((index, _)) = templates::from_object(net, first) else {
        return Vec::new();
    };

    // The roles the template gave the sample's nodes, in their order.
    let transition_roles: Vec<u32> = (sample.transitions.iter())
        .map(|t| net.transitions[t.0 as usize].role.unwrap_or_default())
        .collect();
    let place_roles: Vec<u32> = (mine.iter())
        .map(|p| net.places[p.0 as usize].role.unwrap_or_default())
        .collect();
    let outside: Vec<bool> = own.iter().map(|own| !own).collect();

    let template = &mut net.templates[index];
    let common = common_names(&names);
    for (role, name) in transition_roles.iter().zip(&common) {
        for t in &mut template.net.transitions {
            if t.role == Some(*role) {
                t.name.clone_from(name);
            }
        }
    }
    let place_names = &common[transition_roles.len()..];
    for (i, role) in place_roles.iter().enumerate() {
        for p in template
            .net
            .places
            .iter_mut()
            .filter(|p| p.role == Some(*role))
        {
            p.name.clone_from(&place_names[i]);
            (p.initial_tokens, p.tokens_symbol) = tokens[i].clone();
        }
        // One that lies in some of the objects only is an input: in those, joined to nothing.
        if !own[i] && !template.inputs.contains(role) {
            template.inputs.push(*role);
        }
    }
    templates::tidy_template(template);
    draw_inputs_near(
        template,
        &found.arcs,
        (&transition_roles, &place_roles),
        &outside,
        &ways,
    );
    let from_start = {
        let start = (template.net.transitions.iter())
            .find(|t| t.role == transition_roles.first().copied())
            .map_or(Pos2::ZERO, |t| Pos2::from(t.position));
        templates::pattern_center(&template.net) - start
    };
    let parameters: Vec<(Field, String)> = (varying.into_iter())
        .filter_map(|field| {
            let target = match field {
                Field::Delay(i) => ParameterTarget::Delay {
                    transition: transition_roles[i],
                },
                Field::Priority(i) => ParameterTarget::Priority {
                    transition: transition_roles[i],
                },
                Field::Channels(i) => ParameterTarget::Channels {
                    transition: transition_roles[i],
                },
                Field::Tokens(i) => ParameterTarget::Tokens {
                    place: place_roles[i],
                },
                Field::Weight(i) => ParameterTarget::Weight {
                    place: place_roles[found.arcs[i].place],
                    transition: transition_roles[found.arcs[i].transition],
                    direction: found.arcs[i].direction,
                },
            };
            templates::set_parameter(template, target, &[], true);
            let i = templates::parameter_for(template, target, &[])?;
            Some((field, template.parameters[i].name.clone()))
        })
        .collect();

    // Their names are numbered in the order they lie.
    net.objects[first.0 as usize].name.clear();
    let mut objects = Vec::new();
    for (((part, places), start), values) in (parts.iter().zip(&places)).zip(starts).zip(values) {
        let center = start + from_start;
        let number = diagram::unique_name(
            &format!("{name} "),
            net.objects.iter().map(|o| o.name.as_str()),
        );
        let object = if *part == sample {
            net.objects[first.0 as usize].name = number;
            first
        } else {
            let object = net.add_object(number, 0);
            net.objects[object.0 as usize].template = Some(name.clone());
            for (&t, &role) in part.transitions.iter().zip(&transition_roles) {
                let t = &mut net.transitions[t.0 as usize];
                (t.object, t.role) = (Some(object), Some(role));
            }
            for (&p, &role) in places.iter().zip(&place_roles) {
                let p = &mut net.places[p.0 as usize];
                (p.object, p.role) = (Some(object), Some(role));
            }
            object
        };
        net.objects[object.0 as usize].values = (values.into_iter())
            .filter_map(|(field, value)| {
                let (_, name) = parameters.iter().find(|(f, _)| *f == field)?;
                Some((name.clone(), value))
            })
            .collect();
        templates::derive(net, object, Some(center));
        objects.push(object);
    }

    // The lines of the net keep their bends there.
    for i in 0..net.arcs.len() {
        if let Some(old) = bends.get(&arc_key(net, &net.arcs[i])) {
            net.arcs[i].bends.net.clone_from(old);
        }
    }
    make_way(net, &objects, &centers, &doors);
    let left: Vec<PlaceId> = (left.into_iter())
        .filter(|&p| {
            net.places[p.0 as usize].object.is_none() && net.arcs.iter().all(|a| a.place != p)
        })
        .collect();
    net.remove_places(&left);
    crate::views::settle(net, &objects);
    if !net.views_made().contains(&View::Folded) {
        // That view starts from this one when it is made.
        for object in &mut net.objects {
            object.folded_offset = None;
        }
    }
    objects
}
