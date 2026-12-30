use ahash::AHashMap;
use plugins::limits::LARGEST_LETTERS;
use plugins::ui::{Figure, Point, Shape, Whole};
use render::{Clip, DrawList, Quad};

use super::curve::{self, Spot};
use super::glides::Glides;
use super::mask::{self, Bounds, Mask};
use super::reading::{Read, figures};
use super::shapes::{Brush, Ink};
use super::view::View;
use crate::engine::text::{FontFace, Style, TextCache};
use crate::host::State;
use crate::imaging::furni_image::Side;
use crate::modules::client_plugins::cover::Cover;
use crate::modules::client_plugins::window::pictures::{FURNI_VIEW, ICON, Painter, Subject, avatar_size};
use crate::windows::settled;

const FACE: &str = "Ubuntu";
const BLACK: u32 = 0;
const DISABLED: f32 = 0.5;
const FILLED: f32 = 0.4;
const LETTERS_AT_ONCE: usize = 4;

pub type Sizes = AHashMap<Box<str>, (i32, i32)>;

pub fn image_sizes<'f>(figures: impl Iterator<Item = &'f Figure>, plugin: &Cover) -> Sizes {
    let mut sizes = Sizes::default();
    for figure in figures {
        if let Shape::Image(image) = &figure.shape
            && !sizes.contains_key(image.file())
            && let Some(size) = plugin.images().size(image.file())
        {
            sizes.insert(image.file().into(), size);
        }
    }
    sizes
}

fn letters(size: u32, zoom: i32, is_bold: bool, color: u32) -> Style {
    let size = (size.max(1) * zoom as u32).min(LARGEST_LETTERS);
    Style::new(FontFace::of(FACE, is_bold, false), size as u16, color)
}

pub fn size_of(shape: &Shape, images: &Sizes, text: &mut TextCache) -> (i32, i32) {
    match shape {
        Shape::Text { text: words, size, is_bold, .. } => {
            let style = letters(*size, 1, *is_bold, BLACK);
            (text.width(style, words).ceil() as i32, text.line_height(style).ceil() as i32)
        }
        Shape::Image(image) => images.get(image.file()).copied().unwrap_or_default(),
        Shape::ClientImage(name) => images.get(name.as_str()).copied().unwrap_or_default(),
        Shape::Part { width, height, .. } => (*width as i32, *height as i32),
        Shape::Furni(..) => FURNI_VIEW,
        Shape::Avatar { is_head, .. } => avatar_size(*is_head),
        Shape::FurniIcon(_) | Shape::Badge(_) => (ICON, ICON),
        _ => (0, 0),
    }
}

pub fn comes_from_the_hotel(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::ClientImage(_)
            | Shape::Part { of: Whole::ClientImage(_), .. }
            | Shape::FurniIcon(_)
            | Shape::Furni(..)
            | Shape::Avatar { .. }
            | Shape::Badge(_)
    )
}

fn subject(shape: &Shape) -> Option<Subject<'_>> {
    Some(match shape {
        Shape::Image(image) => Subject::Image(image.file().into()),
        Shape::FurniIcon(name) => Subject::Furni(name.as_str().into(), None),
        Shape::Furni(name, look) => Subject::FurniView(name.as_str().into(), *look, Side::Full),
        Shape::Avatar { figure, facing, is_head } => Subject::Avatar { figure: figure.as_str().into(), facing: *facing, is_head: *is_head },
        Shape::Badge(code) => Subject::Badge(code.as_str().into()),
        Shape::ClientImage(name) => Subject::Client(name.as_str().into()),
        Shape::Part { of, from, width, height } => {
            let area = [from.x, from.y, *width as i32, *height as i32];
            match of {
                Whole::Image(image) => Subject::ImagePart(image.file().into(), area),
                Whole::ClientImage(name) => Subject::ClientPart(name.as_str().into(), area),
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn enlarged(quad: Quad, zoom: i32) -> Quad {
    let by = |sides: [f32; 2]| sides.map(|side| side * zoom as f32);
    let clip = match quad.clip {
        Clip::None => Clip::None,
        Clip::Rect { x, y, w, h } => {
            let ([x, y], [w, h]) = (by([x, y]), by([w, h]));
            Clip::Rect { x, y, w, h }
        }
        Clip::Circle { cx, cy, r } => {
            let ([cx, cy], [r, _]) = (by([cx, cy]), by([r, 0.0]));
            Clip::Circle { cx, cy, r }
        }
    };
    Quad { origin: by(quad.origin), axis_x: by(quad.axis_x), axis_y: by(quad.axis_y), clip, ..quad }
}

fn seen_through(quad: Quad, color: u32) -> Quad {
    let [_, red, green, blue] = color.to_be_bytes();
    let mixed = |own: u8, glass: u8| (u16::from(own) * u16::from(glass) / u16::from(u8::MAX)) as u8;
    let [own_red, own_green, own_blue, alpha] = quad.color;
    Quad { color: [mixed(own_red, red), mixed(own_green, green), mixed(own_blue, blue), alpha], ..quad }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Done,
    Pending,
}

impl Progress {
    fn of(quads: &[Quad]) -> Self {
        if quads.iter().all(settled) { Self::Done } else { Self::Pending }
    }
}

#[derive(Default)]
pub struct Easel {
    painter: Painter,
    words: DrawList,
    picture: Vec<Quad>,
    mask: Mask,
    pub sizes: Sizes,
}

pub struct Shown<'a> {
    pub layers: &'a [Read],
    pub images: &'a Sizes,
    pub view: View,
    pub size: (i32, i32),
    pub is_enabled: bool,
    pub dragged: Option<(u32, Point)>,
    pub glides: &'a Glides,
    pub now: f64,
}

impl Easel {
    pub fn paint(&mut self, state: &mut State, plugin: &Cover, shown: &Shown<'_>, out: &mut Vec<Quad>) -> Progress {
        out.clear();
        let mut brush = Brush::new(shown.view, state.screen.white, shown.size, out);
        let is_dragged = |figure: &&Figure| shown.dragged.is_some_and(|(id, _)| figure.id == Some(id));
        for figure in figures(shown.layers).filter(|figure| !is_dragged(figure)) {
            self.figure(state, plugin, shown, (figure, figure.at + shown.glides.offset(figure, shown.now)), &mut brush);
        }
        let by = shown.dragged.map_or(Point::default(), |(_, by)| by);
        for figure in figures(shown.layers).filter(is_dragged) {
            self.figure(state, plugin, shown, (figure, figure.at + by), &mut brush);
        }
        Progress::of(out)
    }

    fn figure(&mut self, state: &mut State, plugin: &Cover, shown: &Shown<'_>, (figure, at): (&Figure, Point), brush: &mut Brush<'_>) {
        let opacity = f32::from(figure.opacity) / 100.0 * if shown.is_enabled { 1.0 } else { DISABLED };
        let color = figure.color.map(|color| color.number());
        let ink = Ink { color: color.unwrap_or(BLACK), opacity };
        let border = figure.border.map(|border| Ink { color: border.number(), opacity });
        if self.smooth_figure(figure, at, brush, (color.is_some() || border.is_none()).then_some(ink), border) {
            return;
        }
        match &figure.shape {
            Shape::Line { to, width } => brush.line(at, at + (*to - figure.at), *width, ink),
            Shape::Rect { width, height, .. } => {
                if color.is_some() || border.is_none() {
                    brush.rect(at, (*width, *height), ink);
                }
                if let Some(border) = border {
                    brush.frame(at, (*width, *height), border);
                }
            }
            Shape::Circle { radius } => {
                if color.is_some() || border.is_none() {
                    brush.disc(at, *radius, ink);
                }
                if let Some(border) = border {
                    brush.ring(at, *radius, radius.saturating_sub(1), border);
                }
            }
            Shape::Polygon(corners) => {
                if color.is_some() || border.is_none() {
                    brush.polygon(at, corners, ink);
                }
                if let Some(border) = border {
                    brush.outline(at, corners, border);
                }
            }
            Shape::Text { text, size, is_bold, is_centred } => {
                let style = letters(*size, brush.view.zoom, *is_bold, ink.color);
                let (mut x, mut y) = brush.view.on_screen(at);
                let letter = i32::from(style.size);
                let (across, down) = (letter * (text.len() as i32 + 1), letter * 2);
                if x > brush.size.0 + across || y > brush.size.1 + down || x < -across || y < -down {
                    return;
                }
                if !brush.has_time_for((across * letter) as usize / LETTERS_AT_ONCE) {
                    return;
                }
                if *is_centred {
                    x -= state.text.width(style, text).ceil() as i32 / 2;
                    y -= state.text.line_height(style).ceil() as i32 / 2;
                }
                self.words.quads.clear();
                state.text.draw(&mut self.words, style, x as f32, y as f32, text);
                self.words.quads.iter().for_each(|quad| brush.push(quad.opacity(quad.opacity * opacity)));
            }
            shape => self.picture(state, plugin, (shape, at), shown.images, (color, opacity), brush),
        }
    }

    fn smooth_figure(&mut self, figure: &Figure, at: Point, brush: &mut Brush<'_>, ink: Option<Ink>, border: Option<Ink>) -> bool {
        let zoom = brush.view.zoom as f32;
        let view = brush.view;
        let corner = |point: Point| {
            let (x, y) = view.on_screen(point);
            [x as f32, y as f32]
        };
        let middle = |point: Point| corner(point).map(|side| side + zoom / 2.0);
        match &figure.shape {
            Shape::Path { points, width, is_curved, fills_to } => {
                let points: Vec<Spot> = points.iter().map(|point| middle(at + *point)).collect();
                let points = if *is_curved && brush.has_time_for(points.len() * curve::MOST_STEPS as usize) {
                    curve::curved(&points)
                } else {
                    points
                };
                let bottom = fills_to.map(|y| corner(at + Point { x: 0, y })[1]);
                let Some(ink) = ink else { return true };
                if let Some(bottom) = bottom.filter(|_| points.len() > 1 && curve::goes_right(&points)) {
                    self.fill_below(brush, &points, bottom, ink);
                }
                self.stroke(brush, &points, *width as f32 * zoom, ink);
            }
            Shape::Line { to, width } if figure.is_smooth => {
                let points = [middle(at), middle(at + (*to - figure.at))];
                self.stroke(brush, &points, *width as f32 * zoom, ink.unwrap_or(Ink { color: BLACK, opacity: 1.0 }));
            }
            Shape::Circle { radius } if figure.is_smooth => {
                let (middle, radius) = (middle(at), *radius as f32 * zoom);
                self.solid(
                    brush,
                    Bounds::around([middle], radius + 1.0),
                    (ink, border),
                    (1, |spot| mask::in_a_circle(spot, middle, radius)),
                );
            }
            Shape::Rect { width, height, round } if *round > 0 => {
                let from = corner(at);
                let bounds = Bounds { from, to: [from[0] + *width as f32 * zoom, from[1] + *height as f32 * zoom] };
                self.solid(brush, bounds, (ink, border), (1, |spot| mask::in_a_box(spot, bounds, *round as f32 * zoom)));
            }
            Shape::Polygon(corners) if figure.is_smooth && corners.len() > 2 => {
                let corners: Vec<Spot> = corners.iter().map(|point| corner(at + *point)).collect();
                let bounds = Bounds::around(corners.iter().copied(), 1.0);
                self.solid(brush, bounds, (ink, border), (corners.len(), |spot| mask::in_a_polygon(spot, &corners)));
            }
            _ => return false,
        }
        true
    }

    fn stroke(&mut self, brush: &mut Brush<'_>, points: &[Spot], width: f32, ink: Ink) {
        self.mask.begin(brush, Bounds::around(points.iter().copied(), width / 2.0 + 1.0));
        self.mask.stroke(brush, points, width);
        self.mask.paint(brush, ink, |_| 1.0);
    }

    fn fill_below(&mut self, brush: &mut Brush<'_>, points: &[Spot], bottom: f32, ink: Ink) {
        let mut bounds = Bounds::around(points.iter().copied(), 0.0);
        let top = bounds.from[1];
        bounds.to[1] = bottom;
        self.mask.begin(brush, bounds);
        for pair in points.windows(2) {
            let [from, to] = [pair[0], pair[1]];
            let slope = (to[1] - from[1]) / (to[0] - from[0]);
            let piece = Bounds { from: [from[0], from[1].min(to[1]) - 1.0], to: [to[0], bottom] };
            let covered = |[x, y]: Spot| {
                let line = from[1] + (x - from[0]) * slope;
                if (from[0]..to[0]).contains(&x) { mask::part(y - line) } else { 0.0 }
            };
            self.mask.add(brush, piece, (1, covered));
        }
        let height = (bottom - top).max(1.0);
        self.mask.paint(brush, Ink { opacity: ink.opacity * FILLED, ..ink }, |y| ((bottom - y) / height).clamp(0.0, 1.0));
    }

    fn solid(
        &mut self,
        brush: &mut Brush<'_>,
        bounds: Bounds,
        (ink, border): (Option<Ink>, Option<Ink>),
        (steps, inside): (usize, impl Fn(Spot) -> f32),
    ) {
        let edge = brush.view.zoom as f32;
        let under = if border.is_some() { edge / 2.0 } else { 0.0 };
        if let Some(ink) = ink {
            self.mask.begin(brush, bounds);
            self.mask.add(brush, bounds, (steps, |spot| mask::part(inside(spot) - under)));
            self.mask.paint(brush, ink, |_| 1.0);
        }
        if let Some(border) = border {
            self.mask.begin(brush, bounds);
            let around = |spot| {
                let inside = inside(spot);
                mask::part(inside) - mask::part(inside - edge)
            };
            self.mask.add(brush, bounds, (steps, around));
            self.mask.paint(brush, border, |_| 1.0);
        }
    }

    fn picture(
        &mut self,
        state: &mut State,
        plugin: &Cover,
        (shape, at): (&Shape, Point),
        images: &Sizes,
        (color, opacity): (Option<u32>, f32),
        brush: &mut Brush<'_>,
    ) {
        let Some(subject) = subject(shape) else { return };
        self.painter.draw(state, plugin, &subject, &mut self.picture);
        if let (Shape::ClientImage(name), Some(quad)) = (shape, self.picture.first()) {
            self.sizes.entry(name.as_str().into()).or_insert((quad.axis_x[0] as i32, quad.axis_y[1] as i32));
        }
        let zoom = brush.view.zoom;
        let (mut x, mut y) = brush.view.on_screen(at);
        if !matches!(shape, Shape::Image(_) | Shape::ClientImage(_) | Shape::Part { .. }) {
            let (width, height) = size_of(shape, images, &mut state.text);
            (x, y) = (x - width / 2 * zoom, y - height / 2 * zoom);
        }
        for quad in &self.picture {
            let quad = enlarged(*quad, zoom).translated(x as f32, y as f32);
            let quad = color.map_or(quad, |color| seen_through(quad, color));
            brush.push(quad.opacity(quad.opacity * opacity));
        }
    }
}

#[cfg(test)]
mod tests {
    use platform::clock::{Duration, Instant};
    use plugin_host::{About, Package};
    use plugins::color::Color;
    use plugins::phrases::Phrases;
    use plugins::ui::{Kind, Memory, Sketch, Ui};
    use render::TexRect;

    use super::super::reading::Reader;
    use super::*;
    use crate::engine::Engine;
    use crate::host::Settings;

    #[test]
    fn a_picture_gets_larger_by_whole_pixels_with_what_cuts_it() {
        let clip = Clip::Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 };
        let quad = Quad::sprite(TexRect { w: 10, h: 5, ..TexRect::default() }, 2.0, 3.0, false).clip(clip);
        let large = enlarged(quad, 3);
        assert_eq!((large.origin, large.axis_x, large.axis_y), ([6.0, 9.0], [30.0, 0.0], [0.0, 15.0]));
        assert_eq!(large.clip, Clip::Rect { x: 3.0, y: 6.0, w: 9.0, h: 12.0 });
    }

    #[test]
    fn a_drawing_is_not_kept_until_its_texts_and_its_pictures_have_arrived() {
        let of = |page| Progress::of(&[Quad::sprite(TexRect { page, ..TexRect::default() }, 0.0, 0.0, false)]);
        assert_eq!(of(0), Progress::Done);
        assert_eq!([crate::engine::text::PENDING_PAGE, crate::engine::compose::PENDING_PAGE].map(of), [Progress::Pending; 2]);
    }

    type Evil<'e> = (&'e str, &'e dyn Fn(&mut Sketch));

    fn time_of(draw: impl Fn(&mut Sketch)) -> Duration {
        let mut engine = Engine::new(Settings::default(), |_| {});
        let plugin = Cover::new(Package::empty(About::default()), "en");
        let mut widgets = Ui::draw(&mut Memory::default(), None, |ui| _ = ui.canvas(2_000, 2_000, draw));
        let Some(Kind::Canvas(look)) = widgets.pop().map(|widget| widget.kind) else { panic!("a canvas") };
        let start = Instant::now();
        let phrases = Phrases::default();
        let layers = Reader::new(&phrases).read(look.layers, &mut []);
        let mut glides = Glides::default();
        glides.follow(figures(&layers), 0.0);
        let view = View { zoom: 16, shift: (0, 0) };
        let size = (2_000, 2_000);
        let shown =
            Shown { layers: &layers, images: &Sizes::default(), view, size, is_enabled: true, dragged: None, glides: &glides, now: 0.0 };
        Easel::default().paint(&mut engine.state, &plugin, &shown, &mut Vec::new());
        start.elapsed()
    }

    #[test]
    fn no_drawing_takes_long_however_evil_it_is() {
        let far = |at: i32| (if at % 2 == 0 { i32::MIN } else { i32::MAX }, at * 7_919 % 2_000);
        let near = |at: i32| (at * 7_919 % 2_000, at * 6_997 % 2_000);
        let evils: [Evil; 9] = [
            ("lines without end", &|draw| (0..10_000).for_each(|_| _ = draw.path((0..1_000).map(far)).curved().width(u32::MAX))),
            ("curves", &|draw| (0..50).for_each(|_| _ = draw.path((0..1_000).map(near)).curved().width(900).fill_to(i32::MAX))),
            ("circles", &|draw| (0..10_000).for_each(|_| _ = draw.circle((60, 60), u32::MAX).smooth().border(Color::RED))),
            ("polygons", &|draw| (0..10_000).for_each(|_| _ = draw.polygon((0..64).map(near)).smooth().border(Color::RED))),
            ("sharp polygons", &|draw| (0..10_000).for_each(|_| _ = draw.polygon((0..64).map(near)).border(Color::RED))),
            ("boxes", &|draw| (0..10_000).for_each(|_| _ = draw.rect((0, 0), (u32::MAX, u32::MAX)).round(u32::MAX).border(Color::RED))),
            ("letters", &|draw| (0..10_000).for_each(|at| _ = draw.text("W".repeat(9_000), near(at)).size(u32::MAX))),
            ("things that slide", &|draw| (0..10_000).for_each(|at| _ = draw.circle(near(at as i32), 1).id(at).glide())),
            ("layers", &|draw| (0..100_000).for_each(|at| draw.layer(at, |draw| _ = draw.line(near(at), near(at + 1)).smooth()))),
        ];
        for (name, evil) in evils {
            let took = time_of(evil);
            assert!(took < Duration::from_millis(400), "{name}: {took:?}");
        }
    }

    #[test]
    fn a_glass_takes_away_the_colours_it_does_not_have() {
        let quad = Quad::sprite(TexRect::default(), 0.0, 0.0, false).tint(0xFF_80_40, 200);
        assert_eq!(seen_through(quad, 0xFF_FF_FF).color, [0xFF, 0x80, 0x40, 200]);
        assert_eq!(seen_through(quad, 0x00_FF_00).color, [0, 0x80, 0, 200]);
    }
}
