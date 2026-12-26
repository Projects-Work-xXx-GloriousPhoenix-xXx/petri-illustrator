//! Names of a net as names of Rust.

/// Words that cannot name a variable: Rust's own and those the function uses.
const TAKEN: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "net", "override", "p", "priv",
    "pub", "ref", "return", "self", "static", "struct", "super", "t", "trait", "true", "try",
    "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield", "_",
];

/// The words of `text`: runs of letters and digits, in small letters, parted at capitals too.
fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut small = false;
    for c in text.chars() {
        let letter = c.is_alphabetic() || c.is_ascii_digit();
        if !letter || (small && c.is_uppercase()) {
            words.push(String::new());
        }
        if letter && let Some(word) = words.last_mut() {
            word.extend(c.to_lowercase());
        }
        small = c.is_lowercase() || c.is_ascii_digit();
    }
    words.retain(|w| !w.is_empty());
    words
}

/// `text` as the name of a variable, or `other` if nothing of it can be in one.
pub(super) fn snake(text: &str, other: &str) -> String {
    let name = words(text).join("_");
    match name.chars().next() {
        None => other.to_owned(),
        Some(c) if c.is_ascii_digit() => format!("{other}_{name}"),
        Some(_) => name,
    }
}

/// `text` as the name of a type.
pub(super) fn camel(text: &str) -> String {
    let name: String = (words(text).iter())
        .flat_map(|w| {
            let mut letters = w.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect::<Vec<char>>()
        })
        .collect();
    let imported = [
        "Delay",
        "Net",
        "ObjectId",
        "PlaceId",
        "TransitionId",
        "Some",
        "Self",
    ];
    if name.is_empty() || name.starts_with(char::is_numeric) || imported.contains(&name.as_str()) {
        format!("Object{name}")
    } else {
        name
    }
}

/// Names given so far, all different.
#[derive(Default)]
pub(super) struct Names(Vec<String>);

impl Names {
    pub(super) fn give(&mut self, name: String) -> String {
        let mut free = name.clone();
        let mut n = 2;
        while TAKEN.contains(&free.as_str()) || self.0.contains(&free) {
            free = format!("{name}_{n}");
            n += 1;
        }
        self.0.push(free.clone());
        free
    }
}
