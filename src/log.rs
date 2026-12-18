//! One JSON object per line on stderr, which journald keeps per unit.

/// Builds the JSON line for an event; values are written as JSON strings.
pub fn json_line(event: &str, fields: &[(&str, String)]) -> String {
    let mut out = format!("{{\"event\":{}", quote(event));
    for (key, value) in fields {
        out.push_str(&format!(",{}:{}", quote(key), quote(value)));
    }
    out.push('}');
    out
}

pub fn event(event: &str, fields: &[(&str, String)]) {
    eprintln!("{}", json_line(event, fields));
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_backslashes_and_control_chars() {
        let line = json_line("e", &[("msg", "a\"b\\c\nd".to_string())]);
        assert_eq!(line, r#"{"event":"e","msg":"a\"b\\c\u000ad"}"#);
    }
}
