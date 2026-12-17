use ec_model::{Model, SheetId, SymbolInstance, SymbolInstanceId, Wire, WireEnd, WireId};
use ec_symbol::{Bounds, Direction, Point, Symbol};

/// Placement grid in millimetres.
pub const GRID: f32 = 4.0;

pub fn snap(p: Point) -> Point {
    Point::new((p.x / GRID).round() * GRID, (p.y / GRID).round() * GRID)
}

fn quarter_turns(rotation: u16) -> u16 {
    (rotation / 90) % 4
}

/// Rotates clockwise (y down) by a multiple of 90°.
pub fn rotate(p: Point, rotation: u16) -> Point {
    match quarter_turns(rotation) {
        0 => p,
        1 => Point::new(-p.y, p.x),
        2 => Point::new(-p.x, -p.y),
        _ => Point::new(p.y, -p.x),
    }
}

/// Maps a symbol-local point to sheet coordinates.
pub fn to_sheet(instance: &SymbolInstance, p: Point) -> Point {
    let r = rotate(p, instance.rotation);
    Point::new(r.x + instance.x, r.y + instance.y)
}

pub fn symbol_of<'a>(model: &'a Model, instance: &SymbolInstance) -> Option<&'a Symbol> {
    model.symbol(&instance.symbol)
}

/// Sheet position and exit direction of a symbol pin.
pub fn pin_point(
    model: &Model,
    instance: &SymbolInstance,
    index: u32,
) -> Option<(Point, Direction)> {
    let pin = symbol_of(model, instance)?.pins.get(index as usize)?;
    Some((
        to_sheet(instance, pin.position),
        pin.direction.rotated(quarter_turns(instance.rotation)),
    ))
}

pub fn instance_bounds(model: &Model, instance: &SymbolInstance) -> Bounds {
    let local = symbol_of(model, instance).map_or(
        Bounds {
            min: Point::new(-2.0, -2.0),
            max: Point::new(2.0, 2.0),
        },
        Symbol::bounds,
    );
    let mut b = Bounds::EMPTY;
    for corner in [
        local.min,
        Point::new(local.max.x, local.min.y),
        local.max,
        Point::new(local.min.x, local.max.y),
    ] {
        b.include(to_sheet(instance, corner));
    }
    b
}

/// Position of a wire end and, for pin ends, the pin's exit direction.
pub fn end_point(model: &Model, end: &WireEnd) -> Option<(Point, Option<Direction>)> {
    match end {
        WireEnd::Pin { instance, index } => {
            let i = model.symbol_instances.get(instance)?;
            pin_point(model, i, *index).map(|(p, d)| (p, Some(d)))
        }
        WireEnd::OffSheet { x, y } => Some((Point::new(*x, *y), None)),
    }
}

/// Removes repeated points and middle points of straight runs.
fn simplify(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out.as_slice()
            && ((a.x == b.x && b.x == p.x) || (a.y == b.y && b.y == p.y))
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

/// Polyline of a wire. Without explicit vertices the wire leaves and enters
/// pins along their exit directions (one grid step) and is routed orthogonally.
pub fn wire_path(model: &Model, wire: &Wire) -> Option<Vec<Point>> {
    let (a, dir_a) = end_point(model, &wire.from)?;
    let (b, dir_b) = end_point(model, &wire.to)?;
    let mut path = vec![a];
    if !wire.vertices.is_empty() {
        path.extend(wire.vertices.iter().map(|v| Point::new(v[0], v[1])));
        path.push(b);
        return Some(simplify(orthogonalize(path)));
    } else {
        let stub = |p: Point, d: Option<Direction>| {
            d.map_or(p, |d| {
                let v = d.vector();
                Point::new(p.x + v.x * GRID, p.y + v.y * GRID)
            })
        };
        let (a2, b2) = (stub(a, dir_a), stub(b, dir_b));
        let vertical_first = match dir_b {
            Some(d) => d.is_vertical(),
            None => dir_a.is_none_or(Direction::is_vertical),
        };
        let corner = if vertical_first {
            Point::new(a2.x, b2.y)
        } else {
            Point::new(b2.x, a2.y)
        };
        path.extend([a2, corner, b2]);
    }
    path.push(b);
    Some(simplify(path))
}

/// Inserts corners so that consecutive points are axis-aligned.
fn orthogonalize(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len() * 2);
    for p in points {
        if let Some(&q) = out.last()
            && q.x != p.x
            && q.y != p.y
        {
            out.push(Point::new(q.x, p.y));
        }
        out.push(p);
    }
    out
}

/// Interior vertices after moving segment `index` of an orthogonal `path`
/// perpendicular to itself by `delta`. The end points stay fixed; `None` if the
/// segment does not exist or is not axis-aligned.
pub fn drag_segment(path: &[Point], index: usize, delta: Point) -> Option<Vec<[f32; 2]>> {
    if index + 1 >= path.len() {
        return None;
    }
    let (a, b) = (path[index], path[index + 1]);
    let horizontal = a.y == b.y && a.x != b.x;
    let vertical = a.x == b.x && a.y != b.y;
    if !horizontal && !vertical {
        return None;
    }
    let shift = |p: Point| {
        if horizontal {
            Point::new(p.x, p.y + delta.y)
        } else {
            Point::new(p.x + delta.x, p.y)
        }
    };
    let last = path.len() - 1;
    let mut points = path.to_vec();
    points[index] = shift(a);
    points[index + 1] = shift(b);
    if index + 1 == last {
        points.push(b);
    }
    if index == 0 {
        points.insert(0, a);
    }
    let points = simplify(points);
    Some(
        points[1..points.len() - 1]
            .iter()
            .map(|p| [p.x, p.y])
            .collect(),
    )
}

/// Index of the segment of `path` within `tolerance` of `p`.
pub fn segment_at(path: &[Point], p: Point, tolerance: f32) -> Option<usize> {
    path.windows(2)
        .position(|s| distance_to_segment(p, s[0], s[1]) <= tolerance)
}

/// What lies under a point on a sheet, in priority order pin > symbol > wire.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Pin {
        instance: SymbolInstanceId,
        index: u32,
    },
    Instance(SymbolInstanceId),
    Wire(WireId),
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a.x + t * dx, a.y + t * dy);
    ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt()
}

pub fn hit_test(model: &Model, sheet: SheetId, p: Point, tolerance: f32) -> Option<Hit> {
    let instances: Vec<&SymbolInstance> = model.instances_on(sheet).collect();
    for i in instances.iter().rev() {
        let count = symbol_of(model, i).map_or(0, |s| s.pins.len());
        for index in 0..count as u32 {
            if let Some((q, _)) = pin_point(model, i, index)
                && ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt() <= tolerance
            {
                return Some(Hit::Pin {
                    instance: i.id,
                    index,
                });
            }
        }
    }
    if let Some(i) = instances.iter().rev().find(|i| {
        instance_bounds(model, i)
            .expand(tolerance / 2.0)
            .contains(p)
    }) {
        return Some(Hit::Instance(i.id));
    }
    model.wires_on(sheet).find_map(|w| {
        let path = wire_path(model, w)?;
        path.windows(2)
            .any(|s| distance_to_segment(p, s[0], s[1]) <= tolerance)
            .then_some(Hit::Wire(w.id))
    })
}
