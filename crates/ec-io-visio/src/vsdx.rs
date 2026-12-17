//! Writes a [`Drawing`] as a Visio package (.vsdx, [MS-VSDX]).
//!
//! Visio uses inches with the y axis pointing up; the drawing uses
//! millimetres with the y axis pointing down. Connectors are routable 1-D
//! shapes glued to connection points, so they follow when shapes are moved.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use ec_core::Uuid;
use ec_schematic::Anchor;
use ec_symbol::{Bounds, Point};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::drawing::{
    ConnectorItem, Drawing, End, Item, LinesItem, Master, Rgb, SymbolItem, TextItem,
};

const NS: &str = "http://schemas.microsoft.com/office/visio/2012/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_DOCUMENT: &str = "http://schemas.microsoft.com/visio/2010/relationships/document";
const REL_PAGES: &str = "http://schemas.microsoft.com/visio/2010/relationships/pages";
const REL_PAGE: &str = "http://schemas.microsoft.com/visio/2010/relationships/page";
const REL_MASTERS: &str = "http://schemas.microsoft.com/visio/2010/relationships/masters";
const REL_MASTER: &str = "http://schemas.microsoft.com/visio/2010/relationships/master";
const REL_CORE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const MM_PER_INCH: f64 = 25.4;
/// Drawing and page scale: 1 mm = 1 mm, in inches.
const SCALE_1_TO_1: f64 = 1.0 / MM_PER_INCH;
/// Visio font size relative to the character height of the drawing.
const FONT_SIZE_FACTOR: f64 = 1.4;

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

/// A number with at most six decimals and no trailing zeros.
fn num(v: f64) -> String {
    let v = if v.abs() < 5e-7 { 0.0 } else { v };
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn color(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

fn inch(mm: f32) -> f64 {
    f64::from(mm) / MM_PER_INCH
}

/// A deterministic GUID derived from a name (FNV-1a, 128 bit).
fn guid(name: &str) -> String {
    let mut hash: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in name.bytes() {
        hash ^= u128::from(b);
        hash = hash.wrapping_mul(0x0000000001000000000000000000013B);
    }
    format!("{{{}}}", Uuid::from_u128(hash).to_string().to_uppercase())
}

/// Appends `<Cell N=".." V=".."/>` (and an optional formula).
fn cell(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, r#"<Cell N="{name}" V="{}"/>"#, escape(value));
}

fn cell_f(out: &mut String, name: &str, value: &str, formula: &str) {
    let _ = write!(
        out,
        r#"<Cell N="{name}" V="{}" F="{}"/>"#,
        escape(value),
        escape(formula)
    );
}

fn cell_n(out: &mut String, name: &str, value: f64) {
    cell(out, name, &num(value));
}

/// Maps page millimetres (y down) to the inches of a parent coordinate
/// system whose bottom-left corner is at `origin_min_x` / `origin_max_y`.
#[derive(Clone, Copy)]
struct Frame {
    min_x: f32,
    max_y: f32,
}

impl Frame {
    fn x(self, p: Point) -> f64 {
        inch(p.x - self.min_x)
    }

    fn y(self, p: Point) -> f64 {
        inch(self.max_y - p.y)
    }
}

fn line_cells(out: &mut String, c: Rgb, width_mm: f32) {
    cell_n(out, "LineWeight", inch(width_mm));
    cell(out, "LineColor", &color(c));
    cell(out, "LinePattern", "1");
    cell(out, "FillPattern", "0");
}

fn geometry_open(out: &mut String, index: usize) {
    let _ = write!(out, r#"<Section N="Geometry" IX="{index}">"#);
    cell(out, "NoFill", "1");
    cell(out, "NoLine", "0");
    cell(out, "NoShow", "0");
    cell(out, "NoSnap", "0");
}

fn polyline_rows(out: &mut String, points: &[(f64, f64)]) {
    for (i, (x, y)) in points.iter().enumerate() {
        let kind = if i == 0 { "MoveTo" } else { "LineTo" };
        let _ = write!(out, r#"<Row T="{kind}" IX="{}">"#, i + 1);
        cell_n(out, "X", *x);
        cell_n(out, "Y", *y);
        out.push_str("</Row>");
    }
}

fn data_section(out: &mut String, data: &[crate::drawing::DataField]) {
    if data.is_empty() {
        return;
    }
    out.push_str(r#"<Section N="Property">"#);
    for field in data {
        let _ = write!(out, r#"<Row N="{}">"#, field.name);
        let _ = write!(
            out,
            r#"<Cell N="Value" V="{}" U="STR"/>"#,
            escape(&field.value)
        );
        cell(out, "Prompt", "");
        cell(out, "Label", &field.label);
        cell(out, "Format", "");
        cell(out, "SortKey", "");
        cell(out, "Type", "0");
        cell(out, "Invisible", "0");
        cell(out, "Verify", "0");
        out.push_str("</Row>");
    }
    out.push_str("</Section>");
}

/// Master geometry in master-local inches (origin bottom-left, y up).
struct MasterBox {
    bounds: Bounds,
}

impl MasterBox {
    fn new(master: &Master) -> Self {
        Self {
            bounds: master.bounds(),
        }
    }

    fn width(&self) -> f64 {
        inch(self.bounds.max.x - self.bounds.min.x)
    }

    fn height(&self) -> f64 {
        inch(self.bounds.max.y - self.bounds.min.y)
    }

    fn local(&self, p: Point) -> (f64, f64) {
        (inch(p.x - self.bounds.min.x), inch(self.bounds.max.y - p.y))
    }

    /// The symbol origin in local coordinates (the rotation pin).
    fn loc_pin(&self) -> (f64, f64) {
        self.local(Point::new(0.0, 0.0))
    }
}

fn master_xml(master: &Master) -> String {
    let b = MasterBox::new(master);
    let (lx, ly) = b.loc_pin();
    let mut out = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><MasterContents xmlns="{NS}" xmlns:r="{NS_R}" xml:space="preserve"><Shapes><Shape ID="1" Type="Shape" LineStyle="0" FillStyle="0" TextStyle="0">"#
    );
    cell_n(&mut out, "PinX", lx);
    cell_n(&mut out, "PinY", ly);
    cell_n(&mut out, "Width", b.width());
    cell_n(&mut out, "Height", b.height());
    cell_n(&mut out, "LocPinX", lx);
    cell_n(&mut out, "LocPinY", ly);
    cell(&mut out, "Angle", "0");
    line_cells(&mut out, master.color, master.line_width);
    let mut index = 0;
    for line in &master.polylines {
        geometry_open(&mut out, index);
        let points: Vec<_> = line.iter().map(|p| b.local(*p)).collect();
        polyline_rows(&mut out, &points);
        out.push_str("</Section>");
        index += 1;
    }
    for (center, radius) in &master.circles {
        geometry_open(&mut out, index);
        let (cx, cy) = b.local(*center);
        let r = inch(*radius);
        out.push_str(r#"<Row T="Ellipse" IX="1">"#);
        cell_n(&mut out, "X", cx);
        cell_n(&mut out, "Y", cy);
        cell_n(&mut out, "A", cx + r);
        cell_n(&mut out, "B", cy);
        cell_n(&mut out, "C", cx);
        cell_n(&mut out, "D", cy + r);
        out.push_str("</Row></Section>");
        index += 1;
    }
    if !master.connections.is_empty() {
        out.push_str(r#"<Section N="Connection">"#);
        for (i, p) in master.connections.iter().enumerate() {
            let (x, y) = b.local(*p);
            let _ = write!(out, r#"<Row IX="{i}">"#);
            cell_n(&mut out, "X", x);
            cell_n(&mut out, "Y", y);
            cell(&mut out, "DirX", "0");
            cell(&mut out, "DirY", "0");
            cell(&mut out, "Type", "0");
            cell(&mut out, "AutoGen", "0");
            out.push_str("</Row>");
        }
        out.push_str("</Section>");
    }
    out.push_str("</Shape></Shapes></MasterContents>");
    out
}

/// Master names, made unique ignoring case.
fn master_names(drawing: &Drawing) -> Vec<String> {
    let mut used = BTreeSet::new();
    drawing
        .masters
        .iter()
        .map(|m| {
            let base = if m.name.is_empty() {
                "Master"
            } else {
                m.name.as_str()
            };
            let mut name = base.to_owned();
            let mut n = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{base} ({n})");
                n += 1;
            }
            name
        })
        .collect()
}

fn masters_xml(drawing: &Drawing) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Masters xmlns="{NS}" xmlns:r="{NS_R}" xml:space="preserve">"#
    );
    for (i, (master, name)) in drawing
        .masters
        .iter()
        .zip(master_names(drawing))
        .enumerate()
    {
        let b = MasterBox::new(master);
        let name = escape(&name);
        let _ = write!(
            out,
            r#"<Master ID="{}" NameU="{name}" Name="{name}" Prompt="" IconSize="1" AlignName="2" MatchByName="0" IconUpdate="1" UniqueID="{}" BaseID="{}" PatternFlags="0" Hidden="0"><PageSheet LineStyle="0" FillStyle="0" TextStyle="0">"#,
            i + 1,
            guid(&format!("unique:{name}")),
            guid(&format!("base:{name}")),
        );
        cell_n(&mut out, "PageWidth", b.width());
        cell_n(&mut out, "PageHeight", b.height());
        cell_n(&mut out, "PageScale", SCALE_1_TO_1);
        cell_n(&mut out, "DrawingScale", SCALE_1_TO_1);
        let _ = write!(out, r#"</PageSheet><Rel r:id="rId{}"/></Master>"#, i + 1);
    }
    out.push_str("</Masters>");
    out
}

fn text_shape(out: &mut String, id: u32, text: &TextItem, frame: Frame) {
    let b = text.bounds();
    let w = inch(b.max.x - b.min.x);
    let h = inch(b.max.y - b.min.y);
    let center = b.center();
    let _ = write!(
        out,
        r#"<Shape ID="{id}" Type="Shape" LineStyle="0" FillStyle="0" TextStyle="0">"#
    );
    cell_n(out, "PinX", frame.x(center));
    cell_n(out, "PinY", frame.y(center));
    cell_n(out, "Width", w);
    cell_n(out, "Height", h);
    cell_n(out, "LocPinX", w / 2.0);
    cell_n(out, "LocPinY", h / 2.0);
    cell(out, "Angle", "0");
    cell(out, "LinePattern", "0");
    cell(out, "FillPattern", "0");
    for margin in ["LeftMargin", "RightMargin", "TopMargin", "BottomMargin"] {
        cell(out, margin, "0");
    }
    cell(out, "VerticalAlign", "1");
    out.push_str(r#"<Section N="Character"><Row IX="0">"#);
    cell(out, "Color", &color(text.color));
    cell_n(out, "Size", inch(text.height) * FONT_SIZE_FACTOR);
    out.push_str(r#"</Row></Section><Section N="Paragraph"><Row IX="0">"#);
    let align = match text.anchor {
        Anchor::LeftCenter => "0",
        Anchor::Center => "1",
        Anchor::RightCenter => "2",
    };
    cell(out, "HorzAlign", align);
    out.push_str("</Row></Section>");
    if text.key.is_some() {
        let x = match text.anchor {
            Anchor::LeftCenter => 0.0,
            Anchor::Center => w / 2.0,
            Anchor::RightCenter => w,
        };
        out.push_str(r#"<Section N="Connection"><Row IX="0">"#);
        cell_n(out, "X", x);
        cell_n(out, "Y", h / 2.0);
        cell(out, "DirX", "0");
        cell(out, "DirY", "0");
        cell(out, "Type", "0");
        cell(out, "AutoGen", "0");
        out.push_str("</Row></Section>");
    }
    let _ = write!(out, "<Text>{}</Text></Shape>", escape(&text.text));
}

fn lines_shape(out: &mut String, id: u32, item: &LinesItem, frame: Frame) {
    let mut b = Bounds::EMPTY;
    for p in item.lines.iter().flatten() {
        b = b.union(Bounds { min: *p, max: *p });
    }
    if b.min.x > b.max.x {
        return;
    }
    let local = Frame {
        min_x: b.min.x,
        max_y: b.max.y,
    };
    let w = inch(b.max.x - b.min.x).max(0.001);
    let h = inch(b.max.y - b.min.y).max(0.001);
    let center = b.center();
    let _ = write!(
        out,
        r#"<Shape ID="{id}" Type="Shape" LineStyle="0" FillStyle="0" TextStyle="0">"#
    );
    cell_n(out, "PinX", frame.x(center));
    cell_n(out, "PinY", frame.y(center));
    cell_n(out, "Width", w);
    cell_n(out, "Height", h);
    cell_n(out, "LocPinX", w / 2.0);
    cell_n(out, "LocPinY", h / 2.0);
    cell(out, "Angle", "0");
    line_cells(out, item.color, item.line_width);
    for (i, line) in item.lines.iter().enumerate() {
        geometry_open(out, i);
        let points: Vec<_> = line.iter().map(|p| (local.x(*p), local.y(*p))).collect();
        polyline_rows(out, &points);
        out.push_str("</Section>");
    }
    out.push_str("</Shape>");
}

/// Rotates a symbol-local point clockwise (y down) by a multiple of 90°.
fn rotate(p: Point, rotation: u16) -> Point {
    ec_schematic::rotate(p, rotation)
}

/// Visio angle (radians, counter-clockwise) of a clockwise rotation in degrees.
fn angle(rotation: u16) -> f64 {
    let quarter = (rotation / 90) % 4;
    match quarter {
        0 => 0.0,
        q => -(f64::from(q) * std::f64::consts::FRAC_PI_2),
    }
}

fn symbol_bounds(master: &Master, symbol: &SymbolItem) -> Bounds {
    let local = master.bounds();
    let mut b = Bounds::EMPTY;
    for corner in [
        local.min,
        Point::new(local.max.x, local.min.y),
        local.max,
        Point::new(local.min.x, local.max.y),
    ] {
        let r = rotate(corner, symbol.rotation);
        let p = Point::new(r.x + symbol.position.x, r.y + symbol.position.y);
        b = b.union(Bounds { min: p, max: p });
    }
    b
}

fn instance_shape(
    out: &mut String,
    id: u32,
    master_id: usize,
    symbol: &SymbolItem,
    frame: Frame,
    data: bool,
) {
    let _ = write!(
        out,
        r#"<Shape ID="{id}" Type="Shape" Master="{master_id}">"#
    );
    cell_n(out, "PinX", frame.x(symbol.position));
    cell_n(out, "PinY", frame.y(symbol.position));
    cell_n(out, "Angle", angle(symbol.rotation));
    if data {
        data_section(out, &symbol.data);
    }
    out.push_str("</Shape>");
}

/// Writes a symbol: a single master instance, or a group of the instance
/// and its texts. `shape_ids` holds the group, instance and text IDs.
fn symbol_shape(
    out: &mut String,
    shape_ids: &[u32],
    drawing: &Drawing,
    symbol: &SymbolItem,
    frame: Frame,
) {
    let master_id = symbol.master + 1;
    if symbol.texts.is_empty() {
        instance_shape(out, shape_ids[0], master_id, symbol, frame, true);
        return;
    }
    let mut b = symbol_bounds(&drawing.masters[symbol.master], symbol);
    for text in &symbol.texts {
        b = b.union(text.bounds());
    }
    let w = inch(b.max.x - b.min.x);
    let h = inch(b.max.y - b.min.y);
    let center = b.center();
    let _ = write!(
        out,
        r#"<Shape ID="{}" Type="Group" LineStyle="0" FillStyle="0" TextStyle="0">"#,
        shape_ids[0]
    );
    cell_n(out, "PinX", frame.x(center));
    cell_n(out, "PinY", frame.y(center));
    cell_n(out, "Width", w);
    cell_n(out, "Height", h);
    cell_n(out, "LocPinX", w / 2.0);
    cell_n(out, "LocPinY", h / 2.0);
    cell(out, "Angle", "0");
    data_section(out, &symbol.data);
    out.push_str("<Shapes>");
    let local = Frame {
        min_x: b.min.x,
        max_y: b.max.y,
    };
    instance_shape(out, shape_ids[1], master_id, symbol, local, false);
    for (text, id) in symbol.texts.iter().zip(&shape_ids[2..]) {
        text_shape(out, *id, text, local);
    }
    out.push_str("</Shapes></Shape>");
}

struct Glue {
    sheet: u32,
    index: u32,
}

fn glue(targets: &HashMap<u32, u32>, end: End) -> Option<Glue> {
    match end {
        End::Glued { key, index } => targets.get(&key).map(|sheet| Glue {
            sheet: *sheet,
            index,
        }),
        End::Free => None,
    }
}

fn connector_shape(
    out: &mut String,
    connects: &mut String,
    id: u32,
    item: &ConnectorItem,
    targets: &HashMap<u32, u32>,
    frame: Frame,
) {
    let (Some(first), Some(last)) = (item.path.first(), item.path.last()) else {
        return;
    };
    let (bx, by) = (frame.x(*first), frame.y(*first));
    let (ex, ey) = (frame.x(*last), frame.y(*last));
    let (dx, dy) = (ex - bx, ey - by);
    let width = (dx * dx + dy * dy).sqrt();
    let a = dy.atan2(dx);
    let _ = write!(
        out,
        r#"<Shape ID="{id}" Type="Shape" LineStyle="0" FillStyle="0" TextStyle="0">"#
    );
    cell_f(out, "PinX", &num((bx + ex) / 2.0), "(BeginX+EndX)/2");
    cell_f(out, "PinY", &num((by + ey) / 2.0), "(BeginY+EndY)/2");
    cell_f(
        out,
        "Width",
        &num(width),
        "SQRT((EndX-BeginX)^2+(EndY-BeginY)^2)",
    );
    cell(out, "Height", "0");
    cell_f(out, "LocPinX", &num(width / 2.0), "Width*0.5");
    cell_f(out, "LocPinY", "0", "Height*0.5");
    cell_f(out, "Angle", &num(a), "ATAN2(EndY-BeginY,EndX-BeginX)");
    let ends = [
        ("Begin", "Beg", item.from, bx, by, 9),
        ("End", "End", item.to, ex, ey, 12),
    ];
    for (cell_prefix, trigger_prefix, end, x, y, part) in ends {
        match glue(targets, end) {
            Some(g) => {
                let n = g.index + 1;
                let point = format!(
                    "PAR(PNT(Sheet.{}!Connections.X{n},Sheet.{}!Connections.Y{n}))",
                    g.sheet, g.sheet
                );
                cell_f(out, &format!("{cell_prefix}X"), &num(x), &point);
                cell_f(out, &format!("{cell_prefix}Y"), &num(y), &point);
                cell_f(
                    out,
                    &format!("{trigger_prefix}Trigger"),
                    "2",
                    &format!("_XFTRIGGER(Sheet.{}!EventXFMod)", g.sheet),
                );
                let _ = write!(
                    connects,
                    r#"<Connect FromSheet="{id}" FromCell="{cell_prefix}X" FromPart="{part}" ToSheet="{}" ToCell="Connections.X{n}" ToPart="{}"/>"#,
                    g.sheet,
                    100 + g.index
                );
            }
            None => {
                cell_n(out, &format!("{cell_prefix}X"), x);
                cell_n(out, &format!("{cell_prefix}Y"), y);
            }
        }
    }
    cell(out, "ObjType", "2");
    cell(out, "ShapeRouteStyle", "1");
    line_cells(out, item.color, item.line_width);
    // Local frame of a 1-D shape: origin at the begin point, x towards the end.
    let (cos, sin) = (a.cos(), a.sin());
    let points: Vec<_> = item
        .path
        .iter()
        .map(|p| {
            let (qx, qy) = (frame.x(*p) - bx, frame.y(*p) - by);
            (qx * cos + qy * sin, -qx * sin + qy * cos)
        })
        .collect();
    geometry_open(out, 0);
    polyline_rows(out, &points);
    out.push_str("</Section></Shape>");
}

fn page_xml(drawing: &Drawing, page: &crate::drawing::Page) -> String {
    // Assign all shape IDs first, so that connectors can refer to glue targets.
    let mut next = 1;
    let mut take = || {
        let id = next;
        next += 1;
        id
    };
    let mut targets = HashMap::new();
    let mut item_ids: Vec<Vec<u32>> = Vec::with_capacity(page.items.len());
    for item in &page.items {
        let mut shape_ids = vec![take()];
        match item {
            Item::Symbol(s) => {
                if !s.texts.is_empty() {
                    shape_ids.push(take());
                    for _ in &s.texts {
                        shape_ids.push(take());
                    }
                }
                // Connectors glue to the master instance, not to the group.
                let target = if s.texts.is_empty() {
                    shape_ids[0]
                } else {
                    shape_ids[1]
                };
                targets.insert(s.key, target);
            }
            Item::Text(t) => {
                if let Some(key) = t.key {
                    targets.insert(key, shape_ids[0]);
                }
            }
            _ => {}
        }
        item_ids.push(shape_ids);
    }
    let frame = Frame {
        min_x: 0.0,
        max_y: page.height_mm,
    };
    let mut shapes = String::new();
    let mut connects = String::new();
    for (item, shape_ids) in page.items.iter().zip(&item_ids) {
        match item {
            Item::Lines(lines) => lines_shape(&mut shapes, shape_ids[0], lines, frame),
            Item::Text(text) => text_shape(&mut shapes, shape_ids[0], text, frame),
            Item::Symbol(symbol) => symbol_shape(&mut shapes, shape_ids, drawing, symbol, frame),
            Item::Connector(c) => {
                connector_shape(&mut shapes, &mut connects, shape_ids[0], c, &targets, frame)
            }
        }
    }
    let mut out = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><PageContents xmlns="{NS}" xmlns:r="{NS_R}" xml:space="preserve">"#
    );
    if !shapes.is_empty() {
        let _ = write!(out, "<Shapes>{shapes}</Shapes>");
    }
    if !connects.is_empty() {
        let _ = write!(out, "<Connects>{connects}</Connects>");
    }
    out.push_str("</PageContents>");
    out
}

fn document_xml() -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><VisioDocument xmlns="{NS}" xmlns:r="{NS_R}" xml:space="preserve"><FaceNames><FaceName NameU="Calibri"/></FaceNames><StyleSheets><StyleSheet ID="0" NameU="No Style" Name="No Style">"#
    );
    for (name, value) in [
        ("EnableLineProps", "1"),
        ("EnableFillProps", "1"),
        ("EnableTextProps", "1"),
        ("HideForApply", "0"),
        ("LineWeight", "0.01041666666666667"),
        ("LineColor", "0"),
        ("LinePattern", "1"),
        ("FillForegnd", "1"),
        ("FillBkgnd", "0"),
        ("FillPattern", "1"),
        ("LeftMargin", "0.05555555555555555"),
        ("RightMargin", "0.05555555555555555"),
        ("TopMargin", "0.05555555555555555"),
        ("BottomMargin", "0.05555555555555555"),
        ("VerticalAlign", "1"),
    ] {
        cell(&mut out, name, value);
    }
    out.push_str(r#"<Section N="Character"><Row IX="0">"#);
    for (name, value) in [
        ("Font", "Calibri"),
        ("Color", "0"),
        ("Style", "0"),
        ("FontScale", "1"),
        ("Size", "0.1666666666666667"),
    ] {
        cell(&mut out, name, value);
    }
    out.push_str(r#"</Row></Section><Section N="Paragraph"><Row IX="0">"#);
    for (name, value) in [
        ("IndFirst", "0"),
        ("IndLeft", "0"),
        ("IndRight", "0"),
        ("SpLine", "-1.2"),
        ("HorzAlign", "1"),
        ("Bullet", "0"),
        ("BulletStr", ""),
        ("BulletFont", "0"),
        ("BulletFontSize", "-1"),
        ("TextPosAfterBullet", "0"),
        ("Flags", "0"),
    ] {
        cell(&mut out, name, value);
    }
    out.push_str(r#"</Row></Section><Section N="Tabs"><Row IX="0"/></Section></StyleSheet></StyleSheets><DocumentSheet NameU="TheDoc" Name="TheDoc" LineStyle="0" FillStyle="0" TextStyle="0">"#);
    cell(&mut out, "DocLangID", "en-US");
    out.push_str("</DocumentSheet></VisioDocument>");
    out
}

fn pages_xml(drawing: &Drawing) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><Pages xmlns="{NS}" xmlns:r="{NS_R}" xml:space="preserve">"#
    );
    let mut used = BTreeSet::new();
    for (i, page) in drawing.pages.iter().enumerate() {
        // Page names must be unique.
        let mut name = page.name.clone();
        let mut n = 2;
        while !used.insert(name.clone()) {
            name = format!("{} ({n})", page.name);
            n += 1;
        }
        let name = escape(&name);
        let _ = write!(
            out,
            r#"<Page ID="{i}" NameU="{name}" Name="{name}"><PageSheet LineStyle="0" FillStyle="0" TextStyle="0">"#
        );
        cell_n(&mut out, "PageWidth", inch(page.width_mm));
        cell_n(&mut out, "PageHeight", inch(page.height_mm));
        cell_n(&mut out, "PageScale", SCALE_1_TO_1);
        cell_n(&mut out, "DrawingScale", SCALE_1_TO_1);
        cell(&mut out, "DrawingSizeType", "0");
        cell(&mut out, "DrawingScaleType", "0");
        let _ = write!(out, r#"</PageSheet><Rel r:id="rId{}"/></Page>"#, i + 1);
    }
    out.push_str("</Pages>");
    out
}

fn relationships(rels: &[(String, &str, String)]) -> String {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, kind, target) in rels {
        let _ = write!(
            out,
            r#"<Relationship Id="{id}" Type="{kind}" Target="{}"/>"#,
            escape(target)
        );
    }
    out.push_str("</Relationships>");
    out
}

fn core_xml(title: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>elec-craft</dc:creator></cp:coreProperties>"#,
        escape(title)
    )
}

/// Masters used on a page.
fn page_masters(page: &crate::drawing::Page) -> BTreeSet<usize> {
    page.items
        .iter()
        .filter_map(|item| match item {
            Item::Symbol(s) => Some(s.master),
            _ => None,
        })
        .collect()
}

/// All parts of the package: (part name, content type, content).
pub fn parts(drawing: &Drawing) -> Vec<(String, &'static str, String)> {
    let mut parts: Vec<(String, &'static str, String)> = Vec::new();
    let mut add = |name: String, kind: &'static str, content: String| {
        parts.push((name, kind, content));
    };
    add(
        "_rels/.rels".into(),
        "",
        relationships(&[
            ("rId1".into(), REL_DOCUMENT, "visio/document.xml".into()),
            ("rId2".into(), REL_CORE, "docProps/core.xml".into()),
        ]),
    );
    add(
        "docProps/core.xml".into(),
        "application/vnd.openxmlformats-package.core-properties+xml",
        core_xml(&drawing.title),
    );
    add(
        "visio/document.xml".into(),
        "application/vnd.ms-visio.drawing.main+xml",
        document_xml(),
    );
    let mut document_rels = vec![("rId1".to_owned(), REL_PAGES, "pages/pages.xml".to_owned())];
    if !drawing.masters.is_empty() {
        document_rels.push(("rId2".into(), REL_MASTERS, "masters/masters.xml".into()));
    }
    add(
        "visio/_rels/document.xml.rels".into(),
        "",
        relationships(&document_rels),
    );
    if !drawing.masters.is_empty() {
        add(
            "visio/masters/masters.xml".into(),
            "application/vnd.ms-visio.masters+xml",
            masters_xml(drawing),
        );
        let rels: Vec<_> = (1..=drawing.masters.len())
            .map(|i| (format!("rId{i}"), REL_MASTER, format!("master{i}.xml")))
            .collect();
        add(
            "visio/masters/_rels/masters.xml.rels".into(),
            "",
            relationships(&rels),
        );
        for (i, master) in drawing.masters.iter().enumerate() {
            add(
                format!("visio/masters/master{}.xml", i + 1),
                "application/vnd.ms-visio.master+xml",
                master_xml(master),
            );
        }
    }
    add(
        "visio/pages/pages.xml".into(),
        "application/vnd.ms-visio.pages+xml",
        pages_xml(drawing),
    );
    let rels: Vec<_> = (1..=drawing.pages.len())
        .map(|i| (format!("rId{i}"), REL_PAGE, format!("page{i}.xml")))
        .collect();
    add(
        "visio/pages/_rels/pages.xml.rels".into(),
        "",
        relationships(&rels),
    );
    for (i, page) in drawing.pages.iter().enumerate() {
        add(
            format!("visio/pages/page{}.xml", i + 1),
            "application/vnd.ms-visio.page+xml",
            page_xml(drawing, page),
        );
        let masters = page_masters(page);
        if !masters.is_empty() {
            let rels: Vec<_> = masters
                .iter()
                .map(|m| {
                    (
                        format!("rId{}", m + 1),
                        REL_MASTER,
                        format!("../masters/master{}.xml", m + 1),
                    )
                })
                .collect();
            add(
                format!("visio/pages/_rels/page{}.xml.rels", i + 1),
                "",
                relationships(&rels),
            );
        }
    }
    parts
}

fn content_types(parts: &[(String, &'static str, String)]) -> String {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#,
    );
    for (name, kind, _) in parts {
        if !kind.is_empty() {
            let _ = write!(
                out,
                r#"<Override PartName="/{name}" ContentType="{kind}"/>"#
            );
        }
    }
    out.push_str("</Types>");
    out
}

/// Encodes the drawing as a .vsdx file.
pub fn write(drawing: &Drawing) -> zip::result::ZipResult<Vec<u8>> {
    let parts = parts(drawing);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", options)?;
    zip.write_all(content_types(&parts).as_bytes())?;
    for (name, _, content) in &parts {
        zip.start_file(name.as_str(), options)?;
        zip.write_all(content.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}
