use std::rc::Rc;

use platform::clock::Instant;
use sound::output::Output;
use sound::trax::{TraxData, packs};

use super::{Music, SKIP_POSITION_SET, SongEntry, valid};
use crate::modules::game_sound::song_card::SongCard;
use crate::modules::game_sound::status::{SongPriority, SongRequest, TraxPlay, TraxProgress, TraxStatus};

pub const PLUGIN_SONG: i32 = i32::MAX;
const MOST_CHANNELS: usize = 4;
const MOST_BARS: i32 = 300;
const MS_PER_BAR: i32 = 2000;
const LONGEST_TEXT: usize = 20_000;
const SILENCE: i32 = 0;

#[derive(Default)]
pub struct PluginSong {
    ticket: Option<u32>,
    play: Option<TraxPlay>,
    has_failed: bool,
}

fn shortened(text: &str) -> (TraxData, i32) {
    let mut data = TraxData::parse(text);
    data.channels.truncate(MOST_CHANNELS);
    let mut longest = 0;
    for channel in &mut data.channels {
        let mut bars = 0;
        channel.items.retain_mut(|item| {
            item.length = item.length.min(MOST_BARS - bars);
            if item.length <= 0 {
                return false;
            }
            bars += item.length;
            if !packs::is_sample(item.id) {
                item.id = SILENCE;
            }
            true
        });
        longest = longest.max(bars);
    }
    (data, longest)
}

impl Music {
    pub fn play_trax(&mut self, ticket: u32, song: &str, start: f64, audio: &mut Output) {
        self.plugin = PluginSong { ticket: Some(ticket), play: None, has_failed: song.len() > LONGEST_TEXT };
        let (data, bars) = if self.plugin.has_failed { Default::default() } else { shortened(song) };
        let length = bars * MS_PER_BAR;
        if start >= f64::from(length) / 1000.0 {
            return self.leave_plugin_song(audio);
        }
        let was_playing = self.playing_song == PLUGIN_SONG;
        self.drop_plugin_song(audio);
        let card = Rc::new(SongCard::without_data(String::new(), String::new(), length));
        self.entries.insert(PLUGIN_SONG, SongEntry { id: PLUGIN_SONG, card, data: data.write(), sound: None });
        let priority = SongPriority::SongPlay;
        if was_playing {
            self.add_song_start_request(priority.level(), PLUGIN_SONG, start, 0.0, 0.0, 0.0);
            self.process_entry_for_playing(PLUGIN_SONG);
            self.song_complete(PLUGIN_SONG, audio);
        } else {
            self.play_song(SongRequest { song_id: PLUGIN_SONG, priority, start, play_length: 0.0, fade_in: 0.0, fade_out: 0.0 }, audio);
        }
    }

    pub fn stop_trax(&mut self, ticket: u32, audio: &mut Output) {
        if self.plugin.ticket == Some(ticket) {
            self.leave_plugin_song(audio);
        }
    }

    pub fn trax(&self) -> Option<TraxStatus> {
        let ticket = self.plugin.ticket?;
        let progress = match self.plugin.play {
            _ if self.plugin.has_failed => TraxProgress::Failed,
            Some(play) if self.playing_song == PLUGIN_SONG => TraxProgress::Playing(play),
            _ if self.is_plugin_song_wanted() => TraxProgress::Loading,
            _ => TraxProgress::Over,
        };
        Some(TraxStatus { ticket, progress })
    }

    fn is_plugin_song_wanted(&self) -> bool {
        self.requested_at_priority(SongPriority::SongPlay.level()) == PLUGIN_SONG
    }

    pub(super) fn plugin_song_starts(&mut self, song: i32, priority: i32) {
        if song == PLUGIN_SONG
            && self.plugin.play.is_none()
            && let Some(request) = valid(priority).and_then(|p| self.requests[p].as_mut())
        {
            request.requested_at = self.now;
        }
    }

    pub(super) fn plugin_song_started(&mut self, song: i32, start: f64) {
        if song == PLUGIN_SONG {
            self.plugin.play = Some(TraxPlay { since: Instant::now(), start });
        }
    }

    pub(super) fn abandon_loading(&mut self) -> Option<i32> {
        let (id, song) = self.loading.take()?;
        if let Some(seq) = self.sequencers.get(&id) {
            self.samples.forget(&seq.data.sample_ids());
        }
        Some(song)
    }

    pub(super) fn plugin_song_failed(&mut self, audio: &mut Output) {
        self.plugin.has_failed = true;
        self.leave_plugin_song(audio);
    }

    pub(super) fn leave_a_plugin_song_that_ended_unheard(&mut self, audio: &mut Output) {
        if self.plugin.play.is_none() || self.playing_song == PLUGIN_SONG || !self.is_plugin_song_wanted() {
            return;
        }
        let request = valid(SongPriority::SongPlay.level()).and_then(|p| self.requests[p]);
        let start = request.map_or(SKIP_POSITION_SET, |request| request.start_pos(self.now));
        if self.entries.get(&PLUGIN_SONG).is_none_or(|entry| start >= f64::from(entry.card.length) / 1000.0) {
            self.leave_plugin_song(audio);
        }
    }

    fn leave_plugin_song(&mut self, audio: &mut Output) {
        if self.is_plugin_song_wanted() {
            self.stop(SongPriority::SongPlay.level(), audio);
        } else if self.playing_song == PLUGIN_SONG {
            self.stop_song_at_priority(self.playing_priority, audio);
        }
        self.drop_plugin_song(audio);
        if self.playing().is_none() {
            self.play_song_with_highest_priority(audio);
        }
    }

    fn drop_plugin_song(&mut self, audio: &mut Output) {
        let Some(id) = self.entries.remove(&PLUGIN_SONG).and_then(|entry| entry.sound) else { return };
        if self.loading.is_some_and(|(loading, _)| loading == id) {
            self.abandon_loading();
        }
        self.dispose_sequencer(id, audio);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{deliver_samples, ready_song, request, tick};
    use super::*;

    fn told(music: &Music) -> &'static str {
        match music.trax().expect("a song").progress {
            TraxProgress::Loading => "loading",
            TraxProgress::Playing(_) => "playing",
            TraxProgress::Over => "over",
            TraxProgress::Failed => "failed",
        }
    }

    fn start(music: &Music) -> Option<f64> {
        match music.trax()?.progress {
            TraxProgress::Playing(play) => Some(play.start),
            _ => None,
        }
    }

    fn with_a_room_song() -> (Music, Output) {
        let (mut music, mut audio) = (Music::default(), Output::headless());
        ready_song(&mut music, &mut audio, 1, "1:7,8");
        music.play_song(request(1, SongPriority::RoomPlaylist, 0.0), &mut audio);
        (music, audio)
    }

    #[test]
    fn it_waits_for_its_samples_loses_nothing_and_ends() {
        let (mut music, mut audio) = (Music::default(), Output::headless());
        music.play_trax(1, "1:7,2", 0.0, &mut audio);
        tick(&mut music, &mut audio, 5.0);
        assert_eq!(told(&music), "loading");
        deliver_samples(&mut music, &mut audio);
        assert_eq!(start(&music), Some(0.0));
        tick(&mut music, &mut audio, 3.0);
        assert_eq!(told(&music), "playing");
        tick(&mut music, &mut audio, 1.1);
        assert_eq!(told(&music), "over");
        assert!(music.outgoing.is_empty() && music.events.is_empty(), "neither the hotel nor the client hear of it");
    }

    #[test]
    fn it_can_change_and_begin_in_the_middle() {
        let (mut music, mut audio) = with_a_room_song();
        music.play_trax(1, "1:8,2:2:9,2", 0.0, &mut audio);
        music.sample_requests();
        music.play_trax(1, "1:7,4", 2.0, &mut audio);
        assert_eq!(start(&music), Some(2.0), "it does not wait for the samples of the one before");
        music.play_trax(2, "1:7,4", 4.0, &mut audio);
        assert_eq!(start(&music), Some(4.0));
        music.play_trax(3, "1:5,1", 0.0, &mut audio);
        assert_eq!((told(&music), music.playing()), ("loading", Some((0, 1))));
        deliver_samples(&mut music, &mut audio);
        assert_eq!(told(&music), "playing");
    }

    #[test]
    fn the_music_of_the_room_is_never_kept_waiting() {
        let endings: [(&str, &str, f64, &str); 5] = [
            ("empty", "", 0.0, "over"),
            ("without bars", "1:7,0", 0.0, "over"),
            ("begun after its end", "1:7,1", 2.0, "over"),
            ("too long", &"1:7,1:".repeat(LONGEST_TEXT), 0.0, "failed"),
            ("with a sample that fails", "1:7,1;8,1;9,1", 0.0, "failed"),
        ];
        for (name, song, from, told_at_the_end) in endings {
            let (mut music, mut audio) = (Music::default(), Output::headless());
            music.play_trax(1, "1:20,1", 0.0, &mut audio);
            music.sample_requests();
            music.play_song(request(1, SongPriority::RoomPlaylist, 0.0), &mut audio);
            music.play_trax(2, song, from, &mut audio);
            if music.sample_requests().contains(&8) {
                music.sample_arrived(8, None, &mut audio);
            }
            assert_eq!(told(&music), told_at_the_end, "{name}");
            ready_song(&mut music, &mut audio, 1, "1:7,8");
            assert_eq!(music.playing(), Some((0, 1)), "{name}");
        }
    }

    #[test]
    fn a_room_song_that_was_ready_meanwhile_begins_when_it_fails() {
        let (mut music, mut audio) = (Music::default(), Output::headless());
        ready_song(&mut music, &mut audio, 1, "1:7,8");
        music.play_trax(1, "1:8,1", 0.0, &mut audio);
        music.sample_requests();
        music.requests[0] = None;
        music.add_song_start_request(0, 1, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(music.playing(), None);
        music.sample_arrived(8, None, &mut audio);
        assert_eq!((told(&music), music.playing()), ("failed", Some((0, 1))));
    }

    #[test]
    fn only_who_played_it_stops_it_and_the_music_of_the_room_comes_back() {
        let (mut music, mut audio) = with_a_room_song();
        music.play_trax(1, "1:7,1", 0.0, &mut audio);
        music.play_trax(2, "1:7,2", 0.0, &mut audio);
        music.stop_trax(1, &mut audio);
        assert_eq!((told(&music), music.trax().map(|trax| trax.ticket)), ("playing", Some(2)));
        music.stop_trax(2, &mut audio);
        assert_eq!((told(&music), music.playing()), ("over", Some((0, 1))));
    }

    #[test]
    fn a_song_the_player_asks_for_takes_its_place() {
        let (mut music, mut audio) = with_a_room_song();
        music.play_trax(1, "1:7,4", 0.0, &mut audio);
        music.play_song(request(2, SongPriority::SongPlay, 0.0), &mut audio);
        assert_eq!(told(&music), "playing", "until the other one is ready");
        music.stop_trax(1, &mut audio);
        assert_eq!((told(&music), music.playing()), ("over", Some((0, 1))));
    }

    #[test]
    fn it_goes_on_after_a_purchase_preview_or_ends_with_it() {
        for (seconds, after) in [(4, "playing"), (1, "over")] {
            let (mut music, mut audio) = with_a_room_song();
            ready_song(&mut music, &mut audio, 3, "1:7,2");
            music.play_trax(1, &format!("1:7,{seconds}"), 0.0, &mut audio);
            music.play_song(request(3, SongPriority::PurchasePreview, 0.0), &mut audio);
            assert_eq!((told(&music), music.playing()), ("loading", Some((3, 3))));
            tick(&mut music, &mut audio, 4.1);
            tick(&mut music, &mut audio, 0.0);
            assert_eq!(told(&music), after);
        }
    }

    #[test]
    fn a_song_is_cut_and_keeps_its_time_without_the_samples_that_do_not_exist() {
        let (data, bars) = shortened("1:1,2147483647;2,4:2:9999,3;0,1;754,2;5,-1:3:1,1:4:1,1:5:1,1");
        assert_eq!((data.write().as_str(), bars), ("1:1,300:2:0,3;0,1;754,2:3:1,1:4:1,1", MOST_BARS));
        assert_eq!(shortened("").1, 0);
        assert_eq!(shortened("1:1,2:meta;c,1").0.write(), "1:1,2:meta,;c,1");
    }
}
