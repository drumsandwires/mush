use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_midi_codec::constants::{
    MIDI_CHANNEL_MASK, MIDI_STATUS_MASK, STATUS_ACTIVE_SENSING, STATUS_CHANNEL_PRESSURE,
    STATUS_CONTINUE, STATUS_CONTROL_CHANGE, STATUS_MTC_QUARTER_FRAME, STATUS_NOTE_OFF,
    STATUS_NOTE_ON, STATUS_PITCH_BEND, STATUS_POLY_PRESSURE, STATUS_PROGRAM_CHANGE,
    STATUS_SONG_POSITION, STATUS_SONG_SELECT, STATUS_START, STATUS_STOP, STATUS_SYSEX_END,
    STATUS_SYSEX_START, STATUS_SYSTEM_RESET, STATUS_TIMING_CLOCK, STATUS_TUNE_REQUEST,
};
use nu_plugin::{EvaluatedCall, PluginCommand};
use nu_protocol::{
    IntoInterruptiblePipelineData, LabeledError, PipelineData, Signature, Span, SyntaxShape, Type,
    Value,
};
use std::time::Duration;

/// Build a Nu record from a raw `MessageReceived` payload.
///
/// Fields: `type`, `channel`, `data`, `decoded`.
/// `channel` is `null` for system messages (status >= 0xF0).
/// `decoded` is `null` at MVP — reserved for dissector output.
fn make_record(data: &[u8], timestamp: u64) -> Value {
    let span = Span::unknown();
    let mut record = nu_protocol::Record::new();

    let raw_status = data.first().copied().unwrap_or(0);
    let is_system = raw_status >= STATUS_SYSEX_START;

    // Channel-voice: mask off channel nibble before matching.
    // System: compare directly.
    let type_str = if is_system {
        match raw_status {
            s if s == STATUS_SYSEX_START => "SysEx",
            s if s == STATUS_MTC_QUARTER_FRAME => "MTC",
            s if s == STATUS_SONG_POSITION => "SongPosition",
            s if s == STATUS_SONG_SELECT => "SongSelect",
            s if s == STATUS_TUNE_REQUEST => "TuneRequest",
            s if s == STATUS_SYSEX_END => "SysExEnd",
            s if s == STATUS_TIMING_CLOCK => "Clock",
            s if s == STATUS_START => "Start",
            s if s == STATUS_CONTINUE => "Continue",
            s if s == STATUS_STOP => "Stop",
            s if s == STATUS_ACTIVE_SENSING => "ActiveSensing",
            s if s == STATUS_SYSTEM_RESET => "SystemReset",
            _ => "Unknown",
        }
    } else {
        match raw_status & MIDI_STATUS_MASK {
            s if s == STATUS_NOTE_OFF => "NoteOff",
            s if s == STATUS_NOTE_ON => "NoteOn",
            s if s == STATUS_POLY_PRESSURE => "PolyAftertouch",
            s if s == STATUS_CONTROL_CHANGE => "ControlChange",
            s if s == STATUS_PROGRAM_CHANGE => "ProgramChange",
            s if s == STATUS_CHANNEL_PRESSURE => "ChannelAftertouch",
            s if s == STATUS_PITCH_BEND => "PitchBend",
            _ => "Unknown",
        }
    };

    let channel = if is_system {
        Value::nothing(span)
    } else {
        Value::int((raw_status & MIDI_CHANNEL_MASK) as i64, span)
    };

    let data_list = Value::list(
        data.iter().map(|b| Value::int(*b as i64, span)).collect(),
        span,
    );

    record.push("type", Value::string(type_str, span));
    record.push("channel", channel);
    record.push("data", data_list);
    record.push("decoded", Value::nothing(span));
    record.push("timestamp", Value::int(timestamp as i64, span));

    Value::record(record, span)
}

pub struct Receive;

impl PluginCommand for Receive {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi receive"
    }

    fn description(&self) -> &str {
        "Capture incoming MIDI messages and return them as a table. \
         Primarily for SysEx dumps and device queries. \
         Terminates on --count, --timeout (idle), Ctrl-C, or a trigger \
         token piped from `midi send --receive`."
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .named(
                "count",
                SyntaxShape::Int,
                "Stop after this many complete messages",
                Some('n'),
            )
            .named(
                "timeout",
                SyntaxShape::Duration,
                "Stop after this duration of inactivity (e.g. 2sec, 500ms)",
                Some('t'),
            )
            .input_output_types(vec![
                // Standalone: no pipeline input
                (
                    Type::Nothing,
                    Type::List(Box::new(Type::Record(vec![].into()))),
                ),
                // Chained from `midi send --receive`: trigger token
                (
                    Type::Nothing,
                    Type::List(Box::new(Type::Record(vec![].into()))),
                ),
            ])
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "receive").entered();
        tracing::debug!("receive: run");
        engine.set_gc_disabled(true).ok();

        let count: Option<i64> = call.get_flag("count")?;
        let timeout_ns: Option<i64> = call.get_flag("timeout")?;

        let count = count.map(|n| n as usize);
        // Nu Duration values are nanoseconds as i64.
        let timeout = timeout_ns.map(|ns| Duration::from_nanos(ns as u64));

        let mut client = plugin.client.lock().expect("client lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::Receive { count, timeout }))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        // Subscribe and collect until ReceiveComplete or cancellation.
        let mut subscriber = plugin
            .rt
            .block_on(plugin.subscriber())
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let cancelled = || engine.signals().interrupted();
        let poll = std::time::Duration::from_millis(50);

        let mut events: Vec<Value> = Vec::new();

        loop {
            match plugin
                .rt
                .block_on(subscriber.recv_update_or_cancelled(cancelled, poll))
            {
                None => break, // cancelled or socket closed
                Some(EngineUpdate::Midi(MidiUpdate::MessageReceived { data, timestamp })) => {
                    events.push(make_record(&data, timestamp));
                }
                Some(EngineUpdate::Midi(MidiUpdate::ReceiveComplete(_))) => break,
                Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                    return Err(LabeledError::new(e).with_label("conductor error", call.head));
                }
                Some(_) => continue,
            }
        }

        let span = call.head;
        Ok(events.into_iter().into_pipeline_data_with_metadata(
            span,
            engine.signals().clone(),
            None,
        ))
    }
}

