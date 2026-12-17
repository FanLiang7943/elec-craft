//! Excel output: one worksheet per report section.

use std::collections::HashSet;

use rust_xlsxwriter::{
    Color, DocProperties, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError,
};

use ec_i18n::Localizer;

use crate::error::ReportError;
use crate::report::{Align, Cell, Report};

const HEADER_ROW: u32 = 3;
/// Excel column width units per millimetre of report column width.
const WIDTH_PER_MM: f32 = 0.5;

impl From<XlsxError> for ReportError {
    fn from(e: XlsxError) -> Self {
        ReportError::Xlsx(e.to_string())
    }
}

/// A valid, unique worksheet name (at most 31 characters, no `[]:*?/\`).
fn sheet_name(wanted: &str, used: &mut HashSet<String>) -> String {
    let clean: String = wanted
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim_matches('\'').trim();
    let base: String = if clean.is_empty() { "Sheet" } else { clean }
        .chars()
        .take(31)
        .collect();
    let mut name = base.clone();
    let mut n = 2;
    while !used.insert(name.to_lowercase()) {
        let suffix = format!(" ({n})");
        let keep = 31 - suffix.chars().count();
        name = format!("{}{suffix}", base.chars().take(keep).collect::<String>());
        n += 1;
    }
    name
}

fn align(a: Align) -> FormatAlign {
    match a {
        Align::Left => FormatAlign::Left,
        Align::Center => FormatAlign::Center,
        Align::Right => FormatAlign::Right,
    }
}

pub fn to_xlsx(report: &Report, l: &Localizer) -> Result<Vec<u8>, ReportError> {
    let title = report.title(l);
    let subtitle = report.subtitle(l);
    let headers = report.headers(l);
    let mut workbook = Workbook::new();
    workbook.set_properties(&DocProperties::new().set_title(title.as_str()));

    let title_format = Format::new().set_bold().set_font_size(14);
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xD9D9D9))
        .set_border(FormatBorder::Thin);
    let cell_formats: Vec<Format> = report
        .columns
        .iter()
        .map(|c| {
            Format::new()
                .set_border(FormatBorder::Thin)
                .set_align(align(c.align))
        })
        .collect();

    let mut used = HashSet::new();
    for section in report.output_sections() {
        let heading = section.heading.as_ref().map(|h| h.display(l));
        let sheet: &mut Worksheet = workbook.add_worksheet();
        sheet.set_name(sheet_name(heading.as_deref().unwrap_or(&title), &mut used))?;
        sheet.set_landscape();
        sheet.set_paper_size(9);
        sheet.set_print_fit_to_pages(1, 0);
        sheet.set_repeat_rows(HEADER_ROW, HEADER_ROW)?;

        sheet.write_string_with_format(0, 0, &title, &title_format)?;
        sheet.write_string(1, 0, &subtitle)?;
        if let Some(heading) = &heading {
            sheet.write_string_with_format(2, 0, heading, &Format::new().set_bold())?;
        }
        for (col, (column, header)) in report.columns.iter().zip(&headers).enumerate() {
            let col = col as u16;
            sheet.set_column_width(col, column.width_mm * WIDTH_PER_MM)?;
            sheet.write_string_with_format(HEADER_ROW, col, header, &header_format)?;
        }
        for (r, row) in section.rows.iter().enumerate() {
            let r = HEADER_ROW + 1 + r as u32;
            for (col, cell) in row.iter().enumerate() {
                let format = &cell_formats[col];
                let col = col as u16;
                match cell {
                    Cell::Number(n) => sheet.write_number_with_format(r, col, *n, format)?,
                    other => sheet.write_string_with_format(r, col, other.display(l), format)?,
                };
            }
        }
        let last_col = report.columns.len().saturating_sub(1) as u16;
        let last_row = HEADER_ROW + section.rows.len() as u32;
        sheet.autofilter(HEADER_ROW, 0, last_row, last_col)?;
        sheet.set_freeze_panes(HEADER_ROW + 1, 0)?;
    }
    Ok(workbook.save_to_buffer()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_names_are_valid_and_unique() {
        let mut used = HashSet::new();
        assert_eq!(sheet_name("=A1+L1-X1", &mut used), "=A1+L1-X1");
        assert_eq!(sheet_name("=a1+l1-x1", &mut used), "=a1+l1-x1 (2)");
        assert_eq!(sheet_name("a/b:c", &mut used), "a_b_c");
        let long = "x".repeat(40);
        assert_eq!(sheet_name(&long, &mut used).chars().count(), 31);
        assert_eq!(
            sheet_name(&long, &mut used),
            format!("{} (2)", "x".repeat(27))
        );
    }
}
