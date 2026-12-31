//! Tests of [`super`].

mod paint;
mod templates;

use super::PnmlError;
use super::read::{from_pnml, index};
use super::write::to_pnml;
use petri_core::{Delay, LabelPosition, Net, ObjectId, Orientation, PlaceId, Symbol};

/// A trimmed file as PetriObjModelPaint writes it.
const PETRI_OBJ_FILE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<pnml xmlns="http://www.pnml.org/version-2009/grammar/pnml">
  <net id="cw" type="http://www.pnml.org/version-2009/grammar/ptnet">
    <name><text>cw &amp; co</text></name>
    <page id="object0">
      <place id="p-ready"><name><text>Ready</text></name>
        <initialMarking><text>1</text></initialMarking>
        <graphics><position x="-540" y="-40"/></graphics></place>
      <place id="p-store"><name><text>Storage</text></name>
        <graphics><position x="-370" y="-42"/></graphics></place>
      <transition id="t-recv"><name><text>Receive</text></name>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <timeDelay>9.0</timeDelay><delayMeanValue>9.0</delayMeanValue>
          <standardDeviation>5.0</standardDeviation><priority>2</priority>
          <distribution>unif</distribution>
        </toolspecific>
        <graphics><position x="-455" y="-41"/></graphics></transition>
      <arc id="a1" source="p-ready" target="t-recv"><inscription><text>1</text></inscription></arc>
      <arc id="a2" source="t-recv" target="p-store"><inscription><text>3</text></inscription></arc>
    </page>
    <page id="object1">
      <referencePlace id="p-ref" ref="p-store"><name><text>Storage</text></name></referencePlace>
      <transition id="t-serve"><name><text>Serve</text></name>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <timeDelay>2.0</timeDelay><delayMeanValue>2.0</delayMeanValue>
          <distribution>exp</distribution>
        </toolspecific></transition>
      <arc id="a3" source="p-ref" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational><hold>true</hold>
        </toolspecific></arc>
      <arc id="a4" source="p-ready" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational><dynamicPriority>-1</dynamicPriority>
        </toolspecific></arc>
      <arc id="a5" source="p-store" target="t-serve"><inscription><text>1</text></inscription>
        <toolspecific tool="PetriObjModel" version="2.8.1">
          <informational>true</informational>
        </toolspecific></arc>
    </page>
  </net>
</pnml>"#;

#[test]
fn round_trip_keeps_the_net() {
    let mut net = Net::new("a <net> & \"quotes\"");
    let p = net.add_place("P1", 4);
    let q = net.add_place("P2", 0);
    let t = net.add_transition("T", -3);
    net.add_input(p, t, 2, "standard");
    net.add_input(q, t, 1, "inhibitor");
    net.add_input(q, t, -2, "dynamic-priority");
    net.add_input(p, t, 1, "hold");
    net.add_input(p, t, 1, "information");
    net.add_output(t, q, 5);
    net.places[0].position = [10.0, -20.0];
    net.places[1].label = LabelPosition::NorthEast;
    let tr = &mut net.transitions[0];
    tr.delay = Delay::Exponential { mean: 0.75 };
    tr.orientation = Orientation::Horizontal;
    tr.channels = Some(2);
    tr.label = LabelPosition::West;

    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
}

/// The places of an object come after the free ones in the file: the condition follows them.
#[test]
fn round_trip_keeps_the_condition_to_wind_to() {
    use petri_core::{Condition, Group, Quantity, Sign, Test};
    let mut net = Net::new("n");
    let o = net.add_object("Server", 0);
    let done = net.add_place("done", 0);
    net.places[done.0 as usize].object = Some(o);
    net.add_place("free", 0);
    let t = net.add_transition("serve", 0);
    net.transitions[t.0 as usize].object = Some(o);
    net.add_transition("other", 0);
    let test = |what, sign, value| Condition::Test(Test::new(what, sign, value));
    net.stop_when = Group {
        any: false,
        of: vec![
            test(Quantity::Tokens(done), Sign::AtLeast, 3.0),
            Condition::Group(Group {
                any: true,
                of: vec![
                    test(Quantity::Time, Sign::More, 10.5),
                    test(Quantity::Ended(t), Sign::Equal, 2.0),
                    test(Quantity::Unset, Sign::Less, 1.0),
                ],
            }),
        ],
    };
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert_eq!(back.warnings, Vec::<String>::new());
    let mut seen = Vec::new();
    back.net.stop_when.each(&mut |test| {
        seen.push(match test.left.what {
            Quantity::Tokens(p) => back.net.places[p.0 as usize].name.clone(),
            Quantity::Ended(t) => back.net.transitions[t.0 as usize].name.clone(),
            other => format!("{other:?} {} {}", test.sign.symbol(), test.value),
        });
    });
    assert_eq!(seen, ["done", "Time > 10.5", "serve", "Unset < 1"]);
    assert_ne!(
        back.net.places[0].name, "done",
        "the file has another order"
    );
}

#[test]
fn round_trip_keeps_probabilities_and_parameters() {
    let mut net = Net::new("n");
    let p = net.add_place("queue", 2);
    let t = net.add_transition("serve", 0);
    let u = net.add_transition("other", 0);
    net.add_input(p, t, 2, "standard");
    net.add_input(p, u, -1, "dynamic-priority");
    net.add_output(t, p, 1);
    net.symbols = vec![
        Symbol {
            name: "N".into(),
            value: 2.0,
        },
        Symbol {
            name: "c".into(),
            value: 3.0,
        },
        Symbol {
            name: "f".into(),
            value: -1.0,
        },
    ];
    net.places[p.0 as usize].tokens_symbol = Some("N".into());
    let serve = &mut net.transitions[t.0 as usize];
    serve.probability = 0.75;
    serve.channels = Some(3);
    serve.symbols.channels = Some("c".into());
    serve.symbols.priority = Some("N".into());
    net.arcs[0].weight_symbol = Some("N".into());
    net.arcs[1].weight_symbol = Some("f".into());
    net.arcs[2].weight_symbol = Some("N".into());

    let text = to_pnml(&net);
    assert!(text.contains("<multiplicityParameter>N</multiplicityParameter>"));
    assert!(text.contains("<probability>0.75</probability>"));
    let back = from_pnml(&text).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
}

#[test]
fn round_trip_keeps_the_parameter_of_a_count() {
    let mut net = Net::new("n");
    let (one, many) = (net.add_object("One", 0), net.add_object("Many", 0));
    for (o, count) in [(one, 1), (many, 5)] {
        let p = net.add_place("p", 0);
        net[p].object = Some(o);
        net[o].count = count;
        net[o].count_symbol = Some(format!("n<{count}>"));
        net.symbols.push(Symbol {
            name: format!("n<{count}>"),
            value: f64::from(count),
        });
    }
    let text = to_pnml(&net);
    let back = from_pnml(&text).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
    // Without the values of the parameters it starts at the count there is.
    let start = text.find("<symbols>").unwrap();
    let end = text.find("</symbols>").unwrap() + "</symbols>".len();
    let back = from_pnml(&(text[..start].to_owned() + &text[end..])).unwrap();
    assert_eq!(back.net.symbol("n<5>").unwrap().value, 5.0);
}

#[test]
fn round_trip_keeps_the_numbers_of_tokens() {
    use petri_core::{Delay, NumberSource, Numbers, PerUnit, Symbol, TakenFirst};
    let mut net = Net::new("n");
    let (p, q) = (net.add_place("queue", 2), net.add_place("done", 0));
    let t = net.add_transition("serve", 0);
    net.add_input(p, t, 1, "standard");
    net.add_output(t, q, 1);
    net.add_output(t, p, 1);
    net[p].numbers = Some(Numbers {
        first: TakenFirst::Largest,
        initial: vec![2.5, 1.0],
    });
    net[q].numbers = Some(Numbers::default());
    net.symbols.push(Symbol {
        name: "k <1>".into(),
        value: 0.5,
    });
    net[t].per_unit = Some(PerUnit {
        factor: 0.5,
        of: Some(p),
    });
    net[t].symbols.per_unit = Some("k <1>".into());
    net.arcs[1].number = Some(NumberSource::Of(p));
    net.arcs[2].number = Some(NumberSource::Law(Delay::Exponential { mean: 3.0 }));
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
}

#[test]
fn round_trip_keeps_coloured_tokens() {
    use petri_core::{ColourValues, Condition, Delay, Measure, Quantity, Rgb, Test, TokenColour};
    let mut net = Net::new("n");
    for name in ["red <&>", "blue"] {
        net.colours.push(TokenColour {
            name: name.into(),
            color: Rgb([1, 2, 3]),
        });
    }
    let p = net.add_place("queue", 2);
    let t = net.add_transition("serve", 0);
    net.add_input(p, t, 2, "standard");
    net.add_input(p, t, 0, "dynamic-priority");
    net.add_output(t, p, 0);
    net[p].coloured = [("red <&>".into(), 4)].into();
    net[t].by_colour = [(
        "blue".into(),
        ColourValues {
            delay: Some(Delay::Exponential { mean: 2.0 }),
            priority: Some(3),
        },
    )]
    .into();
    net.arcs[0].colours.any = true;
    net.arcs[1].colours.of = [("blue".into(), -1)].into();
    net.arcs[2].colours.of = [("red <&>".into(), 1)].into();
    net.stop_when.of = vec![Condition::Test(Test {
        left: Measure {
            what: Quantity::Tokens(p),
            colour: petri_core::OfColour::Colour("red <&>".into()),
        },
        than: Some(Measure::new(Quantity::Firing(t))),
        ..Test::default()
    })];
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
    assert_eq!(
        crate::from_json(&crate::to_json(&net).unwrap()).unwrap(),
        net
    );
}

#[test]
fn errors_are_reported() {
    assert!(matches!(from_pnml("<pnml"), Err(PnmlError::Xml(_))));
    assert!(matches!(from_pnml("<other/>"), Err(PnmlError::Invalid(_))));
    let two_places = r#"<pnml><net id="n"><place id="a"/><place id="b"/>
            <arc id="x" source="a" target="b"/></net></pnml>"#;
    assert!(matches!(from_pnml(two_places), Err(PnmlError::Invalid(_))));
}

#[test]
fn the_line_of_a_link_survives_whatever_order_the_places_come_in() {
    use petri_core::{PortSpot, Side};
    let mut net = Net::new("links");
    let first = net.add_place("", 0);
    let second = net.add_place("", 0);
    let store = net.add_place("Store", 1);
    for (i, name) in ["A", "B", "C"].iter().enumerate() {
        let o = net.add_object(*name, 0);
        net.places[i].object = Some(o);
    }
    for r in [first, second] {
        net.places[r.0 as usize].reference = Some(store);
    }
    assert_eq!(net.draw_link(first, second), Some(first));
    let line = &mut net.places[first.0 as usize].line;
    line.folded.bends = vec![[10.0, 20.0]];
    line.folded.from = Some(PortSpot {
        side: Side::Top,
        along: -30.0,
    });
    line.color = Some(petri_core::Rgb([16, 160, 255]));
    let back = from_pnml(&to_pnml(&net)).unwrap().net;
    let i = (back.places.iter())
        .position(|p| p.line.to.is_some())
        .unwrap();
    let end = back.link_end(PlaceId(index(i))).unwrap();
    assert_eq!(back.places[end.0 as usize].object, Some(ObjectId(1)));
    assert_eq!(back.places[i].line.folded, net.places[0].line.folded);
    assert_eq!(back.places[i].line.color, net.places[0].line.color);
}

#[test]
fn the_bends_of_arcs_both_ways_survive() {
    let mut net = Net::new("bends");
    let p = net.add_place("P", 1);
    let t = net.add_transition("T", 0);
    net.add_input(p, t, 1, "standard");
    net.add_output(t, p, 1);
    net.arcs[0].bends.objects = vec![[-20.0, 40.5], [10.0, 0.0]];
    net.arcs[1].bends.net = Some(vec![[0.0, -60.0]]);
    net.arcs[0].bends.objects_ends.place = Some([0.0, 18.0]);
    net.arcs[1].bends.net_ends = Some(petri_core::ArcEnds {
        transition: Some([-6.0, 12.5]),
        ..Default::default()
    });
    let back = from_pnml(&to_pnml(&net)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net.arcs, net.arcs);
}

#[test]
fn the_styles_of_single_crossings_survive() {
    let mut net = Net::new("crossings");
    // Places in objects are written after the others: their ids change on the way.
    let object = net.add_object("O", 0);
    let (p, q) = (net.add_place("P", 1), net.add_place("Q", 0));
    let t = net.add_transition("T", 0);
    net.add_input(p, t, 1, "standard");
    net.add_output(t, q, 1);
    net.places[p.0 as usize].object = Some(object);
    let lines = [
        petri_core::LineId::from(&net.arcs[0]),
        petri_core::LineId::from(&net.arcs[1]),
    ];
    net.set_crossing(lines, 1, Some(petri_core::CrossingStyle::Plain));
    net.set_crossing_size(lines, 1, Some(12.5));
    let back = from_pnml(&to_pnml(&net)).unwrap().net;
    let mut lines = [
        petri_core::LineId::from(&back.arcs[0]),
        petri_core::LineId::from(&back.arcs[1]),
    ];
    lines.sort_unstable();
    assert_eq!(back.crossings.len(), 1);
    assert_eq!(
        back.crossing(lines, 1),
        Some(petri_core::CrossingStyle::Plain)
    );
    assert_eq!(back.crossing_size(lines, 1), Some(12.5));
    assert_eq!(back.crossing(lines, 0), None);
}

#[test]
fn the_colours_of_arcs_survive() {
    let mut net = Net::new("colours");
    let p = net.add_place("P", 1);
    let t = net.add_transition("T", 0);
    net.add_input(p, t, 1, "inhibitor");
    net.add_output(t, p, 1);
    net.arcs[0].color = Some(petri_core::Rgb([255, 0, 16]));
    let blue = petri_core::NodeColors {
        outline: Some(petri_core::Rgb([0, 0, 255])),
        fill: Some(petri_core::Rgb([200, 200, 255])),
    };
    net.places[0].color = blue;
    net.transitions[0].color = blue;
    let painted = from_pnml(&to_pnml(&net)).unwrap().net;
    assert_eq!(
        (painted.places[0].color, painted.transitions[0].color),
        (blue, blue)
    );
    net.arcs[1].order = -2;
    let text = to_pnml(&net);
    assert!(text.contains("<color>#ff0010</color>"));
    assert_eq!(from_pnml(&text).unwrap().net.arcs, net.arcs);
    // A colour that is none is left out.
    let back = from_pnml(&text.replace("#ff0010", "reddish")).unwrap();
    assert_eq!(back.net.arcs[0].color, None);
    assert_eq!(back.net.arcs[0].kind, "inhibitor");
}
