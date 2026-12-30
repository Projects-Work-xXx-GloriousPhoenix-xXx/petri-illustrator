//! Scripts of `run_script`.

use super::super::catalog::exists;
use super::{built, call};
use crate::app::App;
use serde_json::json;

#[test]
fn a_script_makes_many_calls_as_one_undo_step() {
    let mut app = built();
    let before = app.document();
    let places = before.places.len();
    let answer = call(
        &mut app,
        "run_script",
        json!({ "script": r#"
                for i in 1..=4 {
                    edit([#{ op: "add_place", name: `Spare ${i}`, x: i * 100, y: 400 }]);
                }
                let m = get_model();
                print(`places: ${m.places.len()}`);
                m.places.len()
            "# }),
    )
    .unwrap();
    assert_eq!(answer["result"], json!(places + 4));
    assert_eq!(
        answer["printed"],
        json!([format!("places: {}", places + 4)])
    );
    assert_eq!(answer["calls"], 5);
    assert_eq!(app.document().places.len(), places + 4);
    let undone = call(&mut app, "undo_model", json!({})).unwrap();
    assert_eq!(undone["steps"], 1);
    assert_eq!(app.document(), before);
}

#[test]
fn a_failing_script_changes_nothing_and_says_where() {
    let mut app = built();
    let before = app.document();
    let err = call(
            &mut app,
            "run_script",
            json!({ "script": "edit([#{ op: \"add_place\", name: \"X\", x: 0, y: 500 }]);\nprint(\"one\");\nedit([#{ op: \"remove\", items: [\"p99\"] }]);" }),
        )
        .unwrap_err();
    assert!(err.contains("edit_model"), "{err}");
    assert!(err.contains("line 3"), "{err}");
    assert!(err.contains("Nothing was changed"), "{err}");
    assert!(err.contains("It printed: one"), "{err}");
    assert_eq!(err.matches("Nothing was changed").count(), 1, "{err}");
    assert_eq!(app.document(), before);
    // The step before the script is still the last one.
    let undone = call(&mut app, "undo_model", json!({})).unwrap();
    assert_eq!(undone["steps"], 1);
    assert_ne!(app.document(), before);
    // A script that does not parse changes nothing either.
    let err = call(&mut app, "run_script", json!({ "script": "let = ;" })).unwrap_err();
    assert!(err.contains("Nothing was changed"), "{err}");
}

#[test]
fn a_script_may_not_touch_files_or_run_for_ever() {
    let mut app = built();
    let before = app.document();
    for tool in [
        "save_model",
        "open_model",
        "render_model",
        "undo_model",
        "run_script",
    ] {
        let err = call(
            &mut app,
            "run_script",
            json!({ "script": format!("tool(\"{tool}\", #{{}})") }),
        )
        .unwrap_err();
        assert!(
            err.contains("cannot be called from a script"),
            "{tool}: {err}"
        );
    }
    let err = call(&mut app, "run_script", json!({ "script": "loop {}" })).unwrap_err();
    assert!(err.to_lowercase().contains("operations"), "{err}");
    assert_eq!(app.document(), before);
}

#[test]
fn a_script_returns_only_what_it_picks_from_a_simulation() {
    let mut app = built();
    let answer = call(
        &mut app,
        "run_script",
        json!({ "script": r#"
                let s = simulate_model(#{ time: 200.0, seed: 1 });
                s.places.filter(|p| p.name.ends_with("Queue")).map(|p| p.max_tokens)
            "# }),
    )
    .unwrap();
    // Only the queue's largest length comes back, not the whole statistics.
    let picked = answer["result"].as_array().unwrap();
    assert_eq!(picked.len(), 1, "{answer}");
    assert!(picked[0].is_number(), "{answer}");
    assert!(exists("run_script"));
}

#[test]
fn the_example_of_the_script_tool_runs() {
    let mut app = App::default();
    let example = crate::mcp_script::DESCRIPTION
        .split_once("Example: ")
        .unwrap()
        .1;
    let answer = call(&mut app, "run_script", json!({ "script": example })).unwrap();
    assert!(answer["result"].is_array(), "{answer}");
    assert_eq!(app.document().transitions.len(), 3);
}

#[test]
fn a_script_error_about_a_reserved_word_says_what_to_do() {
    let mut app = built();
    // The word after a constant, after a computed value and as the first key.
    for keys in [
        "time: 10, until: 1",
        "time: 5 + get_model().revision, until: 1",
        "until: 1",
    ] {
        let script = format!("simulate_model(#{{ {keys} }})");
        let err = call(&mut app, "run_script", json!({ "script": script })).unwrap_err();
        assert!(err.contains("goes in quotes"), "{keys}: {err}");
    }
}
