//! Tests of [`super`].

use crate::app::App;
use crate::mcp_tools::tests::call;
use crate::repeats::tests::{meaning, shop};
use serde_json::{Value, json};

/// Source → Make (2 h) → Done → Pack (1 h) → Out, with one part to make from.
fn made() -> App {
    let mut app = App::default();
    call(
            &mut app,
            "edit_model",
            json!({ "operations": [
                { "op": "add_place", "key": "$s", "name": "Source", "tokens": 5, "x": 0, "y": 0 },
                { "op": "add_place", "key": "$d", "name": "Done", "x": 200, "y": 0 },
                { "op": "add_place", "key": "$o", "name": "Out", "x": 400, "y": 0 },
                { "op": "add_transition", "key": "$m", "name": "Make", "x": 100, "y": 0, "delay": 2, "channels": 1 },
                { "op": "add_transition", "key": "$p", "name": "Pack", "x": 300, "y": 0, "delay": 1, "channels": 1 },
                { "op": "add_arc", "from": "$s", "to": "$m" },
                { "op": "add_arc", "from": "$m", "to": "$d" },
                { "op": "add_arc", "from": "$d", "to": "$p", "weight": 2 },
                { "op": "add_arc", "from": "$p", "to": "$o" },
            ] }),
        )
        .unwrap();
    app
}

#[test]
fn a_simulation_stops_when_a_condition_comes_true() {
    let mut app = made();
    let packed = json!({ "what": "ended", "of": "Pack", "is": ">=", "value": 2 });
    let run = |app: &mut App, until: Value, runs: u32| {
        call(
            app,
            "simulate_model",
            json!({ "time": 100, "until": until, "runs": runs }),
        )
    };
    // Four made at 8, packed at 9.
    let result = run(&mut app, packed.clone(), 1).unwrap();
    assert_eq!(
        result["until"],
        json!({ "came_true_in_runs": 1, "at": 9.0 })
    );
    assert_eq!(result["places"][2]["tokens_at_end"], 2);
    let result = run(&mut app, packed.clone(), 3).unwrap();
    assert_eq!(result["until"]["at"], json!({ "mean": 9.0, "sd": 0.0 }));
    // Never: the run ends at its time.
    let never =
        json!({ "all": [packed, { "what": "tokens", "of": "Out", "is": ">", "value": 9 }] });
    let result = run(&mut app, never, 1).unwrap();
    assert_eq!(result["until"], json!({ "came_true_in_runs": 0 }));
    // True from the start.
    let start = json!({ "what": "tokens", "of": "Source", "is": "=", "value": 5 });
    assert_eq!(run(&mut app, start, 1).unwrap()["until"]["at"], 0.0);
    for (wrong, why) in [
        (
            json!({ "what": "tokens", "of": "Nowhere", "is": "=", "value": 1 }),
            "Nowhere",
        ),
        (
            json!({ "what": "ended", "of": "Out", "is": "=", "value": 1 }),
            "transition",
        ),
        (json!({ "what": "time", "is": "~", "value": 1 }), "sign"),
        (json!({ "any": [] }), "not empty"),
        (json!("saved"), "no condition saved"),
    ] {
        let error = run(&mut app, wrong, 1).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn a_condition_is_kept_with_the_net() {
    let mut app = made();
    let condition = json!({ "any": [
            { "what": "tokens", "of": "p1", "is": ">=", "value": 2.0 },
            { "all": [
                { "what": "time", "is": ">", "value": 50.0 },
                { "what": "ended", "of": "t1", "is": "!=", "value": 0.0 },
            ] },
        ] });
    let set = |app: &mut App, c: &Value| {
        let ops = json!({ "operations": [{ "op": "set_stop_condition", "condition": c }] });
        call(app, "edit_model", ops).unwrap();
    };
    set(&mut app, &condition);
    let model = call(&mut app, "get_model", json!({})).unwrap();
    assert_eq!(model["stop_when"], condition);
    let args = json!({ "time": 100, "until": "saved" });
    let run = call(&mut app, "simulate_model", args).unwrap();
    assert_eq!(run["until"]["at"], 4.0);
    set(&mut app, &Value::Null);
    assert!(app.document().stop_when.is_empty());
}

#[test]
fn the_tree_tells_of_deadlocks_and_unbounded_places() {
    let mut app = made();
    let tree = call(&mut app, "reachability_tree", json!({})).unwrap();
    assert_eq!(tree["whole"], true);
    // The odd part is left: one end.
    let dead: Vec<_> = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["dead"] == true)
        .collect();
    assert_eq!(dead.len(), tree["dead"].as_array().unwrap().len());
    assert!(
        dead.iter()
            .all(|n| n["marking"] == json!({ "p1": 1, "p2": 2 }))
    );
    assert_eq!(tree["places"]["p1"]["most_tokens"], 5);
    assert_eq!(tree["transitions"]["t1"]["fires"], true);
    assert_eq!(tree["nodes"][1]["by"], "t0");
    // Cut short, it says so.
    let args = json!({ "most": 3, "summary": true });
    let short = call(&mut app, "reachability_tree", args).unwrap();
    assert_eq!(short["whole"], false);
    assert!(short.get("nodes").is_none() && short["note"].is_string());
    // Arrivals without end.
    let ops = json!({ "operations": [{ "op": "add_arc", "from": "Make", "to": "Source" }] });
    call(&mut app, "edit_model", ops).unwrap();
    let tree = call(&mut app, "reachability_tree", json!({})).unwrap();
    assert_eq!(tree["places"]["p1"]["most_tokens"], "ω");
}

#[test]
fn repeats_become_objects_in_one_step() {
    let mut app = App::default();
    app.load_new(shop(3));
    let before = meaning(&app.net);
    let items = json!(["Serve 2", "Free 2"]);
    let found = call(&mut app, "find_repeats", json!({ "items": items })).unwrap();
    assert_eq!(found["parts"].as_array().unwrap().len(), 3);
    assert_eq!(found["parts"][1]["sample"], true);
    assert_eq!(found["parameters"], json!(["Serve: delay", "Free: tokens"]));
    assert_eq!(found["sample_places_outside"], json!(["p1", "p2"]));
    assert!(app.net.objects.is_empty(), "nothing changed yet");

    let refuse = |app: &mut App, leave: Value| {
        call(
            app,
            "make_repeats",
            json!({ "items": items, "leave": leave }),
        )
        .unwrap_err()
    };
    assert!(refuse(&mut app, json!([2])).contains("itself"));
    assert!(refuse(&mut app, json!([4])).contains("there are 3"));
    assert!(app.net.objects.is_empty());

    let args = json!({
        "items": items, "name": "Cashier", "leave": [3],
        "expected_revision": found["revision"],
    });
    let made = call(&mut app, "make_repeats", args).unwrap();
    assert_eq!(made["template"], "Cashier");
    assert_eq!(made["objects"].as_array().unwrap().len(), 2);
    assert_eq!(meaning(&app.net), before);
    let renamed = made["renamed"].as_array().unwrap();
    assert_eq!(renamed.len(), 4, "{made}");
    let serve = renamed.iter().find(|r| r["was"] == "Serve 2").unwrap();
    assert_eq!(serve["name"], "Cashier 2.Serve");
    assert_eq!(app.net.transitions[2].name, "Serve");
    assert_eq!(serve["id"], "t2");
    let code = call(&mut app, "object_code", json!({ "object": "Cashier 1" })).unwrap();
    assert!(code["code"].as_str().unwrap().contains("fn "));
    call(&mut app, "undo_model", json!({})).unwrap();
    assert!(app.net.objects.is_empty());
    assert_eq!(meaning(&app.net), before);

    let queue = call(&mut app, "find_repeats", json!({ "items": ["Queue"] })).unwrap_err();
    assert!(queue.contains("transitions"), "{queue}");
}

#[test]
fn scripts_may_call_them() {
    let mut app = made();
    let script = "tool(\"reachability_tree\", #{summary: true}).dead.len() + \
                      tool(\"find_repeats\", #{items: [\"Make\"]}).parts.len()";
    let result = call(&mut app, "run_script", json!({ "script": script })).unwrap();
    assert!(result["result"].as_i64().unwrap_or(0) >= 2, "{result}");
}
