use ec_i18n::Localizer;

/// The four standard reports.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReportKind {
    TerminalDiagram,
    WiringList,
    CableList,
    Bom,
}

impl ReportKind {
    pub const ALL: [ReportKind; 4] = [
        Self::TerminalDiagram,
        Self::WiringList,
        Self::CableList,
        Self::Bom,
    ];

    /// Stable key used on the command line and in file names.
    pub fn key(self) -> &'static str {
        match self {
            Self::TerminalDiagram => "terminals",
            Self::WiringList => "wiring",
            Self::CableList => "cables",
            Self::Bom => "bom",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn title_id(self) -> &'static str {
        match self {
            Self::TerminalDiagram => "report-terminal-diagram",
            Self::WiringList => "report-wiring-list",
            Self::CableList => "report-cable-list",
            Self::Bom => "report-bom",
        }
    }
}

/// Output file formats.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    Csv,
    Xlsx,
    Pdf,
}

impl Format {
    pub const ALL: [Format; 3] = [Self::Xlsx, Self::Pdf, Self::Csv];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.extension().eq_ignore_ascii_case(extension))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
pub struct Column {
    /// Message ID of the column header.
    pub header: &'static str,
    /// Relative width; PDF output scales the columns to the page width.
    pub width_mm: f32,
    pub align: Align,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cell {
    Empty,
    /// Engineering data (designations, names), shown as is.
    Text(String),
    Number(f64),
    /// A message ID, localized on output.
    Term(&'static str),
}

impl Cell {
    pub fn text(value: impl Into<String>) -> Self {
        let value = value.into();
        if value.is_empty() {
            Cell::Empty
        } else {
            Cell::Text(value)
        }
    }

    pub fn number(value: Option<f64>) -> Self {
        value.map_or(Cell::Empty, Cell::Number)
    }

    pub fn display(&self, l: &Localizer) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(t) => t.clone(),
            Cell::Number(n) => format_number(*n),
            Cell::Term(id) => l.text(id),
        }
    }
}

/// Formats a number with at most three decimals and no trailing zeros.
pub fn format_number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        rounded.to_string()
    }
}

#[derive(Clone, Debug)]
pub struct Section {
    /// Section title, for example the terminal strip of a terminal diagram.
    pub heading: Option<Cell>,
    pub rows: Vec<Vec<Cell>>,
}

/// Report content, independent of the output format.
#[derive(Clone, Debug)]
pub struct Report {
    pub kind: ReportKind,
    pub project_code: String,
    pub project_name: String,
    pub columns: Vec<Column>,
    pub sections: Vec<Section>,
}

static EMPTY_SECTION: Section = Section {
    heading: None,
    rows: Vec::new(),
};

impl Report {
    /// The sections to output: a report without sections (for example a
    /// terminal diagram without strips) is output as one empty table.
    pub fn output_sections(&self) -> &[Section] {
        if self.sections.is_empty() {
            std::slice::from_ref(&EMPTY_SECTION)
        } else {
            &self.sections
        }
    }

    pub fn row_count(&self) -> usize {
        self.sections.iter().map(|s| s.rows.len()).sum()
    }

    pub fn title(&self, l: &Localizer) -> String {
        l.text(self.kind.title_id())
    }

    pub fn subtitle(&self, l: &Localizer) -> String {
        l.tr(
            "report-project",
            &[
                ("code", self.project_code.as_str().into()),
                ("name", self.project_name.as_str().into()),
            ],
        )
    }

    pub fn headers(&self, l: &Localizer) -> Vec<String> {
        self.columns.iter().map(|c| l.text(c.header)).collect()
    }
}
