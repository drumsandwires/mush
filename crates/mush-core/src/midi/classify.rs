//! MIDI message classification by status byte.
//!
//! Provides a single pure function [`message_type`] that maps a raw MIDI
//! message to a human-readable type name. Used by all adapters (mish,
//! nu_plugin_midi, mash) to avoid duplicating the classification logic.
//!
//! All comparisons use constants from `mush_midi_codec::constants` —
//! no magic numbers.

use mush_midi_codec::constants::{
    MIDI_STATUS_MASK, STATUS_ACTIVE_SENSING, STATUS_CHANNEL_PRESSURE,
    STATUS_CONTINUE, STATUS_CONTROL_CHANGE, STATUS_MTC_QUARTER_FRAME,
    STATUS_NOTE_OFF, STATUS_NOTE_ON, STATUS_PITCH_BEND, STATUS_POLY_PRESSURE,
    STATUS_PROGRAM_CHANGE, STATUS_SONG_POSITION, STATUS_SONG_SELECT,
    STATUS_START, STATUS_STOP, STATUS_SYSEX_END, STATUS_SYSEX_START,
    STATUS_SYSTEM_RESET, STATUS_TIMING_CLOCK, STATUS_TUNE_REQUEST,
};

/// Classify a raw MIDI message by its status byte.
///
/// Returns a static string suitable for display or record fields.
/// Channel-voice messages (status < 0xF0) are masked before matching
/// so the channel nibble is ignored.
///
/// Returns `"Unknown"` for undefined or reserved status bytes.
///
/// # Examples
///
/// ```
/// use mush_core::midi::classify::message_type;
///
/// assert_eq!(message_type(&[0x90, 0x3C, 0x64]), "NoteOn");
/// assert_eq!(message_type(&[0xF0, 0x41, 0xF7]), "SysEx");
/// assert_eq!(message_type(&[]),                 "Unknown");
/// ```
pub fn message_type(data: &[u8]) -> &'static str {
    let status = match data.first().copied() {
        Some(s) => s,
        None => return "Unknown",
    };

    if status >= STATUS_SYSEX_START {
        match status {
            s if s == STATUS_SYSEX_START       => "SysEx",
            s if s == STATUS_MTC_QUARTER_FRAME => "MTC",
            s if s == STATUS_SONG_POSITION     => "SongPosition",
            s if s == STATUS_SONG_SELECT       => "SongSelect",
            s if s == STATUS_TUNE_REQUEST      => "TuneRequest",
            s if s == STATUS_SYSEX_END         => "SysExEnd",
            s if s == STATUS_TIMING_CLOCK      => "Clock",
            s if s == STATUS_START             => "Start",
            s if s == STATUS_CONTINUE          => "Continue",
            s if s == STATUS_STOP              => "Stop",
            s if s == STATUS_ACTIVE_SENSING    => "ActiveSensing",
            s if s == STATUS_SYSTEM_RESET      => "SystemReset",
            _                                  => "Unknown",
        }
    } else {
        match status & MIDI_STATUS_MASK {
            s if s == STATUS_NOTE_OFF         => "NoteOff",
            s if s == STATUS_NOTE_ON          => "NoteOn",
            s if s == STATUS_POLY_PRESSURE    => "PolyAftertouch",
            s if s == STATUS_CONTROL_CHANGE   => "ControlChange",
            s if s == STATUS_PROGRAM_CHANGE   => "ProgramChange",
            s if s == STATUS_CHANNEL_PRESSURE => "ChannelAftertouch",
            s if s == STATUS_PITCH_BEND       => "PitchBend",
            _                                 => "Unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_on_all_channels() {
        for ch in 0u8..16 {
            assert_eq!(message_type(&[0x90 | ch, 0x3C, 0x64]), "NoteOn");
        }
    }

    #[test]
    fn note_off_all_channels() {
        for ch in 0u8..16 {
            assert_eq!(message_type(&[0x80 | ch, 0x3C, 0x00]), "NoteOff");
        }
    }

    #[test]
    fn system_messages() {
        assert_eq!(message_type(&[0xF0, 0x41, 0xF7]), "SysEx");
        assert_eq!(message_type(&[0xF8]),              "Clock");
        assert_eq!(message_type(&[0xFA]),              "Start");
        assert_eq!(message_type(&[0xFB]),              "Continue");
        assert_eq!(message_type(&[0xFC]),              "Stop");
        assert_eq!(message_type(&[0xFE]),              "ActiveSensing");
        assert_eq!(message_type(&[0xFF]),              "SystemReset");
    }

    #[test]
    fn empty_slice_returns_unknown() {
        assert_eq!(message_type(&[]), "Unknown");
    }

    #[test]
    fn control_change_all_channels() {
        for ch in 0u8..16 {
            assert_eq!(message_type(&[0xB0 | ch, 0x07, 0x64]), "ControlChange");
        }
    }
}