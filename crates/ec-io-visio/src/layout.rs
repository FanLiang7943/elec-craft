//! Page layout shared by the generated diagrams: A3 landscape pages with a
//! border, a title, the project and column headings, filled from top to bottom.

use ec_schematic::Anchor;
use ec_symbol::Point;

use crate::drawing::{Item, LinesItem, Page, Rgb, TextItem, rect};

pub const WIDTH: f32 = 420.0;
pub const HEIGHT: f32 = 297.0;
/// First content row.
pub const TOP: f32 = 42.0;
/// Content must end above this line.
pub const BOTTOM: f32 = 282.0;
pub const LINE: Rgb = Rgb(20, 20, 20);
pub const MUTED: Rgb = Rgb(90, 90, 90);
const BORDER: Rgb = Rgb(150, 150, 150);

/// A column heading: x position, text and alignment.
pub struct Heading {
    pub x: f32,
    pub text: String,
    pub anchor: Anchor,
}

/// Builds the pages of one diagram, starting a new page when one is full.
pub struct Pager {
    title: String,
    project: String,
    headings: Vec<Heading>,
    pub pages: Vec<Page>,
    pub items: Vec<Item>,
    /// Next free vertical position.
    pub y: f32,
    next_key: u32,
    has_content: bool,
}

impl Pager {
    pub fn new(title: String, project: String, headings: Vec<Heading>) -> Self {
        let mut pager = Self {
            title,
            project,
            headings,
            pages: Vec::new(),
            items: Vec::new(),
            y: TOP,
            next_key: 0,
            has_content: false,
        };
        pager.start_page();
        pager
    }

    fn start_page(&mut self) {
        self.items = vec![Item::Lines(LinesItem {
            lines: vec![
                rect(
                    Point::new(10.0, 10.0),
                    Point::new(WIDTH - 10.0, HEIGHT - 10.0),
                ),
                vec![Point::new(10.0, 34.0), Point::new(WIDTH - 10.0, 34.0)],
            ],
            color: BORDER,
            line_width: 0.25,
        })];
        self.items.push(Item::Text(TextItem::new(
            Point::new(20.0, 19.0),
            5.0,
            self.title.as_str(),
            Anchor::LeftCenter,
        )));
        self.items.push(Item::Text(
            TextItem::new(
                Point::new(WIDTH - 20.0, 19.0),
                3.0,
                self.project.as_str(),
                Anchor::RightCenter,
            )
            .color(MUTED),
        ));
        for h in &self.headings {
            self.items.push(Item::Text(
                TextItem::new(Point::new(h.x, 29.0), 2.5, h.text.as_str(), h.anchor).color(MUTED),
            ));
        }
        self.y = TOP;
        self.next_key = 0;
        self.has_content = false;
    }

    fn finish_page(&mut self) {
        let items = std::mem::take(&mut self.items);
        self.pages.push(Page {
            name: self.title.clone(),
            width_mm: WIDTH,
            height_mm: HEIGHT,
            items,
        });
    }

    /// Makes room for a block of `height` millimetres, on a new page if needed.
    pub fn reserve(&mut self, height: f32) {
        if self.has_content && self.y + height > BOTTOM {
            self.finish_page();
            self.start_page();
        }
        self.has_content = true;
    }

    /// A glue key unique on the current page.
    pub fn key(&mut self) -> u32 {
        let key = self.next_key;
        self.next_key += 1;
        key
    }

    pub fn push(&mut self, item: Item) {
        self.items.push(item);
    }

    pub fn finish(mut self) -> Vec<Page> {
        self.finish_page();
        self.pages
    }
}

/// A number without trailing zeros.
pub fn number(value: f64) -> String {
    let s = format!("{value:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
