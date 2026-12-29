use super::{Figure, Point, Shape};

const LEAST_REACH: f64 = 3.0;

fn is_in_box(point: Point, corner: Point, (width, height): (i32, i32)) -> bool {
    let away = point - corner;
    (0..width).contains(&away.x) && (0..height).contains(&away.y)
}

fn square(point: Point) -> i64 {
    let (x, y) = (i64::from(point.x), i64::from(point.y));
    x * x + y * y
}

fn distance_to_line(point: Point, from: Point, to: Point) -> f64 {
    let (along, away) = (to - from, point - from);
    let length = square(along) as f64;
    let dot = f64::from(along.x) * f64::from(away.x) + f64::from(along.y) * f64::from(away.y);
    let part = if length > 0.0 { (dot / length).clamp(0.0, 1.0) } else { 0.0 };
    (f64::from(away.x) - part * f64::from(along.x)).hypot(f64::from(away.y) - part * f64::from(along.y))
}

fn is_in_polygon(point: Point, corners: &[Point]) -> bool {
    let (x, y) = (f64::from(point.x) + 0.5, f64::from(point.y) + 0.5);
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let crossed = sides.filter(|(one, other)| {
        let (top, bottom) = (f64::from(one.y), f64::from(other.y));
        (top > y) != (bottom > y) && x < f64::from(one.x) + (y - top) / (bottom - top) * f64::from(other.x - one.x)
    });
    crossed.count() % 2 == 1
}

fn has(figure: &Figure, point: Point, size: impl FnOnce(&Shape) -> (i32, i32)) -> bool {
    let at = figure.at;
    match &figure.shape {
        Shape::Line { to, width } => distance_to_line(point, at, *to) <= (f64::from(*width) / 2.0).max(LEAST_REACH),
        Shape::Path { points, width, .. } => {
            let reach = (f64::from(*width) / 2.0).max(LEAST_REACH);
            points.windows(2).any(|pair| distance_to_line(point - at, pair[0], pair[1]) <= reach)
        }
        Shape::Rect { width, height, .. } | Shape::ClientImagePart { width, height, .. } => {
            is_in_box(point, at, (*width as i32, *height as i32))
        }
        Shape::Circle { radius } => square(point - at) <= i64::from(*radius).pow(2),
        Shape::Polygon(corners) => is_in_polygon(point - at, corners),
        shape @ (Shape::Image(_) | Shape::Text { is_centred: false, .. }) => is_in_box(point, at, size(shape)),
        shape => {
            let (width, height) = size(shape);
            is_in_box(point, at - Point { x: width / 2, y: height / 2 }, (width, height))
        }
    }
}

/// The number of what is in a point: the last one drawn, among those with a number. `size` says how large a text or a picture is.
pub fn figure_at<'f>(
    figures: impl DoubleEndedIterator<Item = &'f Figure>,
    point: Point,
    without: Option<u32>,
    mut size: impl FnMut(&Shape) -> (i32, i32),
) -> Option<u32> {
    let numbered = figures.rev().filter(|figure| figure.id.is_some() && (without.is_none() || figure.id != without));
    let mut there = numbered.filter(|figure| has(figure, point, &mut size));
    there.next().and_then(|figure| figure.id)
}

#[cfg(test)]
mod tests {
    use super::super::Sketch;
    use super::*;

    fn at(figures: &[Figure], point: (i32, i32)) -> Option<u32> {
        figure_at(figures.iter(), point.into(), None, |_| (20, 10))
    }

    #[test]
    fn what_is_drawn_later_is_touched_first() {
        let mut draw = Sketch::default();
        draw.rect((0, 0), (100, 100)).id(1);
        draw.circle((50, 50), 10).id(2);
        draw.rect((40, 40), (20, 20));
        let figures = draw.into_figures();
        assert_eq!([(50, 50), (60, 50), (61, 50), (100, 5)].map(|point| at(&figures, point)), [Some(2), Some(2), Some(1), None]);
        assert_eq!(figure_at(figures.iter(), (50, 50).into(), Some(2), |_| (0, 0)), Some(1));
    }

    #[test]
    fn each_shape_is_touched_where_it_is_seen() {
        let mut draw = Sketch::default();
        draw.polygon([(0, 8), (16, 0), (32, 8), (16, 16)]).id(1);
        draw.line((100, 0), (100, 50)).id(2);
        draw.text("Hi", (200, 100)).id(3);
        draw.text("Hi", (300, 100)).centred().id(4);
        draw.client_image_part("icons", ((19, 0), (19, 19)), (400, 100)).id(5);
        let figures = draw.into_figures();
        assert_eq!([(16, 8), (2, 2), (30, 14)].map(|point| at(&figures, point)), [Some(1), None, None]);
        assert_eq!([(102, 20), (104, 20), (100, 54)].map(|point| at(&figures, point)), [Some(2), None, None]);
        assert_eq!([(200, 100), (195, 98), (291, 96), (311, 100)].map(|point| at(&figures, point)), [Some(3), None, Some(4), None]);
        assert_eq!([(400, 100), (418, 118), (419, 100), (399, 100)].map(|point| at(&figures, point)), [Some(5), Some(5), None, None]);
    }
}
