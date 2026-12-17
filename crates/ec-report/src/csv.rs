//! CSV output (UTF-8, comma separated, RFC 4180 quoting).

use ec_i18n::Localizer;

use crate::report::Report;

fn field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn line(out: &mut String, values: impl IntoIterator<Item = String>) {
    let fields: Vec<String> = values.into_iter().map(|v| field(&v)).collect();
    out.push_str(&fields.join(","));
    out.push('\n');
}

/// Writes the report as CSV. Sections are separated by an empty line and
/// start with their heading.
pub fn to_csv(report: &Report, l: &Localizer) -> String {
    let mut out = String::new();
    for (i, section) in report.output_sections().iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if let Some(heading) = &section.heading {
            line(&mut out, [heading.display(l)]);
        }
        line(&mut out, report.headers(l));
        for row in &section.rows {
            line(&mut out, row.iter().map(|c| c.display(l)));
        }
    }
    out
}
