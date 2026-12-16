use crate::audio::timeline::TimelineEvent;
use crate::midi::types::MidiLoadError;
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use mush_midi_codec::constants::{
    DEFAULT_US_PER_BEAT, MICROS_PER_MINUTE, PITCH_BEND_CENTER, STATUS_CONTROL_CHANGE,
    STATUS_NOTE_OFF, STATUS_NOTE_ON, STATUS_PITCH_BEND, STATUS_PROGRAM_CHANGE,
};

use std::path::Path;

/// The data carried by a timeline event.
#[derive(Debug, Clone)]
pub enum MidiPayload {
    /// A raw MIDI message — channel, note, velocity or equivalent.
    /// Stored as three bytes matching the MIDI wire format.
    /// Two-byte messages (e.g. ProgramChange) use the third byte as 0.
    Midi([u8; 3]),

    /// A tempo change event.
    /// Stored as BPM for display — the timeline builder uses
    /// microseconds_per_beat internally during construction.
    TempoChange(f64),
}

/// Load a MIDI file from disk and build its timeline.
///
/// # Returns
/// A tuple of:
/// - sorted `Vec<TimelineEvent>` ready for linear dispatch
/// - the tick resolution (ticks-per-beat) from the file header
pub fn load_midi(
    path: &Path,
    sample_rate: u32,
    initial_bpm: f64,
) -> Result<(Vec<TimelineEvent<MidiPayload>>, u16), MidiLoadError> {
    let bytes = std::fs::read(path)?;
    load_midi_bytes(&bytes, sample_rate, initial_bpm)
}

/// Convert an already-parsed `Smf` into a sorted timeline.
/// Shared by `load_midi_bytes` and `load_mudl`.
fn smf_to_timeline(
    smf: Smf,
    sample_rate: u32,
    initial_bpm: f64,
) -> (Vec<TimelineEvent<MidiPayload>>, u16) {
    let ticks_per_beat = match smf.header.timing {
        Timing::Metrical(tpb) => tpb.as_int(),
        Timing::Timecode(fps, subframe) => (fps.as_f32() * subframe as f32) as u16,
    };

    let mut events: Vec<TimelineEvent<MidiPayload>> = Vec::new();
    let mut tempo_map = TempoMap::new(initial_bpm, ticks_per_beat as u64, sample_rate);

    for track in &smf.tracks {
        let mut absolute_tick: u64 = 0;
        for event in track {
            absolute_tick += event.delta.as_int() as u64;
            match event.kind {
                TrackEventKind::Midi { channel, message } => {
                    let sample_pos = tempo_map.ticks_to_samples(absolute_tick);
                    let payload = midi_message_to_payload(channel.as_int(), message);
                    if let Some(payload) = payload {
                        events.push(TimelineEvent {
                            sample_pos,
                            payload,
                        });
                    }
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us_per_beat)) => {
                    let sample_pos = tempo_map.ticks_to_samples(absolute_tick);
                    let bpm = MICROS_PER_MINUTE / us_per_beat.as_int() as f64;
                    tempo_map.add_change(absolute_tick, us_per_beat.as_int() as u64);
                    events.push(TimelineEvent {
                        sample_pos,
                        payload: MidiPayload::TempoChange(bpm),
                    });
                }
                _ => {}
            }
        }
    }

    events.sort_by_key(|e| e.sample_pos);
    (events, ticks_per_beat)
}

/// Build a sample-accurate timeline from raw MIDI bytes.
///
/// # Arguments
/// - `bytes`       — raw contents of a .mid file
/// - `sample_rate` — audio device sample rate in Hz (e.g. 44_100)
/// - `initial_bpm` — tempo to use before any tempo event is encountered
///
/// # Returns
/// A tuple of:
/// - sorted `Vec<TimelineEvent>` ready for linear dispatch
/// - the tick resolution (ticks-per-beat) from the file header,
///   for use when re-exporting to `.mid` or `.mudl`
// Refactor `load_midi_bytes` to delegate to `smf_to_timeline`.
pub fn load_midi_bytes(
    bytes: &[u8],
    sample_rate: u32,
    initial_bpm: f64,
) -> Result<(Vec<TimelineEvent<MidiPayload>>, u16), MidiLoadError> {
    let smf = Smf::parse(bytes)?;
    Ok(smf_to_timeline(smf, sample_rate, initial_bpm))
}

type LoadedMudl = (Vec<TimelineEvent<MidiPayload>>, u16);

/// Load a `.mudl` KDL file and build its timeline.
pub fn load_mudl(
    path: &Path,
    sample_rate: u32,
    initial_bpm: f64,
) -> Result<LoadedMudl, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    let doc: kdl::KdlDocument = text.parse()?;
    let smf = mudld::kdl_to_smf(&doc)?;
    Ok(smf_to_timeline(smf, sample_rate, initial_bpm))
}

/// A single tempo segment on the tempo map.
#[derive(Debug, Clone, Copy)]
struct TempoChange {
    /// Absolute tick position where this tempo takes effect.
    at_tick: u64,
    /// Tempo in microseconds per beat.
    us_per_beat: u64,
    /// Absolute sample position at the start of this segment.
    base_samples: f64,
}

/// Tracks tempo changes and converts tick positions to sample positions.
///
/// A MIDI file can change tempo multiple times. Each segment between
/// tempo changes must be converted using the tempo active during that
/// segment. TempoMap accumulates these segments as changes are
/// encountered during parsing.
struct TempoMap {
    /// Sorted by `at_tick` ascending.
    changes: Vec<TempoChange>,
    ticks_per_beat: u64,
    sample_rate: u32,
}

impl TempoMap {
    fn new(initial_bpm: f64, ticks_per_beat: u64, sample_rate: u32) -> Self {
        let initial_us = (MICROS_PER_MINUTE / initial_bpm) as u64;
        Self {
            changes: vec![TempoChange {
                at_tick: 0,
                us_per_beat: initial_us,
                base_samples: 0.0,
            }],
            ticks_per_beat,
            sample_rate,
        }
    }

    /// Register a tempo change at a given absolute tick position.
    fn add_change(&mut self, at_tick: u64, us_per_beat: u64) {
        let base_samples = self.ticks_to_samples(at_tick) as f64;
        self.changes.push(TempoChange {
            at_tick,
            us_per_beat,
            base_samples,
        });
    }

    /// Convert an absolute tick position to an absolute sample position.
    fn ticks_to_samples(&self, absolute_tick: u64) -> u64 {
        let change = self
            .changes
            .iter()
            .rev()
            .find(|c| c.at_tick <= absolute_tick)
            .copied()
            .unwrap_or(TempoChange {
                at_tick: 0,
                us_per_beat: DEFAULT_US_PER_BEAT,
                base_samples: 0.0,
            });

        let ticks_since_change = absolute_tick - change.at_tick;
        let samples_per_tick = (change.us_per_beat as f64 / self.ticks_per_beat as f64)
            * (self.sample_rate as f64 / 1_000_000.0);

        (change.base_samples + ticks_since_change as f64 * samples_per_tick) as u64
    }
}

/// Convert a midly MidiMessage to an EventPayload.
/// Returns None for messages we do not handle at v1.0.
fn midi_message_to_payload(channel: u8, message: MidiMessage) -> Option<MidiPayload> {
    let bytes = match message {
        MidiMessage::NoteOn { key, vel } => [STATUS_NOTE_ON | channel, key.as_int(), vel.as_int()],
        MidiMessage::NoteOff { key, vel } => {
            [STATUS_NOTE_OFF | channel, key.as_int(), vel.as_int()]
        }
        MidiMessage::Controller { controller, value } => [
            STATUS_CONTROL_CHANGE | channel,
            controller.as_int(),
            value.as_int(),
        ],
        MidiMessage::ProgramChange { program } => {
            [STATUS_PROGRAM_CHANGE | channel, program.as_int(), 0]
        }
        MidiMessage::PitchBend { bend } => {
            let value = (bend.as_int() + PITCH_BEND_CENTER) as u16;
            let lsb = (value & 0x7F) as u8;
            let msb = ((value >> 7) & 0x7F) as u8;
            [STATUS_PITCH_BEND | channel, lsb, msb]
        }

        // Aftertouch, SysEx, etc. — deferred to Phase 2
        _ => return None,
    };

    Some(MidiPayload::Midi(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_MID: &[u8] = include_bytes!("../../../../../tests/fixtures/test.mid");

    #[test]
    fn timeline_is_non_empty() {
        let (events, _tpb) = load_midi_bytes(TEST_MID, 44_100, 120.0).unwrap();
        assert!(!events.is_empty());
    }

    #[test]
    fn timeline_is_sorted() {
        let (events, _tpb) = load_midi_bytes(TEST_MID, 44_100, 120.0).unwrap();
        assert!(
            events
                .windows(2)
                .all(|w| w[0].sample_pos <= w[1].sample_pos),
            "timeline is not sorted by sample_pos"
        );
    }

    #[test]
    fn timeline_contains_midi_events() {
        let (events, _tpb) = load_midi_bytes(TEST_MID, 44_100, 120.0).unwrap();
        assert!(
            events
                .iter()
                .any(|e| matches!(e.payload, MidiPayload::Midi(_))),
            "no MIDI events found in timeline"
        );
    }

    #[test]
    fn higher_sample_rate_gives_larger_positions() {
        let (e44, _) = load_midi_bytes(TEST_MID, 44_100, 120.0).unwrap();
        let (e48, _) = load_midi_bytes(TEST_MID, 48_000, 120.0).unwrap();
        assert!(
            e48.last().unwrap().sample_pos > e44.last().unwrap().sample_pos,
            "48kHz timeline should have larger sample positions than 44.1kHz"
        );
    }

    #[test]
    fn has_sample_pos_impl_returns_field() {
        let event = TimelineEvent {
            sample_pos: 12_345,
            payload: MidiPayload::Midi([0x90, 60, 100]),
        };
        assert_eq!(event.sample_pos, 12_345);
    }

    #[test]
    fn tempo_map_default_is_120_bpm() {
        let map = TempoMap::new(120.0, 480, 44_100);
        // At 120 BPM, 480 ticks = 1 beat = 0.5 seconds = 22050 samples
        assert_eq!(map.ticks_to_samples(480), 22_050);
    }

    #[test]
    fn tempo_map_140_bpm() {
        let map = TempoMap::new(140.0, 480, 44_100);
        let expected = (44_100.0 * 60.0 / 140.0) as u64;
        let actual = map.ticks_to_samples(480);
        assert!(
            actual.abs_diff(expected) <= 1,
            "expected {expected} ±1, got {actual}"
        );
    }

    #[test]
    fn load_midi_bytes_returns_ticks_per_beat() {
        let (_events, tpb) = load_midi_bytes(TEST_MID, 44_100, 120.0).unwrap();
        assert!(tpb > 0, "ticks_per_beat must be non-zero");
    }
}
