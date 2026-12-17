//! L3 reports: terminal diagram, wiring list, cable list and bill of
//! materials, with CSV, Excel and PDF output; schematic sheets as PDF.
#![forbid(unsafe_code)]

mod build;
mod csv;
mod error;
pub mod font;
mod pdf;
mod report;
mod sheet_pdf;
mod xlsx;

#[cfg(test)]
mod tests;

pub use build::build;
pub use csv::to_csv;
pub use error::ReportError;
pub use pdf::{PdfFont, to_pdf};
pub use report::{Align, Cell, Column, Format, Report, ReportKind, Section, format_number};
pub use sheet_pdf::sheets_to_pdf;
pub use xlsx::to_xlsx;

use ec_i18n::{Localizer, Resource};

pub const REPORT_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/report.ftl"),
}];

/// Encodes a report as file content. CSV starts with a UTF-8 byte order mark
/// so that spreadsheet programs detect the encoding.
pub fn export(
    report: &Report,
    l: &Localizer,
    format: Format,
    font: Option<&PdfFont>,
) -> Result<Vec<u8>, ReportError> {
    match format {
        Format::Csv => {
            let mut bytes = "\u{feff}".as_bytes().to_vec();
            bytes.extend(to_csv(report, l).into_bytes());
            Ok(bytes)
        }
        Format::Xlsx => to_xlsx(report, l),
        Format::Pdf => to_pdf(report, l, font.ok_or(ReportError::InvalidFont)?),
    }
}
