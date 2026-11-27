use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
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
        _call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "stop").entered();
        tracing::debug!("stop: run");

        let mut client = plugin.client.lock().expect("client lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::Stop))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        // Stop is fire-and-forget — conductor emits AudioUpdate::TransportStopped,
        // not a MidiUpdate, so we do not wait for an ack.
        tracing::debug!("stop: done");
        Ok(Value::nothing(Span::unknown()))
    }
}

