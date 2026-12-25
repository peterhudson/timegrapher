//! Text put into a CSV file or onto the clipboard as a table: the one
//! field quoter every table writer uses, so a watch named "Pepsi, 1972"
//! or a note holding a quote stays in its own column.

/// `s` as one field of a line split by `sep` (a comma for a CSV file, a
/// tab for the clipboard): quoted where it holds `sep`, a double quote or
/// a line break, with each double quote doubled inside the quotes
/// (RFC 4180); otherwise as it is. Text a spreadsheet would run as a
/// formula ([`runs_as_a_formula`]) has a `'` put before it, after each
/// semicolon and line break too: a spreadsheet may split the file at
/// semicolons, and one that splits only there does not heed the quotes
/// (#3834, #3893).
pub fn field(s: &str, sep: char) -> String {
    let mut text = String::with_capacity(s.len() + 2);
    for part in s.split_inclusive([';', '\n', '\r']) {
        // A blank line after a line break is an empty row, no formula.
        let blank = text.ends_with(['\n', '\r']) && part.starts_with(['\n', '\r']);
        if !blank && runs_as_a_formula(part.trim_end_matches(';').trim_start_matches('"')) {
            text.push('\'');
        }
        text.push_str(part);
    }
    if text.contains([sep, '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// Whether a spreadsheet may take `s` as a formula: it starts with one of
/// the characters OWASP lists for CSV injection and is not a number, so a
/// watch named `=1+1` is and a rate of `-4.2` is not (#3808).
fn runs_as_a_formula(s: &str) -> bool {
    s.starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'])
        && !(s.trim_end_matches(['\n', '\r']).parse::<f64>()).is_ok_and(f64::is_finite)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_quoted_only_where_it_must_be() {
        assert_eq!(field("Pepsi, 1972", ','), "\"Pepsi, 1972\"");
        assert_eq!(field("Pepsi, 1972", '\t'), "Pepsi, 1972");
        assert_eq!(field("a\tb", '\t'), "\"a\tb\"");
        assert_eq!(field("the \"Pepsi\"", '\t'), "\"the \"\"Pepsi\"\"\"");
        assert_eq!(field("two\nlines", ','), "\"two\nlines\"");
        assert_eq!(field("two\rlines", '\t'), "\"two\rlines\"");
        assert_eq!(field("Kew–Teddington 90°", ','), "Kew–Teddington 90°");
        assert_eq!(field("", ','), "");
    }

    /// Text that would run as a formula is kept as text, and a figure
    /// stays a number (#3808).
    #[test]
    fn text_never_runs_as_a_formula_and_a_number_stays_one() {
        for s in ["=1+1", "+A1", "-A1", "@SUM(1)", "-1+1", "-", "-inf"] {
            assert_eq!(field(s, ','), format!("'{s}"));
        }
        assert_eq!(field("=A1,\"x\"", ','), "\"'=A1,\"\"x\"\"\"");
        assert_eq!(field("\t=1+1", ','), "'\t=1+1");
        assert_eq!(field("\r=1+1", ','), "\"'\r'=1+1\"");
        assert_eq!(field("\n=1+1", ','), "\"'\n'=1+1\"");
        for s in ["＝1+1", "＋A1", "－A1", "＠SUM(1)"] {
            assert_eq!(field(s, ','), format!("'{s}"));
        }
        for s in ["-4.2", "-0.05", "+3.1", "-281", "12.0"] {
            assert_eq!(field(s, ','), s);
        }
        assert_eq!(field("a=b", ','), "a=b");
    }

    /// Nor does text after a semicolon, where a spreadsheet may split the
    /// file (#3834).
    #[test]
    fn text_after_a_semicolon_never_runs_as_a_formula() {
        assert_eq!(field("x;=1+1", ','), "x;'=1+1");
        assert_eq!(field("=1;x;@A1;", ','), "'=1;x;'@A1;");
        assert_eq!(field("x, y;=1+1;", ','), "\"x, y;'=1+1;\"");
        assert_eq!(field("x;\"=1+1;", ','), "\"x;'\"\"=1+1;\"");
        for s in ["Serviced; ran well", "x;-4.2", "a;b=c"] {
            assert_eq!(field(s, ','), s);
        }
    }

    /// Nor after a line break, where one that doesn't heed the quotes
    /// starts a new row (#3893).
    #[test]
    fn text_after_a_line_break_never_runs_as_a_formula() {
        assert_eq!(field("x\n=1+1;", ','), "\"x\n'=1+1;\"");
        assert_eq!(field("x\r=1+1;", ','), "\"x\r'=1+1;\"");
        assert_eq!(field("x\r\n@A1", ','), "\"x\r\n'@A1\"");
        for s in ["x\n-4.2\ny", "x\r\n\r\ny", "x\n"] {
            assert_eq!(field(s, ','), format!("\"{s}\""));
        }
    }
}
