use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

pub struct Monitor;

impl SimplePluginCommand for Monitor {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi monitor"
    }

    fn description(&self) -> &str {
        "Stream engine updates to the terminal"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "path",
                SyntaxShape::Filepath,
                "Optional autosave path for the pre-roll buffer",
            )
            .input_output_type(Type::Nothing, Type::Nothing)
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "monitor").entered();
        tracing::debug!("monitor: run");

        let path: Option<String> = call.opt(0)?;
        let path = path
            .map(|s| crate::path::resolve_path(&s, engine))
            .transpose()?;

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::Monitor { path }))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::ActiveInputPort(port))) => {
                tracing::debug!(port = ?port, "monitor: input opened");
                Ok(Value::nothing(Span::unknown()))
            }
            Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                Err(LabeledError::new(e).with_label("MIDI error", call.head))
            }
            _ => Err(LabeledError::new("unexpected response from conductor")
                .with_label("here", call.head)),
        }
    }
}

