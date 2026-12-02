//! MIDI protocol constants and tempo conversion values.
//!
//! Centralised here so all crates in the workspace reference the same
//! definitions rather than duplicating magic numbers.

// ---------------------------------------------------------------------------
// Tempo
// ---------------------------------------------------------------------------

/// Default microseconds per beat — equivalent to 120 BPM.
pub const DEFAULT_US_PER_BEAT: u64 = 500_000;

/// Microseconds per minute — used to convert between BPM and us/beat.
/// `us_per_beat = MICROS_PER_MINUTE / bpm`
pub const MICROS_PER_MINUTE: f64 = 60_000_000.0;

// ---------------------------------------------------------------------------
// MIDI status byte bases (before channel nibble is OR'd in)
// ---------------------------------------------------------------------------

/// Note Off — 0x80 | channel
pub const STATUS_NOTE_OFF: u8 = 0x80;

/// Note On — 0x90 | channel
pub const STATUS_NOTE_ON: u8 = 0x90;

/// Polyphonic Key Pressure (Aftertouch) — 0xA0 | channel
pub const STATUS_POLY_PRESSURE: u8 = 0xA0;

/// Control Change — 0xB0 | channel
pub const STATUS_CONTROL_CHANGE: u8 = 0xB0;

/// Program Change — 0xC0 | channel
pub const STATUS_PROGRAM_CHANGE: u8 = 0xC0;

/// Channel Pressure (Aftertouch) — 0xD0 | channel
pub const STATUS_CHANNEL_PRESSURE: u8 = 0xD0;

/// Pitch Bend Change — 0xE0 | channel
pub const STATUS_PITCH_BEND: u8 = 0xE0;

// ---------------------------------------------------------------------------
// System messages (no channel nibble)
// ---------------------------------------------------------------------------

/// System Exclusive start
pub const STATUS_SYSEX_START: u8 = 0xF0;

/// MIDI Time Code Quarter Frame
pub const STATUS_MTC_QUARTER_FRAME: u8 = 0xF1;

/// Song Position Pointer
pub const STATUS_SONG_POSITION: u8 = 0xF2;

/// Song Select
pub const STATUS_SONG_SELECT: u8 = 0xF3;

/// Tune Request
pub const STATUS_TUNE_REQUEST: u8 = 0xF6;

/// System Exclusive end
pub const STATUS_SYSEX_END: u8 = 0xF7;

/// Timing Clock
pub const STATUS_TIMING_CLOCK: u8 = 0xF8;

/// Start
pub const STATUS_START: u8 = 0xFA;

/// Continue
pub const STATUS_CONTINUE: u8 = 0xFB;

/// Stop
pub const STATUS_STOP: u8 = 0xFC;

/// Active Sensing
pub const STATUS_ACTIVE_SENSING: u8 = 0xFE;

/// System Reset
pub const STATUS_SYSTEM_RESET: u8 = 0xFF;

// ---------------------------------------------------------------------------
// Pitch bend
// ---------------------------------------------------------------------------

/// Centre value for 14-bit pitch bend — no bend applied.
/// Raw 14-bit range is 0..=16383; centre is 8192.
pub const PITCH_BEND_CENTER: i16 = 8192;

/// Maximum positive pitch bend value (14-bit).
pub const PITCH_BEND_MAX: u16 = 16383;

// ---------------------------------------------------------------------------
// General MIDI value ranges
// ---------------------------------------------------------------------------

/// Maximum value for a 7-bit MIDI data byte.
pub const MIDI_DATA_MAX: u8 = 127;

/// Number of MIDI channels (1–16, zero-indexed as 0–15).
pub const MIDI_CHANNEL_COUNT: u8 = 16;

/// Channel nibble mask — isolates the lower 4 bits of a status byte.
pub const MIDI_CHANNEL_MASK: u8 = 0x0F;

/// Status byte mask — isolates the upper 4 bits of a status byte.
pub const MIDI_STATUS_MASK: u8 = 0xF0;

