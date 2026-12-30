//! A place where a view draws whatever it wants, and what the player does in it.

#[cfg(any(not(target_family = "wasm"), feature = "host"))]
mod grip;
#[cfg(any(not(target_family = "wasm"), feature = "host"))]
mod hits;
mod layer;
mod point;
mod print;
mod shelf;
mod sight;
mod sketch;

use serde::{Deserialize, Serialize};

#[cfg(any(not(target_family = "wasm"), feature = "host"))]
#[doc(hidden)]
pub use self::grip::Grip;
#[cfg(any(not(target_family = "wasm"), feature = "host"))]
#[doc(hidden)]
pub use self::hits::figure_at;
#[doc(hidden)]
pub use self::layer::Layer;
pub use self::point::Point;
pub(super) use self::shelf::Shelf;
pub use self::sight::Sight;
use self::sketch::Kept;
pub use self::sketch::{Drawn, Figure, Shape, Sketch, Whole};
use super::widget::Change;
use crate::room::Held;

/// What the player did in a canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Gesture {
    /// The button went down. It ends in `Clicked` or in `Released`.
    Pressed,
    /// The pointer goes on with the button down. It is told once in each frame, with all its points in `path`. What is
    /// `draggable` is moved by the client, and this is not told.
    Dragged,
    /// The button went up after the pointer moved.
    Released,
    /// The button went up where it went down.
    Clicked,
    /// A click with the right button.
    RightClicked,
    /// The pointer is there with no button down. Only with `follow_pointer`.
    Hovered,
    /// The pointer is not over the canvas any more. Only with `follow_pointer`.
    Left,
    /// The wheel turned so many steps, up when it is more than 0. Only with `follow_wheel`.
    Wheel(i32),
}

/// What the player has just done in a canvas, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasTouch {
    /// What they did.
    pub gesture: Gesture,
    /// Where the pointer is.
    pub at: Point,
    /// Where the button went down, or the same as `at` when none is.
    pub from: Point,
    /// The number of what is there, or of what was there when the button went down.
    pub id: Option<u32>,
    /// The number of what is under the pointer now, without what is being dragged.
    pub over: Option<u32>,
    /// The points where the pointer has been since the last time it was told, and `at` is the last one. A fast movement skips
    /// some between two of them: `trail` has them all.
    pub path: Vec<Point>,
    /// The keys that are held.
    pub held: Held,
    #[doc(hidden)]
    pub is_dragging: bool,
    #[doc(hidden)]
    pub since: Point,
}

impl CanvasTouch {
    /// Every point the pointer has gone over since the last time it was told, one beside another, however fast it went. To paint or
    /// to touch squares: `for point in touch.trail() { … }`.
    pub fn trail(&self) -> Vec<Point> {
        let mut trail = Vec::new();
        let mut from = self.since;
        for &to in &self.path {
            let away = to - from;
            let steps = away.x.abs().max(away.y.abs());
            let part = |side: i32, step: i32| (i64::from(side) * i64::from(step) / i64::from(steps)) as i32;
            trail.extend((1..=steps).map(|step| from + Point { x: part(away.x, step), y: part(away.y, step) }));
            from = to;
        }
        if trail.is_empty() {
            trail.push(self.at);
        }
        trail
    }

    /// The number of what was clicked: `if let Some(id) = touch.clicked() { … }`.
    pub fn clicked(&self) -> Option<u32> {
        self.id.filter(|_| self.gesture == Gesture::Clicked)
    }

    /// The number of something `draggable` that has just been left in another place, and how much it moved.
    pub fn dropped(&self) -> Option<(u32, Point)> {
        self.id.filter(|_| self.is_dragging && self.gesture == Gesture::Released).map(|id| (id, self.at - self.from))
    }
}

/// What a canvas has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CanvasLook {
    /// How wide it is.
    pub width: u32,
    /// How high it is.
    pub height: u32,
    /// How many times larger the player can see it, or 0 when it always has its size.
    pub most_zoom: u32,
    /// Whether the player can move the drawing.
    pub is_movable: bool,
    /// Whether dragging where nothing has a number moves it.
    pub drags_to_move: bool,
    /// Whether it takes all the room there is in the window.
    pub is_stretched: bool,
    /// Whether it tells where the pointer is with no button down.
    pub follows_pointer: bool,
    /// Whether it tells when the wheel turns.
    pub follows_wheel: bool,
    /// How the plugin wants it to be seen, when it says it.
    pub sight: Option<Sight>,
    #[doc(hidden)]
    pub layers: Vec<Layer>,
}

impl CanvasLook {
    /// What is drawn, from what is behind to what is in front.
    pub fn figures(&self) -> Vec<Figure> {
        self.layers.iter().flat_map(Layer::figures).collect()
    }
}

/// A canvas that has just been drawn: how it is used, and what the player did in it.
#[derive(Debug)]
pub struct Canvas<'u> {
    look: &'u mut CanvasLook,
    tip: Option<&'u mut String>,
    touch: Option<CanvasTouch>,
    seen: Option<Sight>,
}

impl<'u> Canvas<'u> {
    pub(super) fn new(look: &'u mut CanvasLook, tip: Option<&'u mut String>, change: Option<Change>) -> Self {
        let (touch, seen) = match change {
            Some(Change::Canvas(touch)) => (Some(touch), None),
            Some(Change::Seen(sight)) => (None, Some(sight)),
            _ => (None, None),
        };
        Self { look, tip, touch, seen }
    }

    /// Lets the player see it larger with the wheel, always a whole number of times and up to this one, and move it with the button
    /// of the wheel. What the plugin is told is always in the pixels of its drawing.
    pub fn zoom(self, most: u32) -> Self {
        self.look.most_zoom = most;
        self
    }

    /// Lets the player move the drawing with the button of the wheel as far as there is something drawn, for one that is larger than
    /// its canvas.
    pub fn movable(self) -> Self {
        self.look.is_movable = true;
        self
    }

    /// The same as `movable`, and also by dragging where nothing has a number. That is not told to the plugin.
    pub fn drag_to_move(self) -> Self {
        self.look.drags_to_move = true;
        self.movable()
    }

    /// Makes it as wide as there is room and, in a window with `height` or `resizable`, as high as what is left. It is never
    /// smaller than the height you say.
    pub fn stretch(self) -> Self {
        self.look.is_stretched = true;
        self
    }

    /// Ties how it is seen to a value, to write it somewhere or to change it from a button: `.sight(&mut self.sight)`. It also says
    /// how large the canvas is.
    pub fn sight(self, sight: &mut Sight) -> Self {
        if let Some(seen) = self.seen {
            *sight = seen;
        }
        self.look.sight = Some(*sight);
        self
    }

    /// Tells also where the pointer goes while no button is down.
    pub fn follow_pointer(self) -> Self {
        self.look.follows_pointer = true;
        self
    }

    /// Tells also when the wheel turns over it, which then neither moves the window nor makes the drawing larger.
    pub fn follow_wheel(self) -> Self {
        self.look.follows_wheel = true;
        self
    }

    /// Shows this text while the mouse is over it. In a view written in HTML, use its `title`.
    pub fn tip(mut self, text: impl ToString) -> Self {
        if let Some(tip) = &mut self.tip {
            **tip = text.to_string();
        }
        self
    }

    /// What the player has just done in it.
    pub fn touched(self) -> Option<CanvasTouch> {
        self.touch
    }
}
