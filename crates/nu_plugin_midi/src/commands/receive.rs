use crate::MidiPlugin;
use mush_core::midi::classify::message_type;
use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use mush_midi_codec::constants::{MIDI_CHANNEL_MASK, STATUS_SYSEX_START};
use nu_plugin::{EvaluatedCall, PluginCommand};
use nu_protocol::IntoPipelineData;
use nu_protocol::{LabeledError, PipelineData, Signature, Span, SyntaxShape, Type, Value};

/// Build a Nu record from a raw `MessageReceived` payload.
///
/// Fields: `type`, `channel`, `data`, `decoded`, `timestamp`.
/// `channel` is `null` for system messages (status >= 0xF0).
/// `decoded` is `null` at MVP — reserved for dissector output.
fn make_record(data: &[u8], timestamp: u64) -> Value {
    let span = Span::unknown();
    let mut record = nu_protocol::Record::new();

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

    record.push("type", Value::string(message_type(data), span));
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
        let timeout = timeout_ns.map(|ns| std::time::Duration::from_nanos(ns as u64));

        let mut client = plugin.client.lock().expect("client lock poisoned");

        let signals = engine.signals().clone();
        let ctx = plugin.ctx.clone();
        let head = call.head;

        plugin
            .rt
            .block_on(async {
                let mut sub = ZmqSubscriber::connect_ready(&ctx, mush_core::addrs::PUB_INPROC)
                    .await
                    .map_err(|e| LabeledError::new(e.to_string()))?;

                client
                    .send_command(&TransportCommand::Receive { count, timeout })
                    .await
                    .map_err(|e| LabeledError::new(e.to_string()))?;

                let mut events: Vec<Value> = Vec::new();

                loop {
                    if signals.interrupted() {
                        break;
                    }
                    match sub
                        .recv_update_or_cancelled(
                            || signals.interrupted(),
                            std::time::Duration::from_millis(50),
                        )
                        .await
                    {
                        None => break,
                        Some(EngineUpdate::Midi(MidiUpdate::MessageReceived {
                            data,
                            timestamp,
                        })) => {
                            events.push(make_record(&data, timestamp));
                        }
                        Some(EngineUpdate::Midi(MidiUpdate::ReceiveComplete(_))) => break,
                        Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                            return Err(LabeledError::new(e).with_label("conductor error", head));
                        }
                        Some(_) => continue,
                    }
                }

                Ok(events)
            })
            .map(|events| {
                let span = call.head;
                Value::list(events, span).into_pipeline_data()
            })
    }
}
