use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_core::update::{AudioUpdate, EngineUpdate, MidiUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, Type, Value};

pub struct Stop;

impl SimplePluginCommand for Stop {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi stop"
    }

    fn description(&self) -> &str {
        "Stop MIDI playback or recording"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name()).input_output_type(Type::Nothing, Type::Nothing)
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        _engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "stop").entered();
        tracing::debug!("stop: run");

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::Stop))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        plugin.rt.block_on(async {
            loop {
                match handle.recv().await {
                    // Recording was in progress — file written then transport stopped.
                    Some(EngineUpdate::Midi(MidiUpdate::RecordSaved(path, count))) => {
                        tracing::debug!(path, count, "stop: record saved");
                        // TransportStopped will follow — consume it.
                        continue;
                    }
                    Some(EngineUpdate::Midi(MidiUpdate::RecordEmpty)) => {
                        tracing::debug!("stop: record empty");
                        continue;
                    }
                    // Always emitted last by Stop handler.
                    Some(EngineUpdate::Audio(AudioUpdate::TransportStopped)) => {
                        tracing::debug!("stop: transport stopped");
                        return Ok(Value::nothing(Span::unknown()));
                    }
                    Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                        return Err(LabeledError::new(e).with_label("MIDI error", call.head));
                    }
                    Some(_) => continue,
                    None => {
                        return Err(LabeledError::new("conductor disconnected")
                            .with_label("here", call.head));
                    }
                }
            }
        })
    }
}
