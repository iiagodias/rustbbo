use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use super::print::Print;
use super::shelf::Shelf;
use super::{Layer, Point};
use crate::color::Color;
use crate::objects::Look;
use crate::room::FurniLook;
use crate::ui::{Direction, Image};

const TEXT_SIZE: u32 = 12;

/// What one thing of a canvas is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Shape {
    /// A line to another point.
    Line { to: Point, width: u32 },
    /// A line that goes through several points, counted from its own.
    Path { points: Vec<Point>, width: u32, is_curved: bool, fills_to: Option<i32> },
    /// A rectangle.
    Rect { width: u32, height: u32, round: u32 },
    /// A circle around its point.
    Circle { radius: u32 },
    /// A shape with these corners, counted from its point.
    Polygon(Vec<Point>),
    /// A text.
    Text { text: String, size: u32, is_bold: bool, is_centred: bool },
    /// A picture of the plugin.
    Image(Image),
    /// The icon of a furni, by its name in the furni list.
    FurniIcon(String),
    /// A furni as it is in the room, by its name in the furni list.
    Furni(String, FurniLook),
    /// An avatar or its head.
    Avatar { figure: String, facing: Direction, is_head: bool },
    /// A badge, by its code.
    Badge(String),
    /// A picture of the client, by its name.
    ClientImage(String),
    /// A part of a picture: where it begins in it and its size.
    Part { of: Whole, from: Point, width: u32, height: u32 },
}

/// The picture a part is taken from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Whole {
    /// One of the plugin.
    Image(Image),
    /// One of the client, by its name.
    ClientImage(String),
}

/// One thing of a canvas: what it is, where it is and how it looks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    /// Where it is.
    pub at: Point,
    /// What it is.
    pub shape: Shape,
    /// Its colour, when it was said.
    pub color: Option<Color>,
    /// The colour of the line around it.
    pub border: Option<Color>,
    /// How much it covers what is behind, from 0 to 100.
    pub opacity: u8,
    /// Its number, to know that it is this one that is touched.
    pub id: Option<u32>,
    /// Whether the player can drag it.
    pub is_draggable: bool,
    /// Whether its edges are soft.
    pub is_smooth: bool,
    /// Whether it goes little by little to its place when that changes.
    pub glides: bool,
}

/// A layer with what it was drawn from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    key: u64,
    layer: Layer,
}

/// Where the closure of `ui.canvas` draws. What is drawn later goes over what was before.
#[derive(Debug, Default)]
pub struct Sketch {
    figures: Vec<Figure>,
    layers: Vec<Layer>,
    before: Vec<Kept>,
    kept: Vec<Kept>,
    is_inside_a_layer: bool,
}

fn hash_of(key: impl Hash) -> u64 {
    let mut hasher = Print::default();
    key.hash(&mut hasher);
    hasher.finish()
}

impl Sketch {
    pub(crate) fn draw(id: u32, shelf: &Shelf, draw: impl FnOnce(&mut Self)) -> Vec<Layer> {
        let mut sketch = Self { before: shelf.take(id), ..Self::default() };
        draw(&mut sketch);
        let (layers, kept) = sketch.finish();
        shelf.put(id, kept);
        layers
    }

    fn close(&mut self) {
        if !self.figures.is_empty() {
            self.layers.push(Layer::of(&self.figures));
            self.figures.clear();
        }
    }

    fn finish(mut self) -> (Vec<Layer>, Vec<Kept>) {
        self.close();
        (self.layers, self.kept)
    }

    #[cfg(test)]
    pub(super) fn into_figures(self) -> Vec<Figure> {
        self.finish().0.iter().flat_map(Layer::figures).collect()
    }

    /// Draws a part that only runs again when its key changes, for a drawing with many things. The key is all that the part
    /// depends on: `draw.layer(&self.heights, |draw| …)`. With one for each line of a map, only the lines that change cost
    /// anything.
    #[track_caller]
    pub fn layer(&mut self, key: impl Hash, view: impl FnOnce(&mut Self)) {
        if self.is_inside_a_layer {
            return view(self);
        }
        self.close();
        let key = hash_of(key);
        let known = self.before.get_mut(self.kept.len()).filter(|kept| kept.key == key).map(|kept| std::mem::take(&mut kept.layer));
        let draw = || {
            let mut inside = Self { is_inside_a_layer: true, ..Self::default() };
            view(&mut inside);
            Layer::of(&inside.figures)
        };
        let layer = match known {
            Some(known) => checked(known, draw),
            None => draw(),
        };
        self.layers.push(layer.clone());
        self.kept.push(Kept { key, layer });
    }

    fn put(&mut self, at: impl Into<Point>, shape: Shape) -> Drawn<'_> {
        let index = self.figures.len();
        self.figures.push(Figure {
            at: at.into(),
            shape,
            color: None,
            border: None,
            opacity: 100,
            id: None,
            is_draggable: false,
            is_smooth: false,
            glides: false,
        });
        Drawn { figure: &mut self.figures[index] }
    }

    /// A line from one point to another: `draw.line((0, 0), (40, 25)).color(Color::RED).width(2)`.
    pub fn line(&mut self, from: impl Into<Point>, to: impl Into<Point>) -> Drawn<'_> {
        self.put(from, Shape::Line { to: to.into(), width: 1 })
    }

    /// A line that goes through these points, up to 1000, with soft edges and round corners, such as the one of a chart:
    /// `draw.path(points).curved().fill_to(200)`.
    pub fn path<P: Into<Point>>(&mut self, points: impl IntoIterator<Item = P>) -> Drawn<'_> {
        let points = points.into_iter().map(Into::into).collect();
        self.put((0, 0), Shape::Path { points, width: 2, is_curved: false, fills_to: None }).smooth()
    }

    /// A rectangle, by its corner above on the left, its width and its height.
    pub fn rect(&mut self, corner: impl Into<Point>, (width, height): (u32, u32)) -> Drawn<'_> {
        self.put(corner, Shape::Rect { width, height, round: 0 })
    }

    /// A circle, by its middle.
    pub fn circle(&mut self, middle: impl Into<Point>, radius: u32) -> Drawn<'_> {
        self.put(middle, Shape::Circle { radius })
    }

    /// A shape with these corners, up to 64: `draw.polygon([(0, 8), (16, 0), (32, 8), (16, 16)])` is a tile.
    pub fn polygon<P: Into<Point>>(&mut self, corners: impl IntoIterator<Item = P>) -> Drawn<'_> {
        self.put((0, 0), Shape::Polygon(corners.into_iter().map(Into::into).collect()))
    }

    /// A text, by its corner above on the left.
    pub fn text(&mut self, text: impl ToString, corner: impl Into<Point>) -> Drawn<'_> {
        self.put(corner, Shape::Text { text: text.to_string(), size: TEXT_SIZE, is_bold: false, is_centred: false })
    }

    /// A picture of the plugin, by its corner above on the left: `draw.image(image!("tree.png"), (40, 25))`.
    pub fn image(&mut self, image: Image, corner: impl Into<Point>) -> Drawn<'_> {
        self.put(corner, Shape::Image(image))
    }

    /// A picture of the client, by its corner above on the left, to draw something as the client does. Its name is the one it has as
    /// the `src` of a view: `draw.client_image("floor_editor_tile_base_png", (40, 25))`.
    pub fn client_image(&mut self, name: impl ToString, corner: impl Into<Point>) -> Drawn<'_> {
        self.put(corner, Shape::ClientImage(name.to_string()))
    }

    /// The icon of a furni by its name in the furni list, with its middle there.
    pub fn furni_icon(&mut self, name: impl ToString, middle: impl Into<Point>) -> Drawn<'_> {
        self.put(middle, Shape::FurniIcon(name.to_string()))
    }

    /// A furni by its name in the furni list, as it is in the room, with its middle there.
    pub fn furni(&mut self, name: impl ToString, look: FurniLook, middle: impl Into<Point>) -> Drawn<'_> {
        self.put(middle, Shape::Furni(name.to_string(), look))
    }

    /// An avatar with this look, with its middle there.
    pub fn avatar(&mut self, look: &Look, middle: impl Into<Point>) -> Drawn<'_> {
        self.put(middle, Shape::Avatar { figure: look.figure.clone(), facing: Direction::SouthEast, is_head: false })
    }

    /// The head of an avatar with this look, with its middle there.
    pub fn head(&mut self, look: &Look, middle: impl Into<Point>) -> Drawn<'_> {
        self.put(middle, Shape::Avatar { figure: look.figure.clone(), facing: Direction::SouthEast, is_head: true })
    }

    /// A badge by its code, with its middle there.
    pub fn badge(&mut self, code: impl ToString, middle: impl Into<Point>) -> Drawn<'_> {
        self.put(middle, Shape::Badge(code.to_string()))
    }
}

#[cfg(target_family = "wasm")]
fn checked(known: Layer, _: impl FnOnce() -> Layer) -> Layer {
    known
}

#[cfg(not(target_family = "wasm"))]
#[track_caller]
fn checked(known: Layer, draw: impl FnOnce() -> Layer) -> Layer {
    let now = draw();
    assert!(known == now, "a layer of the canvas draws something else with the same key: put in its key everything it depends on");
    now
}

/// Something that has just been drawn in a canvas: how it looks and which one it is.
#[derive(Debug)]
pub struct Drawn<'s> {
    figure: &'s mut Figure,
}

impl Drawn<'_> {
    /// With this colour. A picture is seen as through a glass of it.
    pub fn color(self, color: Color) -> Self {
        self.figure.color = Some(color);
        self
    }

    /// With a line of this colour around it, for a rectangle, a circle or a polygon.
    pub fn border(self, color: Color) -> Self {
        self.figure.border = Some(color);
        self
    }

    /// How much it covers what is behind, from 0 to 100.
    pub fn opacity(self, percent: u8) -> Self {
        self.figure.opacity = percent.min(100);
        self
    }

    /// So many pixels thick, for a line.
    pub fn width(self, pixels: u32) -> Self {
        if let Shape::Line { width, .. } | Shape::Path { width, .. } = &mut self.figure.shape {
            *width = pixels;
        }
        self
    }

    /// Goes through the points of a path as a curve. When they go to the right it is never higher nor lower than they are, so a chart
    /// says nothing that is not true.
    pub fn curved(self) -> Self {
        if let Shape::Path { is_curved, .. } = &mut self.figure.shape {
            *is_curved = true;
        }
        self
    }

    /// Fills what is between a path that goes to the right and this height, with its colour, which fades away towards there.
    pub fn fill_to(self, y: i32) -> Self {
        if let Shape::Path { fills_to, .. } = &mut self.figure.shape {
            *fills_to = Some(y);
        }
        self
    }

    /// With its corners round, so many pixels, for a rectangle.
    pub fn round(self, pixels: u32) -> Self {
        if let Shape::Rect { round, .. } = &mut self.figure.shape {
            *round = pixels;
        }
        self
    }

    /// With soft edges, for a line, a circle or a polygon. Without it they are made of whole pixels, as everything in the game.
    pub fn smooth(self) -> Self {
        self.figure.is_smooth = true;
        self
    }

    /// When it changes place it goes there little by little, moved by the client, instead of jumping. It needs a number, which says
    /// that it is the same one as before.
    pub fn glide(self) -> Self {
        self.figure.glides = true;
        self
    }

    /// With letters of this size, for a text. They are of 12 when nothing is said.
    pub fn size(self, pixels: u32) -> Self {
        if let Shape::Text { size, .. } = &mut self.figure.shape {
            *size = pixels;
        }
        self
    }

    /// In bold, for a text.
    pub fn bold(self) -> Self {
        if let Shape::Text { is_bold, .. } = &mut self.figure.shape {
            *is_bold = true;
        }
        self
    }

    /// With its middle in the point, and not its corner, for a text.
    pub fn centred(self) -> Self {
        if let Shape::Text { is_centred, .. } = &mut self.figure.shape {
            *is_centred = true;
        }
        self
    }

    /// Only a part of it, for a picture that has several in one: where the part begins in the picture and its size. Its corner is then
    /// in the point: `draw.image(image!("icons.png"), (40, 25)).part((16, 0), (16, 16))`. It works with those of `image` and
    /// `client_image`.
    pub fn part(self, from: impl Into<Point>, (width, height): (u32, u32)) -> Self {
        let of = match &self.figure.shape {
            Shape::Image(image) => Whole::Image(image.clone()),
            Shape::ClientImage(name) => Whole::ClientImage(name.clone()),
            Shape::Part { of, .. } => of.clone(),
            _ => return self,
        };
        self.figure.shape = Shape::Part { of, from: from.into(), width, height };
        self
    }

    /// Where an avatar looks.
    pub fn facing(self, to: Direction) -> Self {
        if let Shape::Avatar { facing, .. } = &mut self.figure.shape {
            *facing = to;
        }
        self
    }

    /// Gives it a number, to know that it is this one that is touched. Several with the same number are one thing.
    pub fn id(self, number: u32) -> Self {
        self.figure.id = Some(number);
        self
    }

    /// Lets the player drag it, with everything that has its number. The client moves it while it is dragged, and
    /// `touch.dropped()` says where it was left: it goes back if the plugin does not draw it there.
    pub fn draggable(self) -> Self {
        self.figure.is_draggable = true;
        self
    }
}
