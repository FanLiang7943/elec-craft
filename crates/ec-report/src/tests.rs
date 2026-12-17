use std::io::Read;

use ec_i18n::Localizer;
use ec_model::*;

use crate::pdf::{self, Item};
use crate::*;

/// Builds a small project directly on the model.
struct Fixture {
    model: Model,
}

impl Fixture {
    fn new() -> Self {
        Self {
            model: Model::new(Project {
                id: ProjectId::generate(),
                rev: 1,
                code: "R1".into(),
                name: "Report test".into(),
            }),
        }
    }

    fn pins(&mut self, owner: PinOwner, names: &[&str]) -> Vec<PinId> {
        names
            .iter()
            .map(|name| {
                let id = PinId::generate();
                self.model.put(Object::Pin(Pin {
                    id,
                    rev: 1,
                    owner,
                    name: (*name).into(),
                }));
                id
            })
            .collect()
    }

    fn article(&mut self, part_number: &str) -> ArticleId {
        let id = ArticleId::generate();
        self.model.put(Object::Article(Article {
            id,
            rev: 1,
            part_number: part_number.into(),
            manufacturer: "ACME".into(),
            description: format!("{part_number} description"),
            pin_names: Vec::new(),
        }));
        id
    }

    fn device(&mut self, tag: &str, article: Option<ArticleId>, pins: &[&str]) -> Vec<PinId> {
        let id = DeviceId::generate();
        self.model.put(Object::Device(Device {
            id,
            rev: 1,
            tag: tag.into(),
            placement: Placement::default(),
            article,
            description: String::new(),
            attributes: Default::default(),
        }));
        self.pins(PinOwner::Device(id), pins)
    }

    fn strip(&mut self, tag: &str, count: u32) -> (StripId, Vec<(TerminalId, Vec<PinId>)>) {
        let id = StripId::generate();
        self.model.put(Object::Strip(TerminalStrip {
            id,
            rev: 1,
            tag: tag.into(),
            placement: Placement::default(),
            description: String::new(),
        }));
        let terminals = (1..=count)
            .map(|n| {
                let t = TerminalId::generate();
                self.model.put(Object::Terminal(Terminal {
                    id: t,
                    rev: 1,
                    strip: id,
                    name: n.to_string(),
                    position: n,
                    bridge: None,
                }));
                (t, self.pins(PinOwner::Terminal(t), &["1", "2"]))
            })
            .collect();
        (id, terminals)
    }

    fn cable(
        &mut self,
        tag: &str,
        type_name: &str,
        cores: &[&str],
        length: Option<f64>,
    ) -> Vec<CoreId> {
        let cable_type = match self.model.cable_type_by_name(type_name) {
            Some(t) => t.id,
            None => {
                let id = CableTypeId::generate();
                self.model.put(Object::CableType(CableType {
                    id,
                    rev: 1,
                    name: type_name.into(),
                    cross_section_mm2: Some(1.5),
                    shielded: true,
                    core_names: cores.iter().map(|c| (*c).into()).collect(),
                }));
                id
            }
        };
        let id = CableId::generate();
        self.model.put(Object::Cable(Cable {
            id,
            rev: 1,
            tag: tag.into(),
            placement: Placement::default(),
            cable_type: Some(cable_type),
            length_m: length,
        }));
        cores
            .iter()
            .map(|name| {
                let core = CoreId::generate();
                self.model.put(Object::Core(Core {
                    id: core,
                    rev: 1,
                    cable: id,
                    name: (*name).into(),
                }));
                core
            })
            .collect()
    }

    fn connect(&mut self, from: PinId, to: PinId, core: Option<CoreId>) -> ConnectionId {
        let id = ConnectionId::generate();
        self.model.put(Object::Connection(Connection {
            id,
            rev: 1,
            from,
            to,
            core,
            cross_section_mm2: None,
            color: None,
            potential_name: None,
        }));
        id
    }
}

/// Two devices wired through terminal strip X1, partly via cable W1.
fn sample() -> Fixture {
    let mut f = Fixture::new();
    let relay = f.article("CT-24");
    let k1 = f.device("K1", Some(relay), &["A1", "A2"]);
    let k2 = f.device("K2", Some(relay), &["A1", "A2"]);
    let s1 = f.device("S1", None, &["13", "14"]);
    let (_, terminals) = f.strip("X1", 3);
    let w1 = f.cable("W1", "3x1.5", &["1", "2", "3"], Some(12.5));
    f.cable("W2", "3x1.5", &["1", "2", "3"], Some(4.0));
    f.connect(s1[1], terminals[0].1[0], Some(w1[0]));
    f.connect(terminals[0].1[1], k1[0], None);
    f.connect(terminals[0].1[1], k2[0], None);
    f.connect(k1[1], terminals[1].1[1], None);
    if let Some(Object::Terminal(mut t)) = f.model.get(ObjectRef::new(
        ObjectKind::Terminal,
        terminals[1].0.as_uuid(),
    )) {
        t.bridge = Some(1);
        f.model.put(Object::Terminal(t));
    }
    f
}

fn l() -> Localizer {
    Localizer::new("en-US", REPORT_RESOURCES)
}

fn texts(report: &Report, l: &Localizer) -> Vec<Vec<Vec<String>>> {
    report
        .sections
        .iter()
        .map(|s| {
            s.rows
                .iter()
                .map(|r| r.iter().map(|c| c.display(l)).collect())
                .collect()
        })
        .collect()
}

#[test]
fn terminal_diagram_shows_both_sides_of_each_terminal() {
    let f = sample();
    let l = l();
    let report = build(&f.model, ReportKind::TerminalDiagram);
    assert_eq!(report.sections.len(), 1);
    assert_eq!(report.sections[0].heading, Some(Cell::Text("-X1".into())));
    let rows = &texts(&report, &l)[0];
    assert_eq!(
        rows[0],
        ["-S1:14", "-W1:1", "1", "", "", "-K1:A1, -K2:A1", "#1"]
    );
    assert_eq!(rows[1], ["", "", "2", "1", "", "-K1:A2", "#2"]);
    assert_eq!(rows[2], ["", "", "3", "", "", "", ""]);
}

#[test]
fn wiring_list_is_sorted_and_uses_the_cable_cross_section() {
    let f = sample();
    let l = l();
    let report = build(&f.model, ReportKind::WiringList);
    let rows = &texts(&report, &l)[0];
    let pairs: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r[1].as_str(), r[2].as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("-K1:A2", "-X1:2:2"),
            ("-S1:14", "-X1:1:1"),
            ("-X1:1:2", "-K1:A1"),
            ("-X1:1:2", "-K2:A1"),
        ]
    );
    assert_eq!(
        rows[1],
        ["2", "-S1:14", "-X1:1:1", "-W1", "1", "1.5", "", "#1"]
    );
    assert_eq!(rows[0][5], "");
}

#[test]
fn cable_list_shows_ends_and_used_cores() {
    let f = sample();
    let l = l();
    let report = build(&f.model, ReportKind::CableList);
    let rows = &texts(&report, &l)[0];
    assert_eq!(
        rows[0],
        ["-W1", "3x1.5", "3", "1", "1.5", "yes", "12.5", "-S1", "-X1"]
    );
    assert_eq!(
        rows[1],
        ["-W2", "3x1.5", "3", "0", "1.5", "yes", "4", "", ""]
    );
}

#[test]
fn bom_groups_devices_by_article_and_cables_by_type() {
    let mut f = sample();
    let l = l();
    let report = build(&f.model, ReportKind::Bom);
    let sections = texts(&report, &l);
    assert_eq!(
        sections[0],
        [
            ["CT-24", "ACME", "CT-24 description", "2", "pcs", "-K1, -K2"],
            ["(no article)", "", "", "1", "pcs", "-S1"],
        ]
    );
    assert_eq!(sections[1], [["3x1.5", "", "", "16.5", "m", "-W1, -W2"]]);

    f.cable("W3", "3x1.5", &["1", "2", "3"], None);
    let report = build(&f.model, ReportKind::Bom);
    assert_eq!(
        texts(&report, &l)[1],
        [["3x1.5", "", "", "3", "pcs", "-W1, -W2, -W3"]]
    );
}

#[test]
fn csv_quotes_separators_and_lists_sections() {
    let f = sample();
    let l = l();
    let csv = to_csv(&build(&f.model, ReportKind::TerminalDiagram), &l);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "-X1");
    assert!(lines[1].starts_with("External target,External core,Terminal"));
    assert_eq!(lines[2], "-S1:14,-W1:1,1,,,\"-K1:A1, -K2:A1\",#1");

    let bytes = export(&build(&f.model, ReportKind::Bom), &l, Format::Csv, None).unwrap();
    assert!(bytes.starts_with("\u{feff}".as_bytes()));
}

/// Every character is 2 mm wide at 8 pt.
fn mono(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size / 4.0
}

fn page_texts(page: &pdf::Page) -> Vec<&str> {
    page.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn pdf_layout_paginates_and_repeats_the_header() {
    let mut f = Fixture::new();
    let per_page = pdf::rows_per_page();
    for n in 0..per_page + 3 {
        let pins = f.device(&format!("K{n}"), None, &["1", "2"]);
        f.connect(pins[0], pins[1], None);
    }
    let l = l();
    let report = build(&f.model, ReportKind::WiringList);
    let pages = pdf::layout(&report, &l, &mono);
    assert_eq!(pages.len(), 2);
    for page in &pages {
        let texts = page_texts(page);
        assert!(texts.contains(&"Wiring list"));
        assert!(texts.contains(&"Project R1 – Report test"));
        assert!(texts.contains(&"From"));
    }
    assert!(page_texts(&pages[0]).contains(&"Page 1 of 2"));
    assert!(page_texts(&pages[1]).contains(&"Page 2 of 2"));
    let numbers = |page: &pdf::Page| {
        page_texts(page)
            .iter()
            .filter(|t| t.parse::<usize>().is_ok())
            .count()
    };
    assert_eq!(numbers(&pages[0]), per_page);
    assert_eq!(numbers(&pages[1]), 3);
}

#[test]
fn pdf_layout_truncates_long_cells_and_starts_sections_on_new_pages() {
    let mut f = sample();
    let long = "Y".repeat(80);
    f.device(&long, None, &["1"]);
    let l = l();
    let pages = pdf::layout(&build(&f.model, ReportKind::Bom), &l, &mono);
    assert_eq!(pages.len(), 2);
    let truncated = page_texts(&pages[0])
        .into_iter()
        .find(|t| t.starts_with("-S1, -YYY"))
        .unwrap();
    assert!(truncated.ends_with('…'));
    assert!(page_texts(&pages[1]).contains(&"Cables"));

    let empty = build(&Fixture::new().model, ReportKind::TerminalDiagram);
    let pages = pdf::layout(&empty, &l, &mono);
    assert_eq!(pages.len(), 1);
    assert!(page_texts(&pages[0]).contains(&"Terminal"));
    assert!(to_csv(&empty, &l).starts_with("External target,"));
    let bytes = to_xlsx(&empty, &l).unwrap();
    assert!(zip_entry(&bytes, "xl/sharedStrings.xml").contains("External target"));
}

#[test]
fn pdf_output_embeds_the_system_font() {
    let Some(path) = font::pdf_font_path() else {
        eprintln!("no system font found; skipping");
        return;
    };
    let font = PdfFont::new(std::fs::read(path).unwrap(), 0).unwrap();
    let f = sample();
    let bytes = to_pdf(&build(&f.model, ReportKind::TerminalDiagram), &l(), &font).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(PdfFont::new(b"not a font".to_vec(), 0).is_err());
}

fn zip_entry(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    out
}

#[test]
fn xlsx_contains_one_sheet_per_section_with_all_values() {
    let f = sample();
    let l = l();
    let report = build(&f.model, ReportKind::Bom);
    let bytes = to_xlsx(&report, &l).unwrap();
    let workbook = zip_entry(&bytes, "xl/workbook.xml");
    assert!(workbook.contains("name=\"Devices\""));
    assert!(workbook.contains("name=\"Cables\""));
    let strings = zip_entry(&bytes, "xl/sharedStrings.xml");
    for value in [
        "Bill of materials",
        "Part number",
        "CT-24",
        "-K1, -K2",
        "(no article)",
    ] {
        assert!(strings.contains(value), "{value} missing");
    }
    let cables = zip_entry(&bytes, "xl/worksheets/sheet2.xml");
    assert!(cables.contains("<v>16.5</v>"), "{cables}");
}

/// A sheet with a coil whose first pin is wired to a contact on the same sheet.
fn schematic() -> (Fixture, SheetId) {
    let mut f = Fixture::new();
    let sheet = SheetId::generate();
    f.model.put(Object::Sheet(Sheet {
        id: sheet,
        rev: 1,
        number: 3,
        title: "Control".into(),
        function: None,
        width_mm: ec_schematic::A3_WIDTH,
        height_mm: ec_schematic::A3_HEIGHT,
        columns: ec_schematic::DEFAULT_COLUMNS,
    }));
    let k1 = f.device("K1", None, &["A1", "A2"]);
    let s1 = f.device("S1", None, &["13", "14"]);
    let device = |pins: &[PinId], f: &Fixture| match f.model.pins[&pins[0]].owner {
        PinOwner::Device(d) => d,
        PinOwner::Terminal(_) => unreachable!(),
    };
    let coil = SymbolInstanceId::generate();
    let contact = SymbolInstanceId::generate();
    for (id, owner, symbol, x, pins) in [
        (coil, device(&k1, &f), "coil", 100.0, &k1),
        (contact, device(&s1, &f), "no_contact", 160.0, &s1),
    ] {
        f.model.put(Object::SymbolInstance(SymbolInstance {
            id,
            rev: 1,
            sheet,
            device: owner,
            symbol: symbol.into(),
            x,
            y: 80.0,
            rotation: 0,
            role: SymbolRole::Main,
            pins: pins.iter().map(|p| Some(*p)).collect(),
        }));
    }
    let connection = f.connect(k1[0], s1[0], None);
    f.model.put(Object::Wire(Wire {
        id: WireId::generate(),
        rev: 1,
        sheet,
        connection,
        from: WireEnd::Pin {
            instance: coil,
            index: 0,
        },
        to: WireEnd::Pin {
            instance: contact,
            index: 0,
        },
        vertices: Vec::new(),
    }));
    (f, sheet)
}

#[test]
fn sheet_layout_matches_the_schematic_geometry() {
    use crate::sheet_pdf::{Mark, layout_sheet};
    let (f, sheet) = schematic();
    let layout = layout_sheet(&f.model, &f.model.sheets[&sheet], &mono, 0.1);
    assert_eq!(layout.bookmark, "3 Control");
    assert_eq!((layout.width, layout.height), (420.0, 297.0));
    let texts: Vec<&Mark> = layout
        .marks
        .iter()
        .filter(|m| matches!(m, Mark::Text { .. }))
        .collect();
    let designation = texts
        .iter()
        .find_map(|m| match m {
            Mark::Text { x, text, size, .. } if text == "-K1" => Some((*x, *size)),
            _ => None,
        })
        .unwrap();
    // Left-aligned right of the coil; 2.5 mm character height.
    assert!(
        designation.0 > 100.0 && designation.0 < 120.0,
        "{designation:?}"
    );
    assert!((designation.1 - 2.5 / 0.72 * 72.0 / 25.4).abs() < 1e-3);
    // Right-anchored pin names end at their anchor: x + width = anchor.
    let pin = sch_text(&f.model, sheet, "A1");
    let placed = texts
        .iter()
        .find_map(|m| match m {
            Mark::Text { x, text, size, .. } if text == "A1" => Some(*x + mono(text, *size)),
            _ => None,
        })
        .unwrap();
    assert!((placed - pin.position.x).abs() < 1e-3);
    let wire = layout
        .marks
        .iter()
        .filter(|m| matches!(m, Mark::Line { color, .. } if *color == [30, 70, 170]))
        .count();
    assert!(wire >= 1, "wire drawn");
    assert!(
        layout
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Line { color, .. } if *color == [20, 20, 20])),
        "symbol drawn"
    );
}

fn sch_text(model: &Model, sheet: SheetId, text: &str) -> ec_schematic::Text {
    ec_schematic::sheet_texts(model, sheet)
        .into_iter()
        .find(|t| t.text == text)
        .unwrap()
}

#[test]
fn sheets_pdf_has_one_page_per_sheet() {
    let Some(path) = font::pdf_font_path() else {
        eprintln!("no system font found; skipping");
        return;
    };
    let font = PdfFont::new(std::fs::read(path).unwrap(), 0).unwrap();
    let (mut f, sheet) = schematic();
    let second = SheetId::generate();
    let mut copy = f.model.sheets[&sheet].clone();
    copy.id = second;
    copy.number = 4;
    f.model.put(Object::Sheet(copy));
    let bytes = sheets_to_pdf(&f.model, &[sheet, second], &font).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    // Two A3 landscape pages (420 × 297 mm in points).
    assert_eq!(text.matches("/MediaBox[0 0 1190.5513 841.8898]").count(), 2);
    assert!(text.contains("/Outlines"), "bookmarks");
    assert!(matches!(
        sheets_to_pdf(&f.model, &[], &font),
        Err(ReportError::NoSheets)
    ));
}
