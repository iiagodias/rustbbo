use assets::gamedata::Gamedata;
use proto::messages::StuffValues;
use room::furni::{FurniState, FurniVisualization, Layer, gift};

use super::preview::{BadgedSubject, Placement, SCALE};
use crate::engine::assets::AssetStore;

const STATE_MS: f64 = 2500.0;
const FIRST_CHANGE: i32 = 1;
const SEED: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Pace {
    #[default]
    Alone,
    ByClicks,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct States {
    index: Option<i32>,
    pace: Pace,
    changed_ms: f64,
}

impl States {
    fn next(&mut self) -> i32 {
        *self.index.insert(self.index.map_or(FIRST_CHANGE, |index| index.wrapping_add(1).max(0)))
    }

    fn click(&mut self) -> i32 {
        self.pace = Pace::ByClicks;
        self.next()
    }

    fn tick(&mut self, now_ms: f64) -> Option<i32> {
        if self.pace == Pace::ByClicks || now_ms <= self.changed_ms + STATE_MS {
            return None;
        }
        self.changed_ms = now_ms;
        Some(self.next())
    }
}

fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn size([left, top, right, bottom]: [i32; 4]) -> (i32, i32) {
    (right - left, bottom - top)
}

fn framed(kept: [i32; 4], seen: [i32; 4], canvas: (i32, i32)) -> [i32; 4] {
    let both = union(kept, seen);
    let ((width, height), (wide, high)) = (size(kept), size(both));
    let is_empty = width < 1 || height < 1;
    let overflows = wide - width > (canvas.0 - width) >> 1 || high - height > (canvas.1 - height) >> 1;
    let fits = wide <= canvas.0 && high <= canvas.1;
    if is_empty || (overflows && fits) { both } else { kept }
}

pub struct LiveFurni {
    subject: Option<u64>,
    class: Box<str>,
    values: StuffValues,
    visual: FurniVisualization,
    states: States,
    frame: Option<[i32; 4]>,
}

impl Default for LiveFurni {
    fn default() -> Self {
        Self {
            subject: None,
            class: Box::default(),
            values: StuffValues::default(),
            visual: FurniVisualization::new(FurniState::default(), SEED),
            states: States::default(),
            frame: None,
        }
    }
}

impl LiveFurni {
    pub fn show(&mut self, subject: u64, shown: &BadgedSubject, now_ms: f64) {
        let BadgedSubject { subject: furni, badge } = shown;
        if self.subject.replace(subject) != Some(subject) {
            let look = FurniState {
                wrapping: Some(gift::wrapping(furni.extra)),
                ..FurniState::new(furni.direction, furni.look.state, furni.look.color)
            };
            self.class = furni.look.class.into();
            self.values = furni.values.cloned().unwrap_or_default();
            self.visual.reset(look, SEED);
            self.visual.receive(furni.look.state, self.values.clone());
            self.states = States { changed_ms: now_ms, ..States::default() };
            self.frame = None;
        }
        if furni.placement == Placement::Wall && self.visual.look().direction_degrees != furni.direction {
            self.frame = None;
        }
        self.visual.set_direction(furni.direction);
        let size = badge.map(|image| (image.w, image.h));
        self.visual.set_guild_badge_image(size.map(|(w, h)| (w.into(), h.into())));
        self.visual.set_thumbnail(size);
        self.visual.set_avatar_image(size);
    }

    fn receive(&mut self, state: i32) {
        self.visual.receive(state, self.values.clone());
        self.visual.show_state(state);
    }

    pub fn change_state(&mut self) {
        let state = self.states.click();
        self.receive(state);
    }

    pub fn moves(&mut self, assets: &mut AssetStore, gamedata: &Gamedata, now_ms: f64) -> bool {
        if self.subject.is_none() {
            return false;
        }
        if let Some(state) = self.states.tick(now_ms) {
            self.receive(state);
        }
        let Some(content) = assets.furni(&self.class, gamedata) else { return false };
        self.visual.update(content.kind, &content.loaded.library, i32::from(SCALE), now_ms)
    }

    pub(super) fn layers(&self) -> &[Layer] {
        self.visual.layers()
    }

    pub(super) fn frame(&mut self, seen: [i32; 4], canvas: (i32, i32)) -> [i32; 4] {
        *self.frame.insert(self.frame.map_or(seen, |kept| framed(kept, seen, canvas)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_changes_alone_until_the_first_click() {
        let mut states = States { changed_ms: 1000.0, ..States::default() };
        assert_eq!([3500.0, 3501.0, 6001.0, 6002.0].map(|now| states.tick(now)), [None, Some(1), None, Some(2)]);
        assert_eq!((states.click(), states.click()), (3, 4));
        assert_eq!(states.tick(60_000.0), None);
    }

    #[test]
    fn a_click_begins_with_the_state_after_the_first() {
        let mut states = States::default();
        assert_eq!((states.click(), states.click()), (1, 2));
    }

    #[test]
    fn the_furni_stays_still_while_its_changes_fit() {
        let (canvas, kept) = ((360, 240), [-20, -60, 20, 0]);
        assert_eq!(framed(kept, [-30, -70, 30, 0], canvas), kept);
        assert_eq!(framed(kept, [-20, -200, 20, 0], canvas), [-20, -200, 20, 0]);
        assert_eq!(framed([0; 4], [-5, -5, 5, 5], canvas), [-5, -5, 5, 5]);
        assert_eq!(framed(kept, [-160, -241, 102, 123], canvas), kept, "what does not fit is cut, and the furni goes on in its place");
    }
}
