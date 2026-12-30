use crate::engine::options::{Switch, Lent};
use crate::host::{Ctx, Event};
use crate::modules::game_furni::moving::Reach;
use crate::modules::game_sound::{SoundRequest, SoundStatus, TraxProgress, VolumeKind};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Loans {
    bubble: Option<i32>,
    volumes: [Option<f32>; VolumeKind::ALL.len()],
    settings: Lent,
    height: Option<f64>,
    reach: Reach,
    trax: Option<u32>,
}

impl Loans {
    pub fn speak_with(&mut self, ctx: &mut Ctx, style: i32) {
        self.bubble = Some(style);
        ctx.state.chat_style.lent = Some(style);
    }

    pub fn hear_at(&mut self, ctx: &mut Ctx, kind: VolumeKind, level: f32) {
        self.volumes[kind as usize] = Some(level);
        ctx.emit(Event::Sound(SoundRequest::Lend(kind, level)));
    }

    pub fn play_trax(&mut self, ctx: &mut Ctx, song: &str, start: f64) {
        let sound = &mut ctx.state.sound;
        sound.last_ticket = sound.last_ticket.wrapping_add(1);
        let ticket = sound.last_ticket;
        self.trax = Some(ticket);
        ctx.emit(Event::Sound(SoundRequest::PlayTrax { ticket, song: song.into(), start }));
    }

    pub fn stop_trax(&mut self, ctx: &mut Ctx) {
        if let Some(ticket) = self.trax.take() {
            ctx.emit(Event::Sound(SoundRequest::StopTrax(ticket)));
        }
    }

    pub fn trax(&self, status: &SoundStatus) -> Option<TraxProgress> {
        let ticket = self.trax?;
        Some(match status.trax {
            Some(trax) if trax.ticket == ticket => trax.progress,
            _ if status.last_ticket == ticket => TraxProgress::Loading,
            _ => TraxProgress::Over,
        })
    }

    pub fn carry_at(&mut self, ctx: &mut Ctx, height: Option<f64>) {
        self.height = height;
        ctx.state.furni.carried_at = height;
    }

    pub fn reach(&mut self, ctx: &mut Ctx, reach: Reach) {
        self.reach = reach;
        ctx.state.furni.reach = reach;
    }

    pub fn set(&mut self, ctx: &mut Ctx, setting: Switch, is_on: bool) {
        self.settings.lend(setting, is_on);
        ctx.state.lent.lend(setting, is_on);
    }

    pub fn reset(&mut self, ctx: &mut Ctx, setting: Switch) {
        if self.settings.of(setting).is_some() {
            self.settings.end(setting);
            ctx.state.lent.end(setting);
        }
    }

    pub fn give_back<'a>(mut self, ctx: &mut Ctx, others: impl Iterator<Item = &'a Self> + Clone) {
        self.stop_trax(ctx);
        if self.bubble.is_some() {
            let lent = &mut ctx.state.chat_style.lent;
            *lent = lent.and(others.clone().filter_map(|other| other.bubble).last());
        }
        if self.height.is_some() {
            ctx.state.furni.carried_at = others.clone().filter_map(|other| other.height).last();
        }
        if self.reach == Reach::Anywhere {
            let is_wanted = others.clone().any(|other| other.reach == Reach::Anywhere);
            ctx.state.furni.reach = if is_wanted { Reach::Anywhere } else { Reach::WhereItFits };
        }
        for kind in VolumeKind::ALL.into_iter().filter(|&kind| self.volumes[kind as usize].is_some()) {
            let other = others.clone().filter_map(|other| other.volumes[kind as usize]).last();
            ctx.emit(Event::Sound(SoundRequest::GiveBack(kind, other)));
        }
        let lent = &mut ctx.state.lent;
        for setting in Switch::ALL.into_iter().filter(|&setting| self.settings.of(setting).is_some()) {
            if lent.of(setting).is_none() {
                continue;
            }
            match others.clone().filter_map(|other| other.settings.of(setting)).last() {
                Some(is_on) => lent.lend(setting, is_on),
                None => lent.end(setting),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use framework::Bus;

    use super::*;
    use crate::engine::Engine;
    use crate::host::Client;
    use crate::modules::game_sound::TraxStatus;

    #[test]
    fn a_setting_goes_back_to_the_one_of_the_player() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut bus = Bus::<Client>::default();
        let ctx = &mut Ctx { state: &mut engine.state, bus: &mut bus, module: "test" };
        let through = Switch::ClickThrough;
        let (mut first, mut second) = (Loans::default(), Loans::default());
        first.set(ctx, through, true);
        second.set(ctx, through, false);
        assert!(!ctx.state.is_on(through));
        second.give_back(ctx, [first].iter());
        assert!(ctx.state.is_on(through) && !ctx.state.options.click_through_avatars, "another plugin still wants it, and it is not saved");
        first.give_back(ctx, [].iter());
        assert!(!ctx.state.is_on(through));
        first.carry_at(ctx, Some(2.5));
        first.give_back(ctx, [].iter());
        assert_eq!(ctx.state.furni.carried_at, None);
        first.reach(ctx, Reach::Anywhere);
        first.give_back(ctx, [].iter());
        assert_eq!(ctx.state.furni.reach, Reach::WhereItFits);
        first.set(ctx, Switch::Performance, true);
        ctx.state.show_performance(false);
        first.give_back(ctx, [second].iter());
        assert!(!ctx.state.is_on(Switch::Performance), "the player has the last word");
    }

    #[test]
    fn the_player_gets_their_bubble_back_unless_they_chose_another() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut bus = Bus::<Client>::default();
        let ctx = &mut Ctx { state: &mut engine.state, bus: &mut bus, module: "test" };
        ctx.state.chat_style.preferred = 3;
        let (mut first, mut second) = (Loans::default(), Loans::default());
        first.speak_with(ctx, 10);
        second.speak_with(ctx, 20);
        assert_eq!(ctx.state.chat_style.lent, Some(20));
        second.give_back(ctx, [first].iter());
        assert_eq!(ctx.state.chat_style.lent, Some(10), "another plugin still wants it");
        ctx.state.chat_style.lent = None;
        first.give_back(ctx, [second].iter());
        assert_eq!((ctx.state.chat_style.lent, ctx.state.chat_style.chosen, ctx.state.chat_style.preferred), (None, None, 3));
    }

    #[test]
    fn a_plugin_is_only_told_of_its_own_song() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut bus = Bus::<Client>::default();
        let ctx = &mut Ctx { state: &mut engine.state, bus: &mut bus, module: "test" };
        let (mut first, mut second) = (Loans::default(), Loans::default());
        first.play_trax(ctx, "1:1,1", 0.0);
        assert!(matches!(first.trax(&ctx.state.sound), Some(TraxProgress::Loading)) && second.trax(&ctx.state.sound).is_none());
        ctx.state.sound.trax = Some(TraxStatus { ticket: 1, progress: TraxProgress::Failed });
        assert!(matches!(first.trax(&ctx.state.sound), Some(TraxProgress::Failed)));
        second.play_trax(ctx, "1:1,1", 0.0);
        assert!(matches!([&first, &second].map(|of| of.trax(&ctx.state.sound)), [Some(TraxProgress::Failed), Some(TraxProgress::Loading)]));
        ctx.state.sound.trax = Some(TraxStatus { ticket: 2, progress: TraxProgress::Loading });
        assert!(matches!(first.trax(&ctx.state.sound), Some(TraxProgress::Over)));
        first.stop_trax(ctx);
        assert!(first.trax(&ctx.state.sound).is_none() && second.trax(&ctx.state.sound).is_some());
    }
}
