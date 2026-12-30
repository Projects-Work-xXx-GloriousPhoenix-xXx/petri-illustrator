//! Tables of numbers as files that spreadsheets open.

use crate::i18n::{Language, language};
use std::fmt::Write;

/// The table as text: with the decimal comma and the semicolon where the language of the
/// interface has them, as spreadsheets there read it.
fn csv(head: &[String], rows: &[Vec<f64>], comma: bool) -> String {
    let between = if comma { ";" } else { "," };
    let title = |t: &String| format!("\"{}\"", t.replace('"', "\"\""));
    // The mark at the start tells that it is UTF-8.
    let mut text = String::from("\u{feff}");
    text += &head.iter().map(title).collect::<Vec<_>>().join(between);
    text += "\r\n";
    for row in rows {
        let cells: Vec<String> = (row.iter())
            .map(|v| {
                let cell = if v.is_finite() {
                    v.to_string()
                } else {
                    String::new()
                };
                if comma { cell.replace('.', ",") } else { cell }
            })
            .collect();
        let _ = write!(text, "{}\r\n", cells.join(between));
    }
    text
}

/// Asks for a file and writes the table there; `None` if the user changed their mind.
pub(crate) fn save(
    name: &str,
    head: &[String],
    rows: &[Vec<f64>],
) -> Option<Result<std::path::PathBuf, String>> {
    let path = rfd::FileDialog::new()
        .add_filter("CSV", &["csv"])
        .set_file_name(crate::export::file_name(&[name], "csv"))
        .save_file()?;
    let point = matches!(
        language(),
        Language::English | Language::Japanese | Language::Chinese
    );
    let result = std::fs::write(&path, csv(head, rows, !point));
    Some(result.map(|()| path).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_written_as_spreadsheets_there_read_it() {
        let head = ["n".to_owned(), "a \"b\"; c".to_owned()];
        let rows = [vec![1.0, 2.5], vec![2.0, f64::NAN]];
        let point = "\u{feff}\"n\",\"a \"\"b\"\"; c\"\r\n1,2.5\r\n2,\r\n";
        assert_eq!(csv(&head, &rows, false), point);
        assert!(csv(&head, &rows, true).ends_with("1;2,5\r\n2;\r\n"));
    }
}
