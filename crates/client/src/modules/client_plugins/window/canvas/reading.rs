use plugins::limits::{
    LARGEST_LETTERS, MOST_CORNERS, MOST_FIGURES, MOST_LETTERS_TOGETHER, MOST_MODELS, MOST_POINTS, MOST_POINTS_TOGETHER, MOST_WRITTEN,
};
use plugins::phrases::Phrases;
use plugins::ui::{Figure, Layer, Point, Shape, Whole};

use crate::modules::client_plugins::window::tidy::shorten;

const FARTHEST: i32 = 100_000;
const LARGEST: u32 = 100_000;
const LARGEST_RADIUS: u32 = 4_000;
const THICKEST: u32 = 1_000;
const LONGEST_TEXT: usize = 500;

#[derive(Debug, Default)]
pub struct Read {
    written: Layer,
    figures: Vec<Figure>,
}

pub fn figures(layers: &[Read]) -> impl DoubleEndedIterator<Item = &Figure> {
    layers.iter().flat_map(|layer| &layer.figures)
}

fn near(point: &mut Point) {
    (point.x, point.y) = (point.x.clamp(-FARTHEST, FARTHEST), point.y.clamp(-FARTHEST, FARTHEST));
}

fn tidy(figure: &mut Figure) {
    near(&mut figure.at);
    figure.opacity = figure.opacity.min(100);
    match &mut figure.shape {
        Shape::Line { to, width } => {
            near(to);
            *width = (*width).clamp(1, THICKEST);
        }
        Shape::Path { points, width, fills_to, .. } => {
            points.truncate(MOST_POINTS);
            points.iter_mut().for_each(near);
            *width = (*width).clamp(1, THICKEST);
            *fills_to = fills_to.map(|y| y.clamp(-FARTHEST, FARTHEST));
        }
        Shape::Rect { width, height, round } => {
            (*width, *height, *round) = ((*width).min(LARGEST), (*height).min(LARGEST), (*round).min(LARGEST));
        }
        Shape::Circle { radius } => *radius = (*radius).min(LARGEST_RADIUS),
        Shape::Polygon(corners) => {
            corners.truncate(MOST_CORNERS);
            corners.iter_mut().for_each(near);
        }
        Shape::Text { text, size, .. } => {
            shorten(text, LONGEST_TEXT);
            *size = (*size).clamp(1, LARGEST_LETTERS);
        }
        Shape::FurniIcon(text) | Shape::Furni(text, _) | Shape::Badge(text) | Shape::ClientImage(text) => shorten(text, LONGEST_TEXT),
        Shape::Part { of, width, height, .. } => {
            if let Whole::ClientImage(name) = of {
                shorten(name, LONGEST_TEXT);
            }
            (*width, *height) = ((*width).min(LARGEST), (*height).min(LARGEST));
        }
        Shape::Avatar { figure, .. } => shorten(figure, LONGEST_TEXT),
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Load {
    figures: usize,
    points: usize,
    letters: usize,
    models: usize,
}

impl Load {
    const MOST: Self = Self { figures: MOST_FIGURES, points: MOST_POINTS_TOGETHER, letters: MOST_LETTERS_TOGETHER, models: MOST_MODELS };

    fn of(figure: &Figure) -> Self {
        let one = Self { figures: 1, ..Self::default() };
        match &figure.shape {
            Shape::Path { points, .. } | Shape::Polygon(points) => Self { points: points.len(), ..one },
            Shape::Text { text, .. } => Self { letters: text.len(), ..one },
            Shape::Avatar { .. } | Shape::Furni(..) => Self { models: 1, ..one },
            _ => one,
        }
    }

    fn take(&mut self, load: Self) -> bool {
        let left = |room: usize, taken: usize| room.checked_sub(taken);
        let rest = || {
            Some(Self {
                figures: left(self.figures, load.figures)?,
                points: left(self.points, load.points)?,
                letters: left(self.letters, load.letters)?,
                models: left(self.models, load.models)?,
            })
        };
        let rest = rest();
        *self = rest.unwrap_or(*self);
        rest.is_some()
    }
}

pub struct Reader<'p> {
    phrases: &'p Phrases,
    room: Load,
    bytes: usize,
}

impl<'p> Reader<'p> {
    pub fn new(phrases: &'p Phrases) -> Self {
        Self { phrases, room: Load::MOST, bytes: MOST_WRITTEN }
    }

    fn load(layer: &Read) -> Load {
        layer.figures.iter().map(Load::of).fold(Load::default(), |all, one| Load {
            figures: all.figures + one.figures,
            points: all.points + one.points,
            letters: all.letters + one.letters,
            models: all.models + one.models,
        })
    }

    pub fn knows(&mut self, layers: &[Read], written: &[Layer]) -> bool {
        layers.iter().map(|layer| &layer.written).eq(written) && layers.iter().all(|layer| self.room.take(Self::load(layer)))
    }

    pub fn read(&mut self, written: Vec<Layer>, before: &mut [Read]) -> Vec<Read> {
        let mut layers = Vec::with_capacity(written.len().min(MOST_FIGURES));
        for (at, written) in written.into_iter().take(MOST_FIGURES).enumerate() {
            let known = before.get_mut(at).filter(|known| known.written == written);
            if let Some(known) = known.filter(|known| self.room.take(Self::load(known))) {
                layers.push(std::mem::take(known));
                continue;
            }
            let Some(bytes) = self.bytes.checked_sub(written.weight()) else { break };
            self.bytes = bytes;
            let mut figures = written.figures();
            figures.truncate(self.room.figures);
            figures.iter_mut().for_each(tidy);
            figures.retain(|figure| self.room.take(Load::of(figure)));
            self.phrases.translate_figures(&mut figures);
            layers.push(Read { written, figures });
        }
        layers
    }
}

#[cfg(test)]
mod tests {
    use plugins::ui::{Kind, Memory, Sketch, Ui};

    use super::*;

    fn written(draw: impl FnOnce(&mut Sketch)) -> Vec<Layer> {
        let mut widgets = Ui::draw(&mut Memory::default(), None, |ui| _ = ui.canvas(10, 10, draw));
        match widgets.pop().map(|widget| widget.kind) {
            Some(Kind::Canvas(look)) => look.layers,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_layer_that_has_not_changed_is_not_read_again() {
        let phrases = Phrases::default();
        let draw = |length: i32| {
            written(|draw| {
                draw.layer(1, |draw| _ = draw.circle((1, 1), 1));
                draw.layer(length, |draw| _ = draw.line((0, 0), (length, 0)));
            })
        };
        let mut before = Reader::new(&phrases).read(draw(5), &mut []);
        let address = before[0].figures.as_ptr();
        let now = Reader::new(&phrases).read(draw(9), &mut before);
        assert_eq!((now[0].figures.as_ptr(), now.len()), (address, 2));
        assert!(matches!(now[1].figures[0].shape, Shape::Line { to: Point { x: 9, .. }, .. }));
    }

    #[test]
    fn a_drawing_without_end_is_cut_and_its_numbers_are_sane() {
        let phrases = Phrases::default();
        let many = written(|draw| (0..MOST_FIGURES + 5).for_each(|_| _ = draw.circle((i32::MAX, i32::MIN), u32::MAX)));
        let mut reader = Reader::new(&phrases);
        let layers = reader.read(many.clone(), &mut []);
        assert_eq!(figures(&layers).count(), MOST_FIGURES);
        assert_eq!(figures(&layers).next().map(|figure| figure.at), Some(Point { x: FARTHEST, y: -FARTHEST }));
        assert_eq!(figures(&reader.read(many, &mut [])).count(), 0, "all the canvases of a view share the room");
        let corners = written(|draw| _ = draw.polygon((0..200).map(|at| (at, at))));
        let read = Reader::new(&phrases).read(corners, &mut []);
        assert!(matches!(&read[0].figures[0].shape, Shape::Polygon(corners) if corners.len() == MOST_CORNERS));
    }
}
