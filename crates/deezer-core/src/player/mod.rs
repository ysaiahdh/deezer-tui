pub mod engine;
pub mod eq;
pub mod flac;
pub mod fx;
pub mod lyrics;
pub mod state;
pub mod stream;

pub use engine::{AudioInput, FftMagnitudes, PlayerEngine};
pub use eq::{CustomEqCurve, EqHandle, EqPreset, EqSettings};
pub use fx::{AudioFxSettings, FadeHandle, FxHandle};
pub use lyrics::{parse_lrc, Lyrics, LyricsLine};
pub use state::{PlaybackStatus, PlayerState};
