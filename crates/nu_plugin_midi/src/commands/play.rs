use crate::MidiPlugin;
use mush_core::transport::{Command, MidiCommand};
use mush_core::transport::{MidiEvent, TransportCommand};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, Type, Value};

pub struct Play;

impl SimplePluginCommand for Play {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi play"
    }

    fn description(&self) -> &str {
        "Start MIDI playback; optionally pipe a list of events to queue"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name()).input_output_types(vec![
            (Type::Nothing, Type::Nothing),
            (
                Type::List(Box::new(Type::Record(vec![].into()))),
                Type::Nothing,
            ),
        ])
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        _call: &EvaluatedCall,
        input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "play").entered();
        tracing::debug!("play: run");
        engine.set_gc_disabled(true).ok();

        let mut client = plugin.client.lock().expect("client lock poisoned");

        if let Value::List { vals, .. } = input {
            for val in vals {
                let event = midi_event_from_value(val)?;
                plugin
                    .rt
                    .block_on(client.send_command(&Command::Midi(MidiCommand::QueueEvent(event))))
                    .map_err(|e| LabeledError::new(e.to_string()))?;
            }
        }

        plugin
            .rt
            .block_on(client.send_command(&Command::Transport(TransportCommand::Play)))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        // Play is fire-and-forget — conductor emits AudioUpdate::TransportStarted,
        // not a MidiUpdate, so we do not wait for an ack.
        tracing::debug!("play: done");
        Ok(Value::nothing(Span::unknown()))
    }
}

/// Extract a [`MidiEvent`] from a Nu record value.
///
/// Expected columns: `beat`, `channel`, `note`, `vel`, `duration`.
/// All columns are required; types must be numeric.
fn midi_event_from_value(val: &Value) -> Result<MidiEvent, LabeledError> {
    let span = val.span();

    let get_f64 = |key: &str| -> Result<f64, LabeledError> {
        val.get_data_by_key(key)
            .ok_or_else(|| {
                LabeledError::new(format!("missing column '{key}'"))
                    .with_label(format!("record must have a '{key}' column"), span)
            })?
            .as_float()
            .map_err(|e| {
                LabeledError::new(format!("column '{key}': {e}"))
                    .with_label("expected a number", span)
            })
    };

    let get_u8 = |key: &str| -> Result<u8, LabeledError> {
        let v = val
            .get_data_by_key(key)
            .ok_or_else(|| {
                LabeledError::new(format!("missing column '{key}'"))
                    .with_label(format!("record must have a '{key}' column"), span)
            })?
            .as_int()
            .map_err(|e| {
                LabeledError::new(format!("column '{key}': {e}"))
                    .with_label("expected an integer", span)
            })?;
        u8::try_from(v).map_err(|_| {
            LabeledError::new(format!("column '{key}' value {v} out of range 0–127"))
                .with_label("must be 0–127", span)
        })
    };

    Ok(MidiEvent {
        beat: get_f64("beat")?,
        channel: get_u8("channel")?,
        note: get_u8("note")?,
        vel: get_u8("vel")?,
        duration: get_f64("duration")?,
    })
}
