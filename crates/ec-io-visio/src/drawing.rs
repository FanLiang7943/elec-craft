//! Backend-independent description of a Visio drawing. Coordinates are in
//! millimetres with the y axis pointing down, as everywhere in the model.

use ec_schematic::Anchor;
use ec_symbol::{Bounds, Point};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// A reusable shape definition (Visio master), drawn around its origin.
#[derive(Clone, PartialEq, Debug)]
pub struct Master {
    pub name: String,
    pub polylines: Vec<Vec<Point>>,
    pub circles: Vec<(Point, f32)>,
    /// Connection points, addressed by index.
    pub connections: Vec<Point>,
    pub color: Rgb,
    pub line_width: f32,
}

impl Master {
    /// Extent of the geometry and connection points, at least 1 mm in each direction.
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        let mut add = |p: Point| {
            b = b.union(Bounds { min: p, max: p });
        };
        for p in self.polylines.iter().flatten().chain(&self.connections) {
            add(*p);
        }
        for (c, r) in &self.circles {
            add(Point::new(c.x - r, c.y - r));
            add(Point::new(c.x + r, c.y + r));
        }
        if b.min.x > b.max.x {
            b = Bounds {
                min: Point::new(0.0, 0.0),
                max: Point::new(0.0, 0.0),
            };
        }
        for (min, max) in [(&mut b.min.x, &mut b.max.x), (&mut b.min.y, &mut b.max.y)] {
            if *max - *min < 1.0 {
                let mid = (*min + *max) / 2.0;
                *min = mid - 0.5;
                *max = mid + 0.5;
            }
        }
        b
    }
}

/// A Shape Data field: stable row name, localized label and value.
#[derive(Clone, PartialEq, Debug)]
pub struct DataField {
    pub name: &'static str,
    pub label: String,
    pub value: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TextItem {
    pub position: Point,
    /// Character height in millimetres.
    pub height: f32,
    pub text: String,
    pub anchor: Anchor,
    pub color: Rgb,
    /// Key for gluing connectors to the text at its anchor point.
    pub key: Option<u32>,
}

impl TextItem {
    pub fn new(position: Point, height: f32, text: impl Into<String>, anchor: Anchor) -> Self {
        Self {
            position,
            height,
            text: text.into(),
            anchor,
            color: Rgb(0, 0, 0),
            key: None,
        }
    }

    pub fn color(mut self, color: Rgb) -> Self {
        self.color = color;
        self
    }

    pub fn key(mut self, key: u32) -> Self {
        self.key = Some(key);
        self
    }

    /// Estimated text box (proportional font, average glyph width 0.6 × height).
    pub fn bounds(&self) -> Bounds {
        let width = self.text.chars().count() as f32 * self.height * 0.6 + 0.5;
        let x0 = match self.anchor {
            Anchor::LeftCenter => self.position.x,
            Anchor::Center => self.position.x - width / 2.0,
            Anchor::RightCenter => self.position.x - width,
        };
        let half = self.height * 0.8;
        Bounds {
            min: Point::new(x0, self.position.y - half),
            max: Point::new(x0 + width, self.position.y + half),
        }
    }
}

/// An instance of a master, with its texts and Shape Data.
#[derive(Clone, PartialEq, Debug)]
pub struct SymbolItem {
    pub key: u32,
    pub master: usize,
    pub position: Point,
    /// Clockwise rotation in degrees (multiple of 90).
    pub rotation: u16,
    pub data: Vec<DataField>,
    /// Texts grouped with the symbol so that they move together.
    pub texts: Vec<TextItem>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    /// Connection point `index` of the symbol or text with `key`.
    Glued {
        key: u32,
        index: u32,
    },
    Free,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ConnectorItem {
    pub from: End,
    pub to: End,
    /// At least two points: the start, bend points and the end.
    pub path: Vec<Point>,
    pub color: Rgb,
    pub line_width: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct LinesItem {
    pub lines: Vec<Vec<Point>>,
    pub color: Rgb,
    pub line_width: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Item {
    Lines(LinesItem),
    Text(TextItem),
    Symbol(SymbolItem),
    Connector(ConnectorItem),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Page {
    pub name: String,
    pub width_mm: f32,
    pub height_mm: f32,
    pub items: Vec<Item>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Drawing {
    pub title: String,
    pub masters: Vec<Master>,
    pub pages: Vec<Page>,
}

impl Drawing {
    /// Index of the master called `name`, created with `make` on first use.
    pub fn master(&mut self, name: &str, make: impl FnOnce() -> Master) -> usize {
        if let Some(i) = self.masters.iter().position(|m| m.name == name) {
            return i;
        }
        let mut master = make();
        master.name = name.to_owned();
        self.masters.push(master);
        self.masters.len() - 1
    }
}

/// A rectangle as a closed polyline.
pub fn rect(min: Point, max: Point) -> Vec<Point> {
    vec![
        min,
        Point::new(max.x, min.y),
        max,
        Point::new(min.x, max.y),
        min,
    ]
}
