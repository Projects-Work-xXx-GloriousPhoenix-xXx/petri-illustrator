//! Files of PetriObjModelPaint.

use super::super::Imported;
use super::super::read::from_pnml;
use super::super::write::to_pnml;
use super::PETRI_OBJ_FILE;
use petri_core::{ArcKindRegistry, Delay, Net, ObjectId, PlaceId};

#[test]
fn reads_a_petri_obj_model_paint_file() {
    let Imported { net, warnings } = from_pnml(PETRI_OBJ_FILE).unwrap();
    assert_eq!(net.name, "cw & co");
    // Two pages, so two objects; the reference place is a place of its own.
    assert_eq!(net.objects.len(), 2);
    assert_eq!(net.places.len(), 3);
    assert_eq!(net.places[2].reference, Some(PlaceId(1)));
    assert_eq!(net.places[2].object, Some(ObjectId(1)));
    assert_eq!(net.place_name(PlaceId(2)), "Storage");
    assert_eq!(net.transitions[1].object, Some(ObjectId(1)));
    assert_eq!(net.places[0].initial_tokens, 1);
    assert_eq!(net.places[0].position, [-540.0, -40.0]);
    let receive = &net.transitions[0];
    assert_eq!(receive.priority, 2);
    assert_eq!(
        receive.delay,
        Delay::Uniform {
            mean: 9.0,
            spread: 5.0
        }
    );
    assert_eq!(net.transitions[1].delay, Delay::Exponential { mean: 2.0 });

    let kinds: Vec<(&str, i64)> = net
        .arcs
        .iter()
        .map(|a| (a.kind.as_str(), a.weight))
        .collect();
    assert_eq!(
        kinds,
        [
            ("standard", 1),
            ("standard", 3),
            ("hold", 1),
            ("dynamic-priority", -1),
            ("information", 1)
        ]
    );
    // The hold arc starts at the reference place, which shares the storage's tokens.
    assert_eq!(net.arcs[2].place, PlaceId(2));
    assert_eq!(net.resolve(net.arcs[2].place), PlaceId(1));
    assert!(warnings.is_empty(), "{warnings:?}");
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn the_normal_law_is_petri_obj_model_paints_norm() {
    let text = r#"<pnml><net id="n"><transition id="t"><name><text>T</text></name>
            <toolspecific tool="PetriObjModel" version="2.8.1">
            <delayMeanValue>5.0</delayMeanValue><standardDeviation>1.5</standardDeviation>
            <distribution>norm</distribution>
            </toolspecific></transition></net></pnml>"#;
    let imported = from_pnml(text).unwrap();
    let normal = Delay::Normal {
        mean: 5.0,
        deviation: 1.5,
    };
    assert_eq!(imported.net.transitions[0].delay, normal);
    assert!(imported.warnings.is_empty());
    let written = to_pnml(&imported.net);
    assert!(
        written.contains("<distribution>norm</distribution>"),
        "{written}"
    );
    assert!(!written.contains("<delay>"), "{written}");
}

#[test]
fn laws_petri_obj_model_paint_lacks_are_kept_in_our_element() {
    let mut net = Net::new("laws");
    net.add_transition("Erlang", 0);
    net.add_transition("Table", 0);
    net.transitions[0].delay = Delay::Erlang {
        mean: 6.0,
        shape: 3,
    };
    net.transitions[1].delay = Delay::Empirical {
        points: vec![[1.0, 0.0], [2.0, 0.25], [4.0, 1.0]],
    };
    let written = to_pnml(&net);
    // PetriObjModelPaint reads a constant of the mean.
    assert!(
        written.contains("<delayMeanValue>6.0</delayMeanValue>"),
        "{written}"
    );
    let back = from_pnml(&written).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.net, net);
}

#[test]
fn nested_objects_are_pages_inside_pages_numbered_as_petri_obj_model_paint_wants() {
    let mut net = Net::new("Bank");
    let cashier = net.add_object("Cashier", 1);
    let bank = net.add_object("Bank", 0);
    let hall = net.add_object("Hall", 3);
    net.objects[cashier.0 as usize].parent = Some(hall);
    net.objects[hall.0 as usize].parent = Some(bank);
    let queue = net.add_place("Queue", 2);
    net.places[queue.0 as usize].object = Some(hall);
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(cashier);
    let reference = net.add_place("Queue", 0);
    net.places[reference.0 as usize].reference = Some(queue);
    net.places[reference.0 as usize].object = Some(cashier);
    net.add_input(reference, serve, 1, "standard");
    let free = net.add_place("Outside", 0);

    let text = to_pnml(&net);
    // Bank's page holds Hall's, which holds Cashier's; the free page is index 0.
    let doc = roxmltree::Document::parse(&text).unwrap();
    let page_of = |name: &str| {
        doc.descendants()
            .find(|n| n.has_tag_name("petriObject") && n.attribute("name") == Some(name))
            .and_then(|n| n.ancestors().find(|a| a.has_tag_name("page")))
            .unwrap()
    };
    let parent_page = |name: &str| {
        page_of(name)
            .ancestors()
            .skip(1)
            .find(|a| a.has_tag_name("page"))
            .map(|p| p.attribute("id").unwrap().to_owned())
    };
    assert_eq!(parent_page("Cashier"), Some("object3".to_owned()));
    assert_eq!(parent_page("Hall"), Some("object2".to_owned()));
    assert_eq!(parent_page("Bank"), None);
    let mut indices: Vec<String> = doc
        .descendants()
        .filter(|n| n.has_tag_name("petriObject"))
        .map(|n| n.attribute("index").unwrap().to_owned())
        .collect();
    indices.sort();
    assert_eq!(indices, ["0", "1", "2", "3"]);

    let back = from_pnml(&text).unwrap().net;
    assert_eq!(back.objects.len(), 3);
    assert_eq!(back.objects[0].name, "Cashier");
    assert_eq!(back.objects[0].parent, Some(ObjectId(2)));
    assert_eq!(back.objects[2].parent, Some(ObjectId(1)));
    assert_eq!(back.objects[1].parent, None);
    assert_eq!(back.objects[2].priority, 3);
    assert_eq!(back.object_path(ObjectId(0)), "Bank.Hall.Cashier");
    let place = |name: &str, reference: bool| {
        let i = (0..back.places.len())
            .find(|&i| {
                let p = PlaceId(u32::try_from(i).unwrap());
                back.place_name(p) == name && back.places[i].reference.is_some() == reference
            })
            .unwrap();
        &back.places[i]
    };
    assert_eq!(place("Queue", false).object, Some(ObjectId(2)));
    assert_eq!(place("Queue", true).object, Some(ObjectId(0)));
    assert_eq!(place("Outside", false).object, None);
    assert_eq!(back.transitions[0].object, Some(ObjectId(0)));
    let _ = free;
}

#[test]
fn probabilities_and_parameters_of_petri_obj_model_paint_are_read() {
    let text = r#"<pnml><net id="n"><name><text>n</text></name>
            <place id="p"><name><text>queue</text></name>
              <initialMarking><text>2</text></initialMarking>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <initialMarkingParameter>N</initialMarkingParameter>
              </toolspecific></place>
            <transition id="a"><name><text>A</text></name>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <timeDelay>3.0</timeDelay><distribution>exp</distribution>
                <probability>0.3</probability>
                <timeDelayParameter>mean</timeDelayParameter>
                <probabilityParameter>share</probabilityParameter>
              </toolspecific></transition>
            <transition id="b"><name><text>B</text></name></transition>
            <arc id="x" source="p" target="a"><inscription><text>1</text></inscription>
              <toolspecific tool="PetriObjModel" version="2.8.1">
                <multiplicityParameter>N</multiplicityParameter>
              </toolspecific></arc>
            </net></pnml>"#;
    let imported = from_pnml(text).unwrap();
    let net = &imported.net;
    assert_eq!(net.places[0].tokens_symbol.as_deref(), Some("N"));
    let a = &net.transitions[0];
    assert!((a.probability - 0.3).abs() < 1e-12);
    assert_eq!(a.symbols.delay.as_deref(), Some("mean"));
    assert_eq!(a.symbols.probability.as_deref(), Some("share"));
    assert!((net.transitions[1].probability - 1.0).abs() < 1e-12);
    assert_eq!(net.arcs[0].weight_symbol.as_deref(), Some("N"));
    // PetriObjModelPaint keeps no values: they start at the fields' own.
    let value = |name: &str| net.symbol(name).unwrap().value;
    assert!((value("N") - 2.0).abs() < 1e-12);
    assert!((value("mean") - 3.0).abs() < 1e-12);
    assert!((value("share") - 0.3).abs() < 1e-12);
    assert_eq!(imported.warnings.len(), 3, "{:?}", imported.warnings);
}

#[test]
fn an_unsupported_distribution_becomes_a_constant_with_a_warning() {
    let text = r#"<pnml><net id="n"><transition id="t"><name><text>T</text></name>
            <toolspecific tool="PetriObjModel" version="2.8.1">
            <delayMeanValue>4.0</delayMeanValue><distribution>gamma</distribution>
            </toolspecific></transition></net></pnml>"#;
    let imported = from_pnml(text).unwrap();
    assert_eq!(
        imported.net.transitions[0].delay,
        Delay::Constant { value: 4.0 }
    );
    assert_eq!(imported.warnings.len(), 1);
}
