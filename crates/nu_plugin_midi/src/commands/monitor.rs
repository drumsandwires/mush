use mush_core::transport::{Command, MidiCommand};
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use mush_midi_codec::Style;
use nu_plugin::{EvaluatedCall, PluginCommand};
use nu_protocol::{
    IntoInterruptiblePipelineData, LabeledError, PipelineData, Signature, Span, SyntaxShape, Type,
    Value,
};

use crate::MidiPlugin;

/// Output format for MIDI event fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Long,
    Short,
    Hex,
    Decimal,
    Octal,
}

impl Format {
    fn from_str(s: &str, span: Span) -> Result<Self, LabeledError> {
        match s {
            "long" => Ok(Self::Long),
            "short" => Ok(Self::Short),
            "hex" => Ok(Self::Hex),
            "decimal" => Ok(Self::Decimal),
            "octal" => Ok(Self::Octal),
            other => Err(LabeledError::new(format!(
                "unknown format '{other}': expected long, short, hex, decimal, or octal"
            ))
            .with_label("here", span)),
        }
    }
}

/// Reconstruct the MIDI status byte from channel and velocity.
///
/// Uses the vel==0 convention for NoteOff.
fn status_byte(channel: u8, vel: u8) -> u8 {
    if vel == 0 {
        0x80 | (channel & 0x0F)
    } else {
        0x90 | (channel & 0x0F)
    }
}

/// Build a Nu record from a MIDI event according to the requested format.
///
/// Fields: status, channel, note, vel.
/// For long/short: status, note, and vel are symbolic strings;
/// channel is always an integer.
/// For hex/decimal/octal: all fields are integers (decimal in the stream —
/// base only differs in --raw line output).
fn make_record(status: u8, channel: u8, note: u8, vel: u8, format: Format) -> Value {
    let span = Span::unknown();
    let mut record = nu_protocol::Record::new();

    match format {
        Format::Long | Format::Short => {
            let style = if format == Format::Long {
                Style::Long
            } else {
                Style::Short
            };
            let formatted = mush_midi_codec::format(&[status, note, vel], style)
                .unwrap_or_else(|_| format!("{status} {note} {vel}"));
            // Codec returns "StatusName NoteName VelName" — three space-separated tokens at v1.0.
            let mut parts = formatted.splitn(3, ' ');
            let status_s = parts.next().unwrap_or("?").to_string();
            let note_s = parts.next().unwrap_or("?").to_string();
            let vel_s = parts.next().unwrap_or("?").to_string();
            record.push("status", Value::string(status_s, span));
            record.push("channel", Value::int(channel as i64, span));
            record.push("note", Value::string(note_s, span));
            record.push("vel", Value::string(vel_s, span));
        }
        Format::Hex | Format::Decimal | Format::Octal => {
            record.push("status", Value::int(status as i64, span));
            record.push("channel", Value::int(channel as i64, span));
            record.push("note", Value::int(note as i64, span));
            record.push("vel", Value::int(vel as i64, span));
        }
    }

    Value::record(record, span)
}

/// Format a MIDI event as a single display line for --raw output.
fn make_raw_line(status: u8, channel: u8, note: u8, vel: u8, format: Format) -> String {
    match format {
        Format::Long | Format::Short => {
            let style = if format == Format::Long {
                Style::Long
            } else {
                Style::Short
            };
            mush_midi_codec::format(&[status, note, vel], style)
                .unwrap_or_else(|_| format!("{status} {note} {vel}"))
        }
        Format::Decimal => format!("{status} {channel} {note} {vel}"),
        Format::Hex => format!("{status:#04X} {channel:#04X} {note:#04X} {vel:#04X}"),
        Format::Octal => format!("{status:#05o} {channel:#05o} {note:#05o} {vel:#05o}"),
    }
}

pub struct Monitor;

impl PluginCommand for Monitor {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi monitor"
    }

    fn description(&self) -> &str {
        "Open the MIDI input port and stream incoming events. \
         Default output is a pipeable ListStream of records with fields: \
         status, channel, note, vel. Use --raw for a human-readable stream. \
         Runs until interrupted (Ctrl-C) or the conductor shuts down."
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "path",
                SyntaxShape::Filepath,
                "Optional autosave path for the pre-roll buffer",
            )
            .switch(
                "raw",
                "Print one line per event to the terminal instead of streaming records",
                Some('r'),
            )
            .named(
                "format",
                SyntaxShape::String,
                "Output format: long (default), short, hex, decimal, octal",
                Some('f'),
            )
            .input_output_types(vec![
                (Type::Nothing, Type::Nothing),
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
        let _span = tracing::debug_span!("command", cmd = "monitor").entered();
        tracing::debug!("monitor: run");
        engine.set_gc_disabled(true).ok();

        let path: Option<String> = call.opt(0)?;
        let path = path
            .map(|s| crate::path::resolve_path(&s, engine))
            .transpose()?;
        let head = call.head;
        let raw = call.has_flag("raw")?;
        let format = match call.get_flag::<Value>("format")? {
            Some(v) => Format::from_str(v.as_str()?, v.span())?,
            None => Format::Long,
        };

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Send Monitor command and wait for ActiveInputPort handshake.
        plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&Command::Midi(MidiCommand::Monitor { path }))
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            match sub.recv_update().await {
                Some(EngineUpdate::Midi(MidiUpdate::ActiveInputPort(port))) => {
                    tracing::debug!(port = ?port, "monitor: input port opened");
                    Ok(())
                }
                Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                    Err(LabeledError::new(e).with_label("MIDI error", head))
                }
                _ => Err(LabeledError::new("unexpected response from conductor")
                    .with_label("here", head)),
            }
        })?;

        drop(client);

        let ctx = plugin.ctx.clone();
        let rt = plugin.rt.clone();
        let signals = engine.signals().clone();

        if raw {
            // --raw: block until interrupted, printing one line per event.
            rt.block_on(async move {
                let mut stream_sub = match ZmqSubscriber::connect_ready(
                    &ctx,
                    mush_core::addrs::PUB_INPROC,
                )
                .await
                {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::error!(error = %e, "monitor: failed to connect stream subscriber");
                        return;
                    }
                };

                loop {
                    if signals.interrupted() {
                        tracing::debug!("monitor: interrupted");
                        break;
                    }
                    match stream_sub
                        .recv_update_or_cancelled(
                            || signals.interrupted(),
                            std::time::Duration::from_millis(100),
                        )
                        .await
                    {
                        Some(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                            channel,
                            note,
                            vel,
                        })) => {
                            let status = status_byte(channel, vel);
                            let line = make_raw_line(status, channel, note, vel, format);
                            println!("{line}");
                        }
                        Some(_) => continue,
                        None => {
                            tracing::debug!("monitor: conductor channel closed");
                            break;
                        }
                    }
                }
            });
            Ok(PipelineData::Empty)
        } else {
            // Default: stream records for pipeline use.
            let (tx, rx) = std::sync::mpsc::channel::<Value>();
            std::thread::spawn(move || {
                rt.block_on(async move {
                    let mut stream_sub = match ZmqSubscriber::connect_ready(
                        &ctx,
                        mush_core::addrs::PUB_INPROC,
                    )
                    .await
                    {
                        Ok(s)  => s,
                        Err(e) => {
                            tracing::error!(error = %e, "monitor: failed to connect stream subscriber");
                            return;
                        }
                    };

                    loop {
                        if signals.interrupted() {
                            tracing::debug!("monitor: interrupted");
                            break;
                        }
                        match stream_sub
                            .recv_update_or_cancelled(
                                || signals.interrupted(),
                                std::time::Duration::from_millis(100),
                            )
                            .await
                        {
                            Some(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                                channel, note, vel,
                            })) => {
                                let status = status_byte(channel, vel);
                                let record = make_record(status, channel, note, vel, format);
                                if tx.send(record).is_err() {
                                    tracing::debug!("monitor: stream consumer dropped");
                                    break;
                                }
                            }
                            Some(_) => continue,
                            None => {
                                tracing::debug!("monitor: conductor channel closed");
                                break;
                            }
                        }
                    }
                });
            });
            Ok(rx
                .into_iter()
                .into_pipeline_data(call.head, engine.signals().clone()))
        }
    }
}
