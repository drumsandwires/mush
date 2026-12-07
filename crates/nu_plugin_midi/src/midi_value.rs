//! Helpers for building Nu [`Value`]s from raw MIDI data.
//!
//! Centralises record construction so all plugin commands produce
//! consistent field names, types, and ordering.

use mush_core::midi::classify::message_type;
use mush_midi_codec::constants::{MIDI_CHANNEL_MASK, STATUS_SYSEX_START};
use nu_protocol::{Record, Span, Value};

/// Build a Nu record from a raw MIDI message.
///
/// Fields:
/// | field       | type      | notes                                  |
/// |-------------|-----------|----------------------------------------|
/// | `type`      | `string`  | human-readable message type            |
/// | `channel`   | `int`     | channel nibble; `null` for system msgs |
/// | `data`      | `list`    | raw bytes as ints                      |
/// | `decoded`   | `nothing` | reserved for dissector output          |
/// | `timestamp` | `int`     | as supplied by the conductor           |
pub fn make_midi_record(data: &[u8], timestamp: u64) -> Value {
    let span = Span::unknown();
    let mut record = Record::new();

    let raw_status = data.first().copied().unwrap_or(0);
    let is_system = raw_status >= STATUS_SYSEX_START;

    let channel = if is_system {
        Value::nothing(span)
    } else {
        Value::int((raw_status & MIDI_CHANNEL_MASK) as i64, span)
    };

    let data_list = Value::list(
        data.iter().map(|b| Value::int(*b as i64, span)).collect(),
        span,
    );

    record.push("type",      Value::string(message_type(data), span));
    record.push("channel",   channel);
    record.push("data",      data_list);
    record.push("decoded",   Value::nothing(span));
    record.push("timestamp", Value::int(timestamp as i64, span));

    Value::record(record, span)
}