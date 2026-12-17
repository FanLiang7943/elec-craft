//! Reports panel: preview and export of the four standard reports.

use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Ui};
use egui_extras::{Column, TableBuilder};

use ec_i18n::Localizer;
use ec_model::Model;
use ec_report::{Format, PdfFont, Report, ReportError, ReportKind};

const ROW_HEIGHT: f32 = 20.0;
/// Preview column width in points per millimetre of report column width.
const PREVIEW_SCALE: f32 = 3.2;

/// A preview row: a section heading or the cells of a report row.
enum PreviewRow {
    Heading(String),
    Cells(Vec<String>),
}

struct Preview {
    version: u64,
    report: Report,
    headers: Vec<String>,
    rows: Vec<PreviewRow>,
}

pub struct ReportsPanel {
    kind: ReportKind,
    folder: String,
    preview: Option<Preview>,
    font: Option<Result<PdfFont, ReportError>>,
}

impl Default for ReportsPanel {
    fn default() -> Self {
        Self {
            kind: ReportKind::TerminalDiagram,
            folder: std::env::current_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            preview: None,
            font: None,
        }
    }
}

impl ReportsPanel {
    fn font(&mut self) -> Result<&PdfFont, &ReportError> {
        self.font
            .get_or_insert_with(|| {
                ec_report::font::pdf_font_path()
                    .and_then(|path| std::fs::read(path).ok())
                    .ok_or(ReportError::InvalidFont)
                    .and_then(|data| PdfFont::new(data, 0))
            })
            .as_ref()
    }

    /// Writes the current report; returns the status message.
    fn export(&mut self, format: Format, l: &Localizer) -> String {
        let Some(preview) = self.preview.take() else {
            return String::new();
        };
        let file = PathBuf::from(self.folder.trim()).join(format!(
            "{}-{}.{}",
            preview.report.project_code,
            self.kind.key(),
            format.extension()
        ));
        let font = match format {
            Format::Pdf => match self.font() {
                Ok(font) => Some(font.clone()),
                Err(e) => {
                    let message = l.localize(e);
                    self.preview = Some(preview);
                    return message;
                }
            },
            _ => None,
        };
        let result = ec_report::export(&preview.report, l, format, font.as_ref())
            .map_err(|e| l.localize(&e))
            .and_then(|bytes| {
                std::fs::write(&file, bytes).map_err(|e| {
                    l.tr(
                        "reports-write-failed",
                        &[
                            ("file", file.display().to_string().into()),
                            ("detail", e.to_string().into()),
                        ],
                    )
                })
            });
        let message = match result {
            Ok(()) => l.tr(
                "reports-written",
                &[
                    ("report", preview.report.title(l).into()),
                    ("rows", preview.report.row_count().into()),
                    ("file", file.display().to_string().into()),
                ],
            ),
            Err(message) => message,
        };
        self.preview = Some(preview);
        message
    }

    /// Folder that exported files are written to.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Builds the preview of the current report kind if it is out of date.
    fn ensure_preview(&mut self, model: &Model, version: u64, l: &Localizer) {
        if self
            .preview
            .as_ref()
            .is_none_or(|p| p.version != version || p.report.kind != self.kind)
        {
            let report = ec_report::build(model, self.kind);
            let mut rows = Vec::new();
            for section in &report.sections {
                if let Some(heading) = &section.heading {
                    rows.push(PreviewRow::Heading(heading.display(l)));
                }
                rows.extend(
                    section
                        .rows
                        .iter()
                        .map(|r| PreviewRow::Cells(r.iter().map(|c| c.display(l)).collect())),
                );
            }
            self.preview = Some(Preview {
                version,
                headers: report.headers(l),
                report,
                rows,
            });
        }
    }

    /// Exports a report to the report folder; returns the status message.
    pub fn export_kind(
        &mut self,
        model: &Model,
        version: u64,
        kind: ReportKind,
        format: Format,
        l: &Localizer,
    ) -> String {
        self.kind = kind;
        self.ensure_preview(model, version, l);
        self.export(format, l)
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        version: u64,
        l: &Localizer,
    ) -> Option<String> {
        let mut message = None;
        ui.horizontal(|ui| {
            for kind in ReportKind::ALL {
                if ui
                    .selectable_label(self.kind == kind, l.text(kind.title_id()))
                    .clicked()
                {
                    self.kind = kind;
                }
            }
        });
        self.ensure_preview(model, version, l);
        ui.horizontal(|ui| {
            ui.label(l.text("reports-folder"));
            ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(320.0));
            for format in Format::ALL {
                let label = match format {
                    Format::Xlsx => "reports-export-xlsx",
                    Format::Pdf => "reports-export-pdf",
                    Format::Csv => "reports-export-csv",
                };
                if ui.button(l.text(label)).clicked() {
                    message = Some(self.export(format, l));
                }
            }
        });
        let Some(preview) = &self.preview else {
            return message;
        };
        ui.label(l.tr(
            "reports-summary",
            &[("rows", preview.report.row_count().into())],
        ));
        let mut table = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .min_scrolled_height(0.0);
        for column in &preview.report.columns {
            table = table.column(Column::initial(column.width_mm * PREVIEW_SCALE).at_least(30.0));
        }
        table
            .header(ROW_HEIGHT, |mut header| {
                for text in &preview.headers {
                    header.col(|ui| {
                        ui.strong(text);
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, preview.rows.len(), |mut row| {
                    match &preview.rows[row.index()] {
                        PreviewRow::Heading(text) => {
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(text).strong()).extend(),
                                );
                            });
                            for _ in 1..preview.headers.len() {
                                row.col(|_| {});
                            }
                        }
                        PreviewRow::Cells(cells) => {
                            for text in cells {
                                row.col(|ui| {
                                    ui.add(egui::Label::new(text.as_str()).truncate());
                                });
                            }
                        }
                    }
                });
            });
        message
    }
}
