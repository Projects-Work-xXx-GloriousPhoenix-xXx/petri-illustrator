//! Tests of `run_series`.

use super::{call, rev};
use crate::app::App;
use serde_json::{Value, json};

#[test]
fn a_series_compares_the_values_of_a_parameter() {
    let mut app = App::default();
    let r = rev(&app);
    let ops = json!([
        { "op": "add_place", "key": "$q", "name": "Queue", "tokens": 1, "x": 0, "y": 0 },
        { "op": "add_transition", "key": "$s", "name": "Serve", "x": 100, "y": 0, "delay": { "law": "exponential", "mean": 1.0 } },
        { "op": "add_place", "key": "$f", "name": "Rest", "x": 200, "y": 0 },
        { "op": "add_transition", "key": "$b", "name": "Back", "x": 100, "y": 100, "delay": { "law": "exponential", "mean": 1.0 } },
        { "op": "add_arc", "from": "$q", "to": "$s" },
        { "op": "add_arc", "from": "$s", "to": "$f" },
        { "op": "add_arc", "from": "$f", "to": "$b" },
        { "op": "add_arc", "from": "$b", "to": "$q" },
    ]);
    call(
        &mut app,
        "edit_model",
        json!({ "expected_revision": r, "operations": ops }),
    )
    .unwrap();
    app.net.symbols.push(petri_core::Symbol {
        name: "mean".into(),
        value: 1.0,
    });
    app.net.transitions[0].symbols.delay = Some("mean".into());
    let before = app.document();

    let args = json!({ "parameter": "mean", "from": 1, "to": 3, "step": 1, "time": 3000, "runs": 8, "items": ["Serve", "p1"] });
    let found = call(&mut app, "run_series", args).unwrap();
    let results = found["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    for (row, mean) in results.iter().zip([1.0, 2.0, 3.0]) {
        assert_eq!(row["value"], json!(mean));
        assert_eq!(row["places"][0]["name"], "Rest");
        let busy = &row["transitions"][0]["busy"];
        let (of, error) = (
            busy["mean"].as_f64().unwrap(),
            busy["error"].as_f64().unwrap(),
        );
        assert!((of - mean / (mean + 1.0)).abs() < 3.0 * error, "{busy}");
    }
    assert_eq!(app.document(), before);

    // Of an object ×N, by a parameter; without one, a mistake is told of.
    let plain = app.net.clone();
    app.net.symbols.push(petri_core::Symbol {
        name: "n".into(),
        value: 2.0,
    });
    let made = json!([{ "op": "add_object", "name": "Pair", "members": ["Queue", "Serve", "Rest", "Back"], "bind": { "count": "n" } }]);
    let r = rev(&app);
    let args = json!({ "expected_revision": r, "operations": made });
    call(&mut app, "edit_model", args).unwrap();
    assert_eq!(app.net.objects[0].count, 2);
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["objects"][0]["bind"]["count"], "n");
    let args =
        json!({ "parameter": "n", "values": [1, 4], "time": 300, "runs": 4, "items": ["t0"] });
    let found = call(&mut app, "run_series", args).unwrap();
    let of = |i: usize| {
        let row = &found["results"][i]["transitions"][0];
        [&row["busy"]["mean"], &row["one_copy"]["busy"]["mean"]].map(|v| v.as_f64().unwrap())
    };
    let ([one, same], [four, each]) = (of(0), of(1));
    assert!(one == same && (four / 4.0 - each).abs() < 1e-3 && four > 2.0 * one);
    let r = rev(&app);
    let free = json!([{ "op": "update", "item": "o0", "bind": { "count": null }, "count": 1 }]);
    let args = json!({ "expected_revision": r, "operations": free });
    call(&mut app, "edit_model", args).unwrap();
    let find = json!({ "extreme": "least", "quantity": "busy", "of": "t0", "one_copy": true });
    let args = json!({ "parameter": "mean", "values": [1, 2], "time": 10, "find": find });
    assert!(call(&mut app, "run_series", args).is_err());
    app.net = plain;

    // The slower it serves, the more of the time it is busy.
    let args = json!({
        "parameters": [{ "name": "mean", "from": 1, "to": 3, "step": 1 }],
        "find": { "extreme": "greatest", "quantity": "busy", "of": "Serve", "rounds": 1, "runs": 12 },
        "time": 2000,
    });
    let answer = call(&mut app, "run_series", args).unwrap();
    let found = &answer["found"];
    assert_eq!(found["values"], json!({ "mean": 3.0 }), "{answer}");
    assert_eq!(
        (&found["runs"], &found["last_steps"]),
        (&json!(12), &json!([0.5]))
    );
    assert_eq!(found["at_the_end_of_the_values"], true);
    assert!((found["of"]["mean"].as_f64().unwrap() - 0.75).abs() < 0.05);
    let at: Vec<f64> = (answer["results"].as_array().unwrap().iter())
        .map(|row| row["values"]["mean"].as_f64().unwrap())
        .collect();
    assert_eq!(at, [1.0, 2.0, 2.5, 3.0]);

    let mut fails = |args: Value| call(&mut app, "run_series", args).unwrap_err();
    let unknown = fails(json!({ "parameter": "x", "values": [1], "time": 1 }));
    assert!(unknown.contains("it has: mean"), "{unknown}");
    let wrong = fails(json!({ "parameter": "mean", "values": [1, -1], "time": 1 }));
    assert!(wrong.starts_with("with mean = -1: "), "{wrong}");
    assert!(fails(json!({ "parameter": "mean", "time": 1 })).contains("`from`"));
    assert!(fails(json!({ "time": 1, "items": ["Nothing"] })).contains("Nothing"));
    let find = json!({ "extreme": "least", "quantity": "empty", "of": "Nowhere" });
    let nowhere = fails(json!({ "parameter": "mean", "values": [1], "time": 1, "find": find }));
    assert!(nowhere.contains("must be a place"), "{nowhere}");
    let twice = json!([{ "name": "mean", "values": [1] }, { "name": "mean", "values": [2] }]);
    assert!(fails(json!({ "parameters": twice, "time": 1 })).contains("different"));
}
