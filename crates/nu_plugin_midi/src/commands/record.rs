// crates/nu_plugin_midi/src/commands/record.rs

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

use crate::MidiPlugin;

pub struct Record;

impl SimplePluginCommand for Record {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi record"
    }

    fn description(&self) -> &str {
        "Start MIDI recording. \
         Recording continues until `midi stop` is called."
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
        engine.set_gc_disabled(true).ok();

        let path: Option<String> = call.opt(0)?;
        let path = path
            .map(|s| crate::path::resolve_path(&s, engine))
            .transpose()?;

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and loop for confirmation all
        // inside block_on — ZmqSubscriber::connect requires a Tokio reactor.
        plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::Record { start: true, path })
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;

            // Loop until RecordStarted confirmation — skip unrelated updates
            // that may have been in flight from a prior command.
            loop {
                match sub.recv_update().await {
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
