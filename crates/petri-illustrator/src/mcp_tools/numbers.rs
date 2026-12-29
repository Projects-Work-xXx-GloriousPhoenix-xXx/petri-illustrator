//! Tokens with a number, as the assistant's tools give and take them.

use super::batch::Batch;
use super::fields::{number, parse_delay};
use crate::diagram::place_id;
use petri_core::{Arc, Net, NumberSource, PerUnit, Place, PlaceId, Transition};
use serde_json::{Value, json};

/// `numbers` of a place: whether its tokens have a number each.
pub(super) fn place(op: &Value, place: &mut Place) -> Result<(), String> {
    let Some(given) = op.get("numbers") else {
        return Ok(());
    };
    if place.reference.is_some() && !given.is_null() {
        return Err("a reference place: `numbers` is of the place it stands for".to_owned());
    }
    place.numbers = serde_json::from_value(given.clone()).map_err(|_| {
        "`numbers`: {first: arrival, smallest or largest, initial: [5, 12]}, or null".to_owned()
    })?;
    Ok(())
}

/// The place `of` of `given`, if it names one.
fn source(net: &Net, batch: &Batch, given: &Value) -> Result<Option<PlaceId>, String> {
    match given.get("of") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => Ok(Some(place_id(batch.place(net, name)?))),
        Some(_) => Err("`of` is a place".to_owned()),
    }
}

/// `per_unit` of a transition and `number` of an arc: what `op` says of transition or arc `i`.
pub(super) fn transition(net: &mut Net, batch: &Batch, op: &Value, i: usize) -> Result<(), String> {
    let per_unit = match op.get("per_unit") {
        None => return Ok(()),
        Some(Value::Null) => None,
        Some(given) => {
            let factor = match given {
                Value::Number(n) => n.as_f64(),
                given => number(given, "factor")?,
            };
            Some(PerUnit {
                factor: factor.ok_or("`per_unit`: {factor, of?: a place}, or null")?,
                of: source(net, batch, given)?,
            })
        }
    };
    net.transitions[i].per_unit = per_unit;
    Ok(())
}

pub(super) fn arc(net: &mut Net, batch: &Batch, op: &Value, i: usize) -> Result<(), String> {
    let from = match op.get("number") {
        None => return Ok(()),
        Some(Value::Null) => None,
        Some(given) => match given.get("law") {
            // The law itself may be written in place of {law: ...}.
            Some(Value::String(_)) => Some(NumberSource::Law(parse_delay(given)?)),
            Some(law) => Some(NumberSource::Law(parse_delay(law)?)),
            None => Some(NumberSource::Of(
                source(net, batch, given)?.ok_or("`number`: {of: a place}, {law: ...}, or null")?,
            )),
        },
    };
    if from.is_some() && net.arcs[i].direction == petri_core::Direction::Input {
        return Err("`number` is of an output arc: what number the tokens it puts have".to_owned());
    }
    net.arcs[i].number = from;
    Ok(())
}

pub(super) fn describe_place(place: &Place, v: &mut Value) {
    if let Some(numbers) = &place.numbers {
        v["numbers"] = json!(numbers);
    }
}

pub(super) fn describe_transition(transition: &Transition, v: &mut Value) {
    if let Some(per_unit) = &transition.per_unit {
        v["per_unit"] = json!({ "factor": per_unit.factor });
        if let Some(p) = per_unit.of {
            v["per_unit"]["of"] = json!(format!("p{}", p.0));
        }
    }
}

pub(super) fn describe_arc(arc: &Arc, v: &mut Value) {
    match &arc.number {
        Some(NumberSource::Of(p)) => v["number"] = json!({ "of": format!("p{}", p.0) }),
        Some(NumberSource::Law(law)) => v["number"] = json!({ "law": law }),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::mcp_tools::tests::{call, rev};
    use serde_json::json;

    #[test]
    fn numbers_are_set_and_read_back() {
        let mut app = App::default();
        let r = rev(&app);
        let edit = json!({ "expected_revision": r, "operations": [
            { "op": "add_place", "key": "$q", "tokens": 2, "x": 0, "y": 0,
              "numbers": { "first": "smallest", "initial": [500, 200] } },
            { "op": "add_place", "key": "$d", "x": 200, "y": 0, "numbers": {} },
            { "op": "add_transition", "key": "$t", "x": 100, "y": 0,
              "per_unit": { "factor": 0.5, "of": "$q" } },
            { "op": "add_arc", "from": "$q", "to": "$t" },
            { "op": "add_arc", "key": "$a", "from": "$t", "to": "$d", "number": { "of": "$q" } },
        ]});
        call(&mut app, "edit_model", edit).unwrap();
        let q = &app.net.places[0].numbers;
        assert_eq!(q.as_ref().unwrap().initial, [500.0, 200.0]);
        let of = Some(petri_core::PlaceId(0));
        assert_eq!(app.net.transitions[0].per_unit.as_ref().unwrap().of, of);
        let r = rev(&app);
        let law = json!({ "expected_revision": r, "operations": [
            { "op": "update", "item": "a1", "number": { "law": { "law": "constant", "value": 3 } } },
        ]});
        call(&mut app, "edit_model", law).unwrap();
        let read = format!("{:?}", call(&mut app, "get_model", json!({})).unwrap());
        assert!(
            read.contains("per_unit") && read.contains("smallest"),
            "{read}"
        );
        let r = rev(&app);
        let wrong = json!({ "expected_revision": r, "operations": [{ "op": "update", "item": "a0", "number": { "of": "p0" } }] });
        assert!(call(&mut app, "edit_model", wrong).is_err());
    }
}
