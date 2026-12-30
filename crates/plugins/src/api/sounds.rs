use serde::{Deserialize, Serialize};

use crate::color::Color;

choices! {
    /// A sound of the client.
    Sound {
        /// The shutter of the camera.
        CameraShutter,
        /// The cuckoo clock of the furni.
        CuckooClock,
        /// The countdown before a game.
        GameCountdown,
        /// Losing a game.
        GameLost,
        /// Winning a game.
        GameWon,
        /// Picking up a snowball.
        SnowballPickedUp,
        /// A snowball that hits, first take.
        SnowballHit,
        /// A snowball that hits, second take.
        SnowballHitAgain,
        /// A snowball that hits, third take.
        SnowballHitThird,
        /// Making a snowball.
        SnowballMade,
        /// A snowball that misses.
        SnowballMissed,
        /// Throwing a snowball.
        SnowballThrown,
        /// Steps on the snow.
        StepsOnSnow,
        /// A new call for help, for moderators.
        CallForHelp,
        /// Credits that arrive or are spent.
        Credits,
        /// Duckets that arrive or are spent.
        Duckets,
        /// A guide invites you to their room.
        GuideInvitation,
        /// Somebody asks for a guide.
        GuideRequest,
        /// A message of a friend.
        MessageReceived,
        /// A message sent to a friend.
        MessageSent,
        /// Somebody gave you respect.
        Respect,
    }
}

impl Sound {
    /// Plays it once.
    #[track_caller]
    pub fn play(self) {
        Sounds.play(self);
    }

    /// Stops it, when it is playing.
    #[track_caller]
    pub fn stop(self) {
        Sounds.stop(self);
    }
}

choices! {
    /// What a volume is of.
    Volume {
        /// The sounds of the client.
        Client,
        /// The sounds of the furni.
        Furni,
        /// The music.
        Music,
        /// The sounds others play in the room.
        Samples,
    }
}

impl Volume {
    /// How loud it is, from 0 to 100.
    pub fn percent(self) -> u32 {
        Sounds.volume(self)
    }

    /// Makes it louder or quieter while the plugin runs, from 0 to 100. The player gets theirs back when it stops.
    #[track_caller]
    pub fn set(self, percent: u32) {
        Sounds.set_volume(self, percent);
    }
}

/// A song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    /// Its number.
    pub id: i32,
    /// Its name.
    pub name: String,
    /// Who made it.
    pub author: String,
}

/// How the song of `Sounds.play_trax` goes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TraxState {
    /// It waits: for its samples, which are downloaded the first time, or for another sound that goes first.
    Loading,
    /// It is heard, and this is the second it is at.
    Playing(f32),
    /// It ended, there was nothing to hear, or another plugin plays its own.
    Over,
    /// It cannot be heard: one of its samples did not arrive, or its text is too long.
    Failed,
}

/// A pack of samples of the sound machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraxPack {
    /// Its number.
    pub id: i32,
    /// Its name in this hotel.
    pub name: String,
    /// The code of its furni, for `draw.furni_icon`.
    pub code: String,
    /// Its colour, as in the Wired that plays samples.
    pub color: Color,
    /// Its nine samples, in order, by their number.
    pub samples: Vec<i32>,
}

/// The sounds of the client and the music of the room.
#[plugin_macros::calls(Sounds)]
pub trait SoundsHost {
    /// Plays a sound once. `Sound::Respect.play()` does the same.
    fn play(&mut self, sound: Sound);

    /// Stops a sound. `Sound::Respect.stop()` does the same.
    #[while_drawing]
    fn stop(&mut self, sound: Sound);

    /// How loud something is, from 0 to 100. `Volume::Music.percent()` does the same.
    fn volume(&mut self, volume: Volume) -> u32;

    /// Changes how loud something is while the plugin runs, from 0 to 100. `Volume::Music.set(50)` does the same.
    #[while_drawing]
    fn set_volume(&mut self, volume: Volume, percent: u32);

    /// The song that plays in the room.
    fn song(&mut self) -> Option<Song>;

    /// Plays a song written as in a sound machine, from a second of it: `Sounds.play_trax("1:4,8:2:1,8", 0.0)`. Only the player
    /// hears it, over the music of the room, and it stops with the plugin or when another one plays its own.
    ///
    /// Each channel is its number and its samples with how many bars of 2 seconds they take: `1:4,8;0,2`. Sample 0 is silence, and so
    /// is one that does not exist. It has up to four channels of 10 minutes: what is beyond is not heard.
    fn play_trax(&mut self, song: &str, from: f32);

    /// Stops the song of `play_trax`.
    #[while_drawing]
    fn stop_trax(&mut self);

    /// How the song of `play_trax` goes. It is `None` when this plugin has not played any, or has stopped it.
    fn trax(&mut self) -> Option<TraxState>;

    /// The packs of samples of the sound machine, in the order of the Wired that plays them.
    fn trax_packs(&mut self) -> Vec<TraxPack>;

    /// Plays a sample of the sound machine once, by its number. Only the player hears it. Those of each pack
    /// are in `trax_packs`, and one that does not exist is not heard.
    fn play_sample(&mut self, sample: i32);

    /// How many seconds a sample of the sound machine lasts. It is known once it has been played.
    fn sample_seconds(&mut self, sample: i32) -> Option<f32>;
}
