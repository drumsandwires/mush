// crates/nu_plugin_midi/src/commands/ports.rs

use crate::MidiPlugin;
use mush_core::midi::types::MidiPortDirection;
use mush_core::transport::command::{Command, MidiCommand};
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, Type, Value};

pub struct Ports;

impl SimplePluginCommand for Ports {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi ports"
    }

    fn description(&self) -> &str {
        "List available MIDI input and output ports"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name()).input_output_type(
            Type::Nothing,
            Type::List(Box::new(Type::Record(vec![].into()))),
        )
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "ports").entered();
        tracing::debug!("ports: run");
        engine.set_gc_disabled(true).ok();

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and receive response all inside
        // block_on — ZmqSubscriber::connect requires a Tokio reactor context.
        let update = plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&Command::Midi(MidiCommand::PortList))
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            Ok::<_, LabeledError>(sub.recv_update().await)
        })?;

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::PortList(ports))) => {
                let rows = ports
                    .into_iter()
                    .map(|p| {
                        let direction = match p.direction {
                            MidiPortDirection::Input => "input",
                            MidiPortDirection::Output => "output",
                            MidiPortDirection::Thru => "thru",
                        };
                        let mut record = nu_protocol::Record::new();
                        record.push("index", Value::int(p.index as i64, Span::unknown()));
                        record.push("name", Value::string(p.name, Span::unknown()));
                        record.push("direction", Value::string(direction, Span::unknown()));
                        Value::record(record, Span::unknown())
                    })
                    .collect();
                tracing::debug!("ports: done");
                Ok(Value::list(rows, Span::unknown()))
            }
            Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                Err(LabeledError::new(e).with_label("MIDI error", call.head))
            }
            _ => Err(LabeledError::new("unexpected response from conductor")
                .with_label("here", call.head)),
        }
    }
}
