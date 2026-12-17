//! L1 symbol library format: vector graphics plus connection points.
//!
//! Coordinates are in millimetres, x to the right and y downwards. The
//! built-in symbols are drawn in-house following the conventions of GB/T 4728.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds {
        min: Point::new(f32::INFINITY, f32::INFINITY),
        max: Point::new(f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    pub fn include(&mut self, p: Point) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }

    pub fn union(mut self, other: Bounds) -> Bounds {
        self.include(other.min);
        self.include(other.max);
        self
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    pub fn intersects(&self, other: &Bounds) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    pub fn expand(self, margin: f32) -> Bounds {
        Bounds {
            min: Point::new(self.min.x - margin, self.min.y - margin),
            max: Point::new(self.max.x + margin, self.max.y + margin),
        }
    }

    pub fn translate(self, offset: Point) -> Bounds {
        Bounds {
            min: Point::new(self.min.x + offset.x, self.min.y + offset.y),
            max: Point::new(self.max.x + offset.x, self.max.y + offset.y),
        }
    }

    pub fn center(&self) -> Point {
        Point::new(
            (self.min.x + self.max.x) / 2.0,
            (self.min.y + self.max.y) / 2.0,
        )
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }
}

/// A stroked graphic element of a symbol.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Shape {
    Line { from: Point, to: Point },
    Rect { min: Point, max: Point },
    Circle { center: Point, radius: f32 },
}

impl Shape {
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        match self {
            Shape::Line { from, to } => {
                b.include(*from);
                b.include(*to);
            }
            Shape::Rect { min, max } => {
                b.include(*min);
                b.include(*max);
            }
            Shape::Circle { center, radius } => {
                b.include(Point::new(center.x - radius, center.y - radius));
                b.include(Point::new(center.x + radius, center.y + radius));
            }
        }
        b
    }
}

/// Direction in which a wire leaves a pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Unit vector (y down).
    pub fn vector(self) -> Point {
        match self {
            Direction::Up => Point::new(0.0, -1.0),
            Direction::Down => Point::new(0.0, 1.0),
            Direction::Left => Point::new(-1.0, 0.0),
            Direction::Right => Point::new(1.0, 0.0),
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Direction::Up | Direction::Down)
    }

    /// The direction after rotating clockwise by `quarter_turns` × 90°.
    pub fn rotated(self, quarter_turns: u16) -> Direction {
        let order = [
            Direction::Up,
            Direction::Right,
            Direction::Down,
            Direction::Left,
        ];
        let start = order.iter().position(|d| *d == self).unwrap_or(0);
        order[(start + usize::from(quarter_turns % 4)) % 4]
    }
}

/// A connection point of a symbol, mapped to a pin of the represented device.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SymbolPin {
    pub name: String,
    pub position: Point,
    pub direction: Direction,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    /// Letter code of new devices placed with this symbol (IEC 81346-2), e.g. `K`.
    pub letter_code: String,
    pub shapes: Vec<Shape>,
    pub pins: Vec<SymbolPin>,
}

impl Symbol {
    pub fn bounds(&self) -> Bounds {
        self.shapes
            .iter()
            .map(Shape::bounds)
            .fold(Bounds::EMPTY, Bounds::union)
    }
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Shape {
    Shape::Line {
        from: Point::new(x1, y1),
        to: Point::new(x2, y2),
    }
}

fn pin(name: &str, x: f32, y: f32, direction: Direction) -> SymbolPin {
    SymbolPin {
        name: name.into(),
        position: Point::new(x, y),
        direction,
    }
}

static LIBRARY: std::sync::LazyLock<Vec<Symbol>> = std::sync::LazyLock::new(builtin);

/// The built-in symbol library.
pub fn library() -> &'static [Symbol] {
    &LIBRARY
}

/// Looks up a built-in symbol by name.
pub fn get(name: &str) -> Option<&'static Symbol> {
    LIBRARY.iter().find(|s| s.name == name)
}

/// Built-in symbols: coil, normally open contact, normally closed contact, terminal.
pub fn builtin() -> Vec<Symbol> {
    vec![
        Symbol {
            name: "coil".into(),
            letter_code: "K".into(),
            shapes: vec![
                Shape::Rect {
                    min: Point::new(-5.0, -3.0),
                    max: Point::new(5.0, 3.0),
                },
                line(0.0, -8.0, 0.0, -3.0),
                line(0.0, 3.0, 0.0, 8.0),
            ],
            pins: vec![
                pin("A1", 0.0, -8.0, Direction::Up),
                pin("A2", 0.0, 8.0, Direction::Down),
            ],
        },
        Symbol {
            name: "no_contact".into(),
            letter_code: "S".into(),
            shapes: vec![
                line(0.0, -8.0, 0.0, -4.0),
                line(0.0, 4.0, 0.0, 8.0),
                line(0.0, 4.0, -3.5, -3.0),
            ],
            pins: vec![
                pin("13", 0.0, -8.0, Direction::Up),
                pin("14", 0.0, 8.0, Direction::Down),
            ],
        },
        Symbol {
            name: "nc_contact".into(),
            letter_code: "S".into(),
            shapes: vec![
                line(0.0, -8.0, 0.0, -4.0),
                line(0.0, -4.0, 2.0, -4.0),
                line(0.0, 4.0, 0.0, 8.0),
                line(0.0, 4.0, 3.0, -5.0),
            ],
            pins: vec![
                pin("11", 0.0, -8.0, Direction::Up),
                pin("12", 0.0, 8.0, Direction::Down),
            ],
        },
        Symbol {
            name: "terminal".into(),
            letter_code: "X".into(),
            shapes: vec![
                Shape::Circle {
                    center: Point::new(0.0, 0.0),
                    radius: 1.5,
                },
                line(0.0, -8.0, 0.0, -1.5),
                line(0.0, 1.5, 0.0, 8.0),
            ],
            pins: vec![
                pin("1", 0.0, -8.0, Direction::Up),
                pin("2", 0.0, 8.0, Direction::Down),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_rotate_clockwise() {
        assert_eq!(Direction::Up.rotated(1), Direction::Right);
        assert_eq!(Direction::Left.rotated(3), Direction::Down);
        assert_eq!(Direction::Down.rotated(4), Direction::Down);
    }

    #[test]
    fn library_lookup() {
        assert_eq!(get("coil").map(|s| s.letter_code.as_str()), Some("K"));
        assert!(get("missing").is_none());
        assert_eq!(library().len(), 4);
    }

    #[test]
    fn builtin_pins_lie_on_the_symbol_outline() {
        for symbol in builtin() {
            let bounds = symbol.bounds();
            assert!(!symbol.pins.is_empty(), "{}", symbol.name);
            for pin in &symbol.pins {
                assert!(
                    bounds.contains(pin.position),
                    "{} {}",
                    symbol.name,
                    pin.name
                );
            }
        }
    }
}

/// Format name stored in symbol library files.
pub const LIBRARY_FORMAT: &str = "elec-craft-symbols";
pub const LIBRARY_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    format: String,
    version: u32,
    symbols: Vec<Symbol>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LibraryError {
    /// Not a symbol library file, or malformed.
    Format(String),
    /// Written by a newer, unsupported version.
    Version(u32),
}

/// Serializes symbols as a symbol library file (JSON).
pub fn write_library(symbols: &[Symbol]) -> String {
    let file = LibraryFile {
        format: LIBRARY_FORMAT.into(),
        version: LIBRARY_VERSION,
        symbols: symbols.to_vec(),
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

pub fn read_library(text: &str) -> Result<Vec<Symbol>, LibraryError> {
    let file: LibraryFile =
        serde_json::from_str(text).map_err(|e| LibraryError::Format(e.to_string()))?;
    if file.format != LIBRARY_FORMAT {
        return Err(LibraryError::Format(file.format));
    }
    if file.version > LIBRARY_VERSION {
        return Err(LibraryError::Version(file.version));
    }
    Ok(file.symbols)
}

#[cfg(test)]
mod library_tests {
    use super::*;

    #[test]
    fn library_files_round_trip_and_are_validated() {
        let text = write_library(library());
        assert_eq!(read_library(&text).unwrap(), library());
        assert!(matches!(read_library("{}"), Err(LibraryError::Format(_))));
        let newer = text.replace("\"version\": 1", "\"version\": 99");
        assert_eq!(read_library(&newer), Err(LibraryError::Version(99)));
    }
}
