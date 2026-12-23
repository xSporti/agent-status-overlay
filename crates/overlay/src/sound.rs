//! Two quiet sounds, computed instead of shipped as files.

use agent_status_core::chime::Chime;
use std::f32::consts::TAU;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

const RATE: u32 = 44_100;
/// Share of full volume. Users can lower it further in the Windows volume mixer.
const VOLUME: f32 = 0.10;

/// Plays without waiting. False if Windows has no way to play it.
pub fn play(chime: Chime) -> bool {
    static NEEDS_USER: OnceLock<Vec<u8>> = OnceLock::new();
    static FINISHED: OnceLock<Vec<u8>> = OnceLock::new();
    // Start in seconds and pitch in Hertz of each note.
    let sound = match chime {
        Chime::NeedsUser => NEEDS_USER.get_or_init(|| wav(&[(0.0, 659.3), (0.14, 880.0)])),
        Chime::Finished => FINISHED.get_or_init(|| wav(&[(0.0, 587.3)])),
    };
    // SAFETY: with SND_MEMORY the pointer is a complete WAV file. It is static, so it
    // outlives the playback that goes on after this call.
    unsafe { PlaySoundW(sound.as_ptr().cast(), null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) != 0 }
}

/// Soft bell notes as a mono 16 bit WAV file.
fn wav(notes: &[(f32, f32)]) -> Vec<u8> {
    const NOTE_SECONDS: f32 = 0.6;
    let seconds = notes.iter().map(|(start, _)| start + NOTE_SECONDS).fold(0.0, f32::max);
    let samples = (0..(seconds * RATE as f32) as u32).map(|index| {
        let time = index as f32 / RATE as f32;
        let level: f32 = notes
            .iter()
            .map(|(start, pitch)| (time - start, pitch))
            .filter(|(age, _)| (0.0..NOTE_SECONDS).contains(age))
            .map(|(age, pitch)| {
                // Fades at both ends, because a jump would click.
                let envelope = (age / 0.008).min(1.0) * (-age * 8.0).exp() * ((NOTE_SECONDS - age) / 0.05).min(1.0);
                envelope * ((TAU * pitch * age).sin() + 0.2 * (TAU * 2.0 * pitch * age).sin())
            })
            .sum();
        ((level * VOLUME).clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
    });
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let size = data.len() as u32;
    let mut file = Vec::with_capacity(data.len() + 44);
    file.extend(b"RIFF");
    file.extend((size + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend(1u16.to_le_bytes()); // PCM
    file.extend(1u16.to_le_bytes()); // mono
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(data);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_quiet_and_end_softly() {
        let file = wav(&[(0.0, 659.3), (0.14, 880.0)]);
        assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize, file.len() - 8);
        let samples: Vec<i16> = file[44..].chunks(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
        let peak = samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap();
        assert!((1_000..7_000).contains(&peak), "{peak}");
        assert!(samples[0].abs() < 50 && samples.last().unwrap().abs() < 50);
    }
}
