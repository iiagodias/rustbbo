use std::panic::Location;

use super::shown::{Shown, Thing, Use, key_of, right_click_on};
use super::{Client, Pending, Purpose, verdict};
use crate::actions::Argument;
use crate::color::Color;
use crate::keys::Shortcut;
use crate::program::Program;
use crate::belongings::Carried;
use crate::room::Held;
use crate::ui::{CanvasLook, CanvasTouch, Change, Figure, Gesture, Grip, Point, Shape, Sight, SlotLook, SlotTouch, Touch, figure_at, number_text};

const SLACK: i32 = 3;
const PICTURE: (i32, i32) = (32, 32);
const ICON: (i32, i32) = (40, 40);
const FURNI: (i32, i32) = (130, 110);
const AVATAR: (i32, i32) = (64, 110);
const HEAD: (i32, i32) = (54, 62);

fn size_of(shape: &Shape) -> (i32, i32) {
    match shape {
        Shape::Text { text, size, .. } => ((text.chars().count() as u32 * size / 2) as i32, *size as i32),
        Shape::Image(_) => PICTURE,
        Shape::Furni(..) => FURNI,
        Shape::Avatar { is_head, .. } => if *is_head { HEAD } else { AVATAR },
        _ => ICON,
    }
}

fn middle_of(figure: &Figure) -> Point {
    let half = |(width, height): (i32, i32)| Point { x: width / 2, y: height / 2 };
    match &figure.shape {
        Shape::Path { points, .. } => figure.at + points.get(points.len() / 2).copied().unwrap_or_default(),
        Shape::Rect { width, height, .. } | Shape::ClientImagePart { width, height, .. } => {
            figure.at + half((*width as i32, *height as i32))
        }
        Shape::Line { to, .. } => Point { x: i32::midpoint(figure.at.x, to.x), y: i32::midpoint(figure.at.y, to.y) },
        Shape::Polygon(corners) => {
            let count = corners.len().max(1) as i32;
            let sum = corners.iter().fold(Point::default(), |sum, corner| sum + *corner);
            figure.at + Point { x: sum.x / count, y: sum.y / count }
        }
        shape @ (Shape::Image(_) | Shape::Text { is_centred: false, .. }) => figure.at + half(size_of(shape)),
        _ => figure.at,
    }
}

/// A window of the plugin that is open. Its things are named by what the user reads beside them, a field without a label by its
/// placeholder, a row that is clicked whole by its first text, and those of a view written in HTML by their `id`. When there are
/// several with the same name, `row` says which one.
pub struct Window<'c, P: Program> {
    client: &'c mut Client<P>,
    action: usize,
    /// What is read in the row it only looks at.
    rows: Vec<String>,
    /// Which canvas is used, or nothing when there is only one.
    canvas: Option<String>,
}

impl<'c, P: Program> Window<'c, P> {
    pub(super) fn new(client: &'c mut Client<P>, action: usize) -> Self {
        Self { client, action, rows: Vec::new(), canvas: None }
    }

    fn given(&self) -> Argument {
        self.client.open.get(&self.action).cloned().unwrap_or(Argument::Nothing)
    }

    #[track_caller]
    fn look(&mut self) -> Shown {
        let given = self.given();
        let mut shown = Shown::of(&self.client.view(self.action, given, None));
        for row in &self.rows {
            shown.keep_row(row);
        }
        shown
    }

    /// Everything there is in the window, although only a row is looked at.
    #[track_caller]
    fn whole_story(&mut self) -> String {
        let given = self.given();
        Shown::of(&self.client.view(self.action, given, None)).story()
    }

    /// Only the row where this is read, to use what is in it: `window.row("Pip").click("Remove")`.
    ///
    /// A row is what a `ui.row`, a `ui.column`, a `ui.group` or a line of a `ui.grid` has inside.
    #[track_caller]
    pub fn row(&mut self, text: &str) -> Window<'_, P> {
        let rows = self.rows.iter().cloned().chain([text.to_owned()]).collect();
        let mut row = Window { client: &mut *self.client, action: self.action, rows, canvas: self.canvas.clone() };
        if row.look().is_empty() {
            panic!("there is no row with \"{text}\". {}", row.whole_story());
        }
        row
    }

    #[track_caller]
    fn touch(&mut self, id: u32, change: Change) {
        let given = self.given();
        self.client.view(self.action, given, Some(Touch { id, change }));
    }

    #[track_caller]
    fn find(&mut self, what: &str, label: &str, fits: impl Fn(&Use) -> bool) -> Thing {
        match self.look().only(what, label, fits) {
            Ok(thing) => thing,
            Err(why) => {
                let place = self.rows.last().map(|row| format!("in the row \"{row}\" ")).unwrap_or_default();
                panic!("{place}{why}. {}", self.whole_story());
            }
        }
    }

    #[track_caller]
    fn usable(&mut self, what: &str, label: &str, fits: impl Fn(&Use) -> bool) -> Thing {
        let thing = self.find(what, label, fits);
        assert!(thing.is_enabled, "the {what} \"{label}\" is grey now: it cannot be used");
        thing
    }

    /// Turns a switch on or off.
    #[track_caller]
    pub fn toggle(&mut self, label: &str) -> &mut Self {
        let thing = self.usable("switch", label, |does| matches!(does, Use::Toggle { .. }));
        self.touch(thing.id, Change::Clicked);
        self
    }

    /// Clicks on a button, a link or a picture. If it asks first, `client.say_yes()` goes on.
    #[track_caller]
    pub fn click(&mut self, label: &str) -> &mut Self {
        let thing = self.usable("button", label, |does| matches!(does, Use::Click { .. }));
        let touch = Touch { id: thing.id, change: Change::Clicked };
        match thing.does {
            Use::Click { question } if !question.is_empty() => {
                let purpose = Purpose::Touch { action: self.action, given: self.given(), touch };
                self.client.pending.push(Pending { question, first: String::new(), purpose });
            }
            _ => self.touch(touch.id, touch.change),
        }
        self
    }

    /// Writes a text in a field, instead of the one it has.
    #[track_caller]
    pub fn write(&mut self, label: &str, text: &str) -> &mut Self {
        let thing = self.usable("field", label, |does| matches!(does, Use::Write { .. }));
        self.touch(thing.id, Change::Text(text.to_owned()));
        self
    }

    #[track_caller]
    fn touch_slot(&mut self, number: u32, change: Change) -> &mut Self {
        let thing = self.usable("slot", &number.to_string(), |does| matches!(does, Use::Slot { .. }));
        self.touch(thing.id, change);
        self
    }

    /// Clicks a slot, by its number.
    #[track_caller]
    pub fn click_slot(&mut self, number: u32) -> &mut Self {
        self.touch_slot(number, Change::Slot(SlotTouch::Clicked))
    }

    /// Clicks a slot with the right button, by its number.
    #[track_caller]
    pub fn right_click_slot(&mut self, number: u32) -> &mut Self {
        self.touch_slot(number, Change::Slot(SlotTouch::ClickedRight))
    }

    /// Clicks with the right button where this is read, for what asks `ui.right_clicked()`.
    #[track_caller]
    pub fn right_click(&mut self, text: &str) -> &mut Self {
        let given = self.given();
        let Some(id) = right_click_on(&self.client.view(self.action, given, None), text) else {
            panic!("nothing with \"{text}\" waits for a right click. {}", self.whole_story());
        };
        self.touch(id, Change::Clicked);
        self
    }

    /// Presses a key with the pointer over the window, for what asks `ui.key(…)`.
    #[track_caller]
    pub fn press(&mut self, shortcut: impl Into<Shortcut>) -> &mut Self {
        let (given, shortcut) = (self.given(), shortcut.into());
        let Some(id) = key_of(&self.client.view(self.action, given, None), shortcut) else {
            panic!("the window does nothing with {shortcut}. {}", self.whole_story());
        };
        self.touch(id, Change::Key);
        self
    }

    /// Leaves something on a slot, as if it went with the pointer.
    #[track_caller]
    pub fn drop_on_slot(&mut self, number: u32, what: Carried) -> &mut Self {
        self.touch_slot(number, Change::Slot(SlotTouch::Dropped(what)))
    }

    /// Drags a slot to another one, by their numbers.
    #[track_caller]
    pub fn move_slot(&mut self, from: u32, to: u32) -> &mut Self {
        self.touch_slot(to, Change::Slot(SlotTouch::Moved(from)))
    }

    /// Drags a slot out of the view, by its number.
    #[track_caller]
    pub fn pull_slot(&mut self, number: u32) -> &mut Self {
        self.touch_slot(number, Change::Slot(SlotTouch::PulledOut))
    }

    #[track_caller]
    fn find_canvas(&mut self) -> Thing {
        let wanted = self.canvas.clone();
        let shown = self.look();
        let is_wanted = |thing: &Thing| wanted.as_ref().is_none_or(|name| [&thing.label, &thing.hint].contains(&name));
        let mut found = shown.canvases().filter(|thing| is_wanted(thing));
        match (found.next(), found.next()) {
            (Some(canvas), None) => canvas.clone(),
            (Some(_), Some(_)) => panic!("there are several canvases: say which one with `.on_canvas(\"its id in the view, or its tip\")`"),
            (None, _) => panic!("there is no such canvas. {}", shown.story()),
        }
    }

    #[track_caller]
    fn usable_canvas(&mut self) -> (u32, CanvasLook) {
        let thing = self.find_canvas();
        assert!(thing.is_enabled, "the canvas is grey now: it cannot be used");
        let Use::Canvas { look } = thing.does else { return (thing.id, CanvasLook::default()) };
        (thing.id, look)
    }

    /// Only this canvas, when there are several: by its `id` in a view written in HTML, or by its tip.
    pub fn on_canvas(&mut self, name: &str) -> Window<'_, P> {
        Window { client: &mut *self.client, action: self.action, rows: self.rows.clone(), canvas: Some(name.to_owned()) }
    }

    /// How a canvas that has `sight` is seen now, and how large it is: what the client tells the plugin when the window opens, when
    /// the wheel turns or when it is moved.
    #[track_caller]
    pub fn see_canvas(&mut self, sight: Sight) -> &mut Self {
        let (id, look) = self.usable_canvas();
        assert!(look.sight.is_some(), "the canvas does not say how it is seen: add `.sight(&mut self.sight)` to it");
        self.touch(id, Change::Seen(sight));
        self
    }

    #[track_caller]
    fn middle(&mut self, number: u32) -> Point {
        let figures = self.usable_canvas().1.figures();
        let Some(figure) = figures.iter().rev().find(|figure| figure.id == Some(number)) else {
            panic!("nothing in the canvas has the number {number}: give it one with `.id({number})`");
        };
        middle_of(figure)
    }

    #[track_caller]
    fn pass(&mut self, gesture: Gesture, at: Point) -> &mut Self {
        let (id, look) = self.usable_canvas();
        let over = figure_at(look.figures().iter(), at, None, size_of);
        self.touch(id, Change::Canvas(CanvasTouch::passing(gesture, at, over, Held::default())));
        self
    }

    /// Presses the button in the first point of a canvas, goes through the others and lets it go in the last one. The points are the
    /// ones of the drawing, and a picture is taken as one of 32 by 32.
    #[track_caller]
    pub fn drag_canvas<Q: Into<Point>>(&mut self, path: impl IntoIterator<Item = Q>) -> &mut Self {
        let mut path = path.into_iter().map(Into::into);
        let first = path.next().expect("a movement begins in a point");
        let (id, look) = self.usable_canvas();
        let figures = look.figures();
        let number = figure_at(figures.iter(), first, None, size_of);
        let is_draggable = figures.iter().any(|figure| figure.id == number && figure.is_draggable);
        let mut grip = Grip::new(first, number, is_draggable);
        self.touch(id, Change::Canvas(grip.pressed(Held::default())));
        let mut over = number;
        for point in path {
            grip.go(point, SLACK);
            over = figure_at(self.usable_canvas().1.figures().iter(), point, grip.held(), size_of);
            if let Some(news) = grip.news(over, Held::default()) {
                self.touch(id, Change::Canvas(news));
            }
        }
        self.touch(id, Change::Canvas(grip.released(over, Held::default())));
        self
    }

    /// Clicks a point of a canvas.
    #[track_caller]
    pub fn click_canvas(&mut self, at: impl Into<Point>) -> &mut Self {
        self.drag_canvas([at.into()])
    }

    /// Clicks something of a canvas, by its number.
    #[track_caller]
    pub fn click_figure(&mut self, number: u32) -> &mut Self {
        let middle = self.middle(number);
        self.click_canvas(middle)
    }

    /// Drags something of a canvas to a point, by its number.
    #[track_caller]
    pub fn drag_figure(&mut self, number: u32, to: impl Into<Point>) -> &mut Self {
        let middle = self.middle(number);
        self.drag_canvas([middle, to.into()])
    }

    /// Clicks a point of a canvas with the right button.
    #[track_caller]
    pub fn right_click_canvas(&mut self, at: impl Into<Point>) -> &mut Self {
        self.pass(Gesture::RightClicked, at.into())
    }

    /// Puts the pointer in a point of a canvas that has `follow_pointer`.
    #[track_caller]
    pub fn hover_canvas(&mut self, at: impl Into<Point>) -> &mut Self {
        assert!(self.usable_canvas().1.follows_pointer, "the canvas is not told where the pointer is: add `.follow_pointer()` to it");
        self.pass(Gesture::Hovered, at.into())
    }

    /// Turns the wheel over a point of a canvas that has `follow_wheel`, up when it is more than 0.
    #[track_caller]
    pub fn turn_wheel(&mut self, at: impl Into<Point>, steps: i32) -> &mut Self {
        assert!(self.usable_canvas().1.follows_wheel, "the canvas is not told about the wheel: add `.follow_wheel()` to it");
        self.pass(Gesture::Wheel(steps), at.into())
    }

    /// What is drawn in a canvas, from what is behind to what is in front.
    #[track_caller]
    pub fn canvas(&mut self) -> Vec<Figure> {
        match self.find_canvas().does {
            Use::Canvas { look } => look.figures(),
            _ => Vec::new(),
        }
    }

    /// What a slot shows, by its number.
    #[track_caller]
    pub fn slot(&mut self, number: u32) -> SlotLook {
        match self.find("slot", &number.to_string(), |does| matches!(does, Use::Slot { .. })).does {
            Use::Slot { look } => look,
            _ => SlotLook::default(),
        }
    }

    /// Moves a slider to a number.
    #[track_caller]
    pub fn slide(&mut self, label: &str, to: impl Into<f64>) -> &mut Self {
        let (thing, to) = (self.usable("slider", label, |does| matches!(does, Use::Slide { .. })), to.into());
        if let Use::Slide { least, most, .. } = thing.does {
            assert!((least..=most).contains(&to), "the slider \"{label}\" goes from {least} to {most}: it cannot be moved to {to}");
        }
        self.touch(thing.id, Change::Number(to));
        self
    }

    /// Writes a number in its field, and leaves it. One without a name is called by its tip.
    #[track_caller]
    pub fn number(&mut self, label: &str, to: impl Into<f64>) -> &mut Self {
        let (thing, to) = (self.usable("number", label, |does| matches!(does, Use::Count { .. })), to.into());
        if let Use::Count { least, most, .. } = thing.does {
            self.touch(thing.id, Change::Number(to.max(least).min(most)));
        }
        self
    }

    /// Picks one of the choices of a menu, by what the user reads.
    #[track_caller]
    pub fn pick(&mut self, label: &str, option: &str) -> &mut Self {
        let thing = self.usable("menu", label, |does| matches!(does, Use::Pick { .. }));
        let Use::Pick { options, .. } = &thing.does else { return self };
        let index = options.iter().position(|known| known == option);
        let Some(index) = index else { panic!("\"{label}\" has no \"{option}\". It has: {}", options.join(", ")) };
        self.touch(thing.id, Change::Picked(index as u32));
        self
    }

    /// Picks a color.
    #[track_caller]
    pub fn paint(&mut self, label: &str, color: Color) -> &mut Self {
        let thing = self.usable("color", label, |does| matches!(does, Use::Paint { .. }));
        self.touch(thing.id, Change::Color(color));
        self
    }

    /// Opens a tab.
    #[track_caller]
    pub fn tab(&mut self, title: &str) -> &mut Self {
        let shown = self.look();
        let found = shown.tabs.iter().find_map(|(id, titles)| Some((*id, titles.iter().position(|known| known == title)?)));
        let Some((id, index)) = found else { panic!("there is no tab \"{title}\". {}", shown.story()) };
        self.touch(id, Change::Picked(index as u32));
        self
    }

    /// Whether this text is written somewhere in the window.
    #[track_caller]
    #[must_use = "put it inside `assert!(…)`"]
    pub fn shows(&mut self, text: &str) -> bool {
        let shown = self.look();
        let is_shown = shown.says(text);
        let is = if is_shown { "is" } else { "is not" };
        verdict::keep(Location::caller(), format!("\"{text}\" {is} in the window. {}", shown.story()));
        is_shown
    }

    /// Whether a switch is on.
    #[track_caller]
    pub fn is_on(&mut self, label: &str) -> bool {
        matches!(self.find("switch", label, |does| matches!(does, Use::Toggle { .. })).does, Use::Toggle { is_on: true })
    }

    /// Whether something can be used now, or is grey.
    #[track_caller]
    pub fn is_enabled(&mut self, label: &str) -> bool {
        self.find("thing", label, |_| true).is_enabled
    }

    /// What a field, a slider or a menu has now, as the user reads it.
    #[track_caller]
    pub fn value(&mut self, label: &str) -> String {
        let valued = |does: &Use| !matches!(does, Use::Click { .. });
        match self.find("thing with a value", label, valued).does {
            Use::Click { .. } | Use::Canvas { .. } => String::new(),
            Use::Toggle { is_on } => if is_on { "on" } else { "off" }.to_owned(),
            Use::Write { value } => value,
            Use::Slide { value, .. } => value.to_string(),
            Use::Count { value, decimals, .. } => number_text(value, decimals),
            Use::Pick { options, chosen } => chosen.and_then(|chosen| options.get(chosen as usize).cloned()).unwrap_or_default(),
            Use::Slot { look } => look.label,
            Use::Paint { value } => format!("#{:06X}", value.number()),
        }
    }

    /// Everything that is in the window, with what is in the same row together.
    #[track_caller]
    pub fn story(&mut self) -> String {
        self.look().story()
    }
}
