//! The interface sounds: short tones made in memory, or `sounds\<name>.wav` next to the program
//! when it is there (move, wrap, edge, open, close, enter, pane, error, loaded).

use crate::effect::Sound;
use std::collections::HashMap;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

const RATE: u32 = 22_050;

/// A tone gliding from `from` to `to` Hz over `ms` milliseconds, as a WAV file in memory.
pub fn tone(from: f32, to: f32, ms: u32, volume: f32) -> Vec<u8> {
	let count = RATE * ms / 1000;
	let mut samples = Vec::with_capacity(count as usize * 2);
	let mut phase = 0.0_f32;
	#[expect(clippy::cast_precision_loss, reason = "small sample counts")]
	for i in 0..count {
		let t = i as f32 / count as f32;
		let frequency = from + (to - from) * t;
		phase += std::f32::consts::TAU * frequency / RATE as f32;
		// A short fade in and a longer fade out, so there are no clicks.
		let envelope = (t * 20.0).min(1.0) * (1.0 - t).powf(1.5);
		#[expect(clippy::cast_possible_truncation, reason = "kept within i16")]
		let sample = (phase.sin() * envelope * volume * f32::from(i16::MAX)) as i16;
		samples.extend_from_slice(&sample.to_le_bytes());
	}
	wav(&samples)
}

/// Wrap 16-bit mono samples in a WAV header.
fn wav(data: &[u8]) -> Vec<u8> {
	let length = u32::try_from(data.len()).unwrap_or(0);
	let mut out = Vec::with_capacity(data.len() + 44);
	out.extend_from_slice(b"RIFF");
	out.extend_from_slice(&(36 + length).to_le_bytes());
	out.extend_from_slice(b"WAVEfmt ");
	out.extend_from_slice(&16_u32.to_le_bytes());
	out.extend_from_slice(&1_u16.to_le_bytes());
	out.extend_from_slice(&1_u16.to_le_bytes());
	out.extend_from_slice(&RATE.to_le_bytes());
	out.extend_from_slice(&(RATE * 2).to_le_bytes());
	out.extend_from_slice(&2_u16.to_le_bytes());
	out.extend_from_slice(&16_u16.to_le_bytes());
	out.extend_from_slice(b"data");
	out.extend_from_slice(&length.to_le_bytes());
	out.extend_from_slice(data);
	out
}

/// The file name of a sound, without `.wav`.
pub fn name(sound: Sound) -> &'static str {
	match sound {
		Sound::Move => "move",
		Sound::Wrap => "wrap",
		Sound::Edge => "edge",
		Sound::Open => "open",
		Sound::Close => "close",
		Sound::Enter => "enter",
		Sound::Pane => "pane",
		Sound::Error => "error",
		Sound::Loaded => "loaded",
	}
}

/// The tone made for a sound when there is no file for it.
fn made(sound: Sound) -> Vec<u8> {
	match sound {
		Sound::Move => tone(1400.0, 1400.0, 18, 0.18),
		Sound::Wrap => tone(700.0, 1600.0, 60, 0.22),
		Sound::Edge => tone(180.0, 160.0, 70, 0.3),
		Sound::Open => tone(500.0, 900.0, 80, 0.25),
		Sound::Close => tone(900.0, 500.0, 80, 0.25),
		Sound::Enter => tone(880.0, 1320.0, 45, 0.25),
		Sound::Pane => tone(660.0, 990.0, 50, 0.25),
		Sound::Error => tone(220.0, 150.0, 140, 0.3),
		Sound::Loaded => tone(1200.0, 1500.0, 35, 0.15),
	}
}

/// The sounds, ready to play.
pub struct Sounds {
	clips: HashMap<&'static str, Vec<u8>>,
}

impl Sounds {
	/// Make every sound, taking `sounds\<name>.wav` next to the program instead where it exists.
	pub fn load() -> Self {
		let folder = std::env::current_exe()
			.ok()
			.and_then(|p| p.parent().map(|d| d.join("sounds")));
		let all = [
			Sound::Move,
			Sound::Wrap,
			Sound::Edge,
			Sound::Open,
			Sound::Close,
			Sound::Enter,
			Sound::Pane,
			Sound::Error,
			Sound::Loaded,
		];
		let clips = all
			.into_iter()
			.map(|sound| {
				let file = folder
					.as_ref()
					.and_then(|f| std::fs::read(f.join(format!("{}.wav", name(sound)))).ok());
				(name(sound), file.unwrap_or_else(|| made(sound)))
			})
			.collect();
		Self { clips }
	}

	/// Play a sound, cutting off the one before (Windows plays one at a time).
	pub fn play(&self, sound: Sound) {
		if let Some(clip) = self.clips.get(name(sound)) {
			// SAFETY: the clip lives as long as `self`, which lives for the whole program.
			unsafe {
				PlaySoundW(
					clip.as_ptr().cast(),
					std::ptr::null_mut(),
					SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
				)
			};
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tones_are_wav_files_of_the_right_length() {
		let clip = tone(440.0, 440.0, 100, 0.5);
		assert_eq!(&clip[..4], b"RIFF");
		assert_eq!(&clip[8..16], b"WAVEfmt ");
		assert_eq!(clip.len(), 44 + 2205 * 2);
		assert_eq!(name(Sound::Pane), "pane");
	}
}
