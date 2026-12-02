use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Record, Signature, Span, SyntaxShape, Type, Value};

pub struct Load;

impl SimplePluginCommand for Load {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi load"
    }

    fn description(&self) -> &str {
        "Load a MIDI file (.mid or .mudl)"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .required("path", SyntaxShape::Filepath, "Path to the MIDI file")
            .input_output_type(Type::Nothing, Type::Record(vec![].into()))
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "load").entered();
        tracing::debug!("load: run");

        let path: String = call.req(0)?;
        let path = crate::path::resolve_path(&path, engine)?;

        let cmd = match path.extension().and_then(|e| e.to_str()) {
            Some("mudl") => TransportCommand::LoadMudl(path.clone()),
            _ => TransportCommand::LoadMidi(path.clone()),
        };

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&cmd))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::LoadDatafileAck(p))) => {
                let mut record = Record::new();
                record.push("path", Value::string(p, Span::unknown()));
                tracing::debug!("load: done");
                Ok(Value::record(record, Span::unknown()))
            }
            Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                Err(LabeledError::new(e).with_label("MIDI error", call.head))
            }
            _ => Err(LabeledError::new("unexpected response from conductor")
                .with_label("here", call.head)),
        }
    }
}

