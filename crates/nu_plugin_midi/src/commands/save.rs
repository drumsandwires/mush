// crates/nu_plugin_midi/src/commands/save.rs

use std::path::PathBuf;

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, FileUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

use crate::MidiPlugin;

pub struct Save;

impl SimplePluginCommand for Save {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi save"
    }

    fn description(&self) -> &str {
        "Save the current conductor timeline to a MIDI or MUDL file"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .required("path", SyntaxShape::Filepath, "Path to .mid or .mudl file")
            .input_output_type(Type::Nothing, Type::Nothing)
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "save").entered();
        tracing::debug!("save: run");
        engine.set_gc_disabled(true).ok();

        let path: String = call.req(0)?;
        let path = PathBuf::from(path);

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and receive response all inside
        // block_on — ZmqSubscriber::connect requires a Tokio reactor context.
        let update = plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::Save(path))
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            Ok::<_, LabeledError>(sub.recv_update().await)
        })?;

        match update {
            Some(EngineUpdate::File(FileUpdate::SaveAck(path))) => {
                tracing::debug!(path = %path, "save: done");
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

