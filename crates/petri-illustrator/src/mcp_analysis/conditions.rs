//! Conditions to stop a run at, as the tools write and read them.

use crate::diagram;
use crate::diagram::Node;
use crate::mcp_tools::{Batch, required, text};
use petri_core::{Condition, Direction, Group, Measure, Net, OfColour, Quantity, Sign, Test};
use serde_json::{Value, json};

/// How a condition is written, for the descriptions of the tools.
pub(crate) const CONDITION: &str = "A comparison {\"what\": \"tokens\", \"of\": place, \"is\": \
\">=\", \"value\": 3}, {\"what\": \"ended\", \"of\": transition, ...} (how many of its firings \
have ended), {\"what\": \"firing\", \"of\": transition, ...} (how many are in progress now) or \
{\"what\": \"time\", ...}; `than` in place of `value` compares with another of them, not the \
time: {\"what\": \"tokens\", \"of\": place, \"colour\": \"red\", \"is\": \">=\", \"than\": {\"what\": \
\"tokens\", \"of\": place, \"colour\": \"blue\"}}; `colour`, the name of a token colour or \"plain\", \
counts only the tokens of that colour, or the firings with them (of a transition that takes any \
colour); `is` is one of >=, <=, =, !=, >, <. Or a group of \
conditions, groups among them: {\"all\": [...]} or {\"any\": [...]}.";

fn sign(s: &str) -> Result<Sign, String> {
    Ok(match s {
        ">=" | "≥" => Sign::AtLeast,
        "<=" | "≤" => Sign::AtMost,
        "=" | "==" => Sign::Equal,
        "!=" | "≠" => Sign::NotEqual,
        ">" => Sign::More,
        "<" => Sign::Less,
        other => return Err(format!("unknown sign `{other}`: >=, <=, =, !=, > or <")),
    })
}

/// The sign as [`sign`] reads it.
fn sign_text(s: Sign) -> &'static str {
    match s {
        Sign::AtLeast => ">=",
        Sign::AtMost => "<=",
        Sign::Equal => "=",
        Sign::NotEqual => "!=",
        Sign::More => ">",
        Sign::Less => "<",
    }
}

/// The `colour` of a comparison: tokens, or firings, of that colour only.
fn colour(v: &Value, what: Quantity, net: &Net) -> Result<OfColour, String> {
    let Some(name) = text(v, "colour") else {
        return Ok(OfColour::All);
    };
    match what {
        Quantity::Tokens(_) => {}
        Quantity::Ended(t) | Quantity::Firing(t)
            if (net.arcs.iter())
                .any(|a| a.transition == t && a.direction == Direction::Input && a.colours.any) => {
        }
        Quantity::Ended(_) | Quantity::Firing(_) => {
            return Err(
                "`colour` of firings needs a transition that takes tokens of any colour".to_owned(),
            );
        }
        Quantity::Unset | Quantity::Time => return Err("the time has no `colour`".to_owned()),
    }
    if net.colour(name).is_some() {
        Ok(OfColour::Colour(name.to_owned()))
    } else if name == "plain" {
        Ok(OfColour::Plain)
    } else {
        Err(format!("the net has no token colour `{name}`"))
    }
}

/// What a side of a comparison looks at.
fn measure(v: &Value, net: &Net, batch: &Batch) -> Result<Measure, String> {
    let kind = required(v, "what")?;
    let what = match kind {
        "time" => Quantity::Time,
        "tokens" => {
            let place = diagram::place_id(batch.place(net, required(v, "of")?)?);
            Quantity::Tokens(net.resolve(place))
        }
        "ended" | "firing" => match batch.item(net, required(v, "of")?)?.node() {
            Some(Node::Transition(t)) if kind == "ended" => Quantity::Ended(t),
            Some(Node::Transition(t)) => Quantity::Firing(t),
            _ => return Err(format!("`of` of `{kind}` must be a transition")),
        },
        other => {
            return Err(format!(
                "unknown quantity `{other}`: tokens, ended, firing or time (or a group: all, any)"
            ));
        }
    };
    let colour = colour(v, what, net)?;
    Ok(Measure { what, colour })
}

/// A side of a comparison as [`measure`] reads it.
fn describe_measure(side: &Measure) -> Value {
    let (what, of) = match side.what {
        Quantity::Unset => ("unset", None),
        Quantity::Time => ("time", None),
        Quantity::Tokens(p) => ("tokens", Some(format!("p{}", p.0))),
        Quantity::Ended(t) => ("ended", Some(format!("t{}", t.0))),
        Quantity::Firing(t) => ("firing", Some(format!("t{}", t.0))),
    };
    let mut v = json!({ "what": what });
    if let Some(of) = of {
        v["of"] = json!(of);
    }
    match &side.colour {
        OfColour::All => {}
        OfColour::Plain => v["colour"] = json!("plain"),
        OfColour::Colour(name) => v["colour"] = json!(name),
    }
    v
}

fn condition(v: &Value, net: &Net, batch: &Batch) -> Result<Condition, String> {
    for (field, any) in [("all", false), ("any", true)] {
        if let Some(list) = v.get(field) {
            let of = list
                .as_array()
                .filter(|l| !l.is_empty())
                .ok_or_else(|| format!("`{field}` must be a list of conditions, not empty"))?
                .iter()
                .map(|c| condition(c, net, batch))
                .collect::<Result<_, _>>()?;
            return Ok(Condition::Group(Group { any, of }));
        }
    }
    let left = measure(v, net, batch)?;
    let sign = sign(required(v, "is")?)?;
    if let Some(than) = v.get("than").filter(|than| !than.is_null()) {
        let than = measure(than, net, batch)?;
        if [&left, &than]
            .iter()
            .any(|side| side.what == Quantity::Time)
        {
            return Err("the time is compared with a number only: give `value`".to_owned());
        }
        return Ok(Condition::Test(Test {
            left,
            sign,
            value: 0.0,
            than: Some(than),
        }));
    }
    let value = v
        .get("value")
        .and_then(Value::as_f64)
        .ok_or("a condition needs a number in `value`, or in `than` what to compare with")?;
    Ok(Condition::Test(Test {
        left,
        sign,
        value,
        than: None,
    }))
}

/// Reads a condition (see [`CONDITION`]); null is no condition.
pub(crate) fn stop_condition(v: &Value, net: &Net, batch: &Batch) -> Result<Group, String> {
    if v.is_null() {
        return Ok(Group::default());
    }
    Ok(match condition(v, net, batch)? {
        Condition::Group(group) => group,
        test @ Condition::Test(_) => Group {
            any: false,
            of: vec![test],
        },
    })
}

/// The condition as [`stop_condition`] reads it; null if there is none.
pub(crate) fn describe_condition(group: &Group) -> Value {
    if group.is_empty() {
        return Value::Null;
    }
    let of: Vec<Value> = (group.of.iter())
        .map(|c| match c {
            Condition::Group(g) => describe_condition(g),
            Condition::Test(test) => {
                let mut v = describe_measure(&test.left);
                v["is"] = json!(sign_text(test.sign));
                match &test.than {
                    Some(than) => v["than"] = describe_measure(than),
                    None => v["value"] = json!(test.value),
                }
                v
            }
        })
        .collect();
    json!({ if group.any { "any" } else { "all" }: of })
}

/// The condition a run is to stop at: given in the call, or `saved` with the net.
pub(crate) fn until(args: &Value, net: &Net) -> Result<Option<Group>, String> {
    let group = match args.get("until") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s == "saved" => {
            if net.stop_when.is_empty() {
                return Err("the net has no condition saved: give one in `until`".to_owned());
            }
            net.stop_when.clone()
        }
        Some(v) => stop_condition(v, net, &Batch::new(net, false))?,
    };
    if !group.is_complete() {
        return Err("the condition is not complete: some comparison has nothing chosen".to_owned());
    }
    Ok(Some(group))
}
