// crates/nu_plugin_midi/src/commands/port.rs

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Record, Signature, Span, Type, Value};

use crate::MidiPlugin;

pub struct Port;

impl SimplePluginCommand for Port {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi port"
    }

    fn description(&self) -> &str {
        "Show current MIDI port assignments (in and out)"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name()).input_output_type(Type::Nothing, Type::Record(vec![].into()))
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "port").entered();
        tracing::debug!("port: run");
        engine.set_gc_disabled(true).ok();

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and receive response all inside
        // block_on — ZmqSubscriber::connect requires a Tokio reactor context.
        let update = plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::MidiPortGet)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            Ok::<_, LabeledError>(sub.recv_update().await)
        })?;

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::PortAssignments { input, output })) => {
                let mut record = Record::new();
                record.push(
                    "in",
                    Value::string(input.unwrap_or_default(), Span::unknown()),
                );
                record.push(
                    "out",
                    Value::string(output.unwrap_or_default(), Span::unknown()),
                );
                tracing::debug!("port: done");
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
