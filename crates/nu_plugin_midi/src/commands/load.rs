// crates/nu_plugin_midi/src/commands/load.rs

use std::path::PathBuf;

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

use crate::MidiPlugin;

pub struct Load;

impl SimplePluginCommand for Load {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str { "midi load" }

    fn description(&self) -> &str {
        "Load a MIDI or MUDL file into the conductor timeline"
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
        let _span = tracing::debug_span!("command", cmd = "load").entered();
        tracing::debug!("load: run");
        engine.set_gc_disabled(true).ok();

        let path: String = call.req(0)?;
        let path = crate::path::resolve_path(&path, engine)?;

        let cmd = if path.extension().and_then(|e| e.to_str()) == Some("mudl") {
            TransportCommand::LoadMudl(path)
        } else {
            TransportCommand::LoadMidi(path)
        };

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and receive response all inside
        // block_on — ZmqSubscriber::connect requires a Tokio reactor context.
        let update = plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC).await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&cmd)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            Ok::<_, LabeledError>(sub.recv_update().await)
        })?;

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::LoadDatafileAck(path))) => {
                tracing::debug!(path = %path, "load: done");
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