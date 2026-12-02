use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

pub struct Record;

impl SimplePluginCommand for Record {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi record"
    }

    fn description(&self) -> &str {
        "Start MIDI recording"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "path",
                SyntaxShape::Filepath,
                "Optional path to save the recording when stopped",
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
        let _span = tracing::debug_span!("command", cmd = "record").entered();
        tracing::debug!("record: run");

        let path: Option<String> = call.opt(0)?;
        let path = path
            .map(|s| crate::path::resolve_path(&s, engine))
            .transpose()?;

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::Record { start: true, path }))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        plugin.rt.block_on(async {
            loop {
                match handle.recv().await {
                    Some(EngineUpdate::Midi(MidiUpdate::RecordStarted)) => {
                        tracing::debug!("record: started");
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
