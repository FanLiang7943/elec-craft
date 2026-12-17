use ec_core::{Localizable, Message};

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("Excel output failed: {0}")]
    Xlsx(String),
    #[error("PDF output failed: {0}")]
    Pdf(String),
    #[error("the font cannot be used for PDF output")]
    InvalidFont,
    #[error("no sheets to export")]
    NoSheets,
}

impl Localizable for ReportError {
    fn message(&self) -> Message {
        match self {
            ReportError::Xlsx(detail) => {
                Message::new("report-error-xlsx").arg("detail", detail.as_str())
            }
            ReportError::Pdf(detail) => {
                Message::new("report-error-pdf").arg("detail", detail.as_str())
            }
            ReportError::InvalidFont => Message::new("report-error-font"),
            ReportError::NoSheets => Message::new("report-error-no-sheets"),
        }
    }
}
