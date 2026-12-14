// crates/nu_plugin_midi/src/commands/port_out.rs

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Record, Signature, Span, SyntaxShape, Type, Value};

use crate::MidiPlugin;

pub struct PortOut;

impl SimplePluginCommand for PortOut {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi port out"
    }

    fn description(&self) -> &str {
        "Get or set the active MIDI output port. \
         Without argument: show current. \
         With argument: set by name or substring."
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "port",
                SyntaxShape::String,
                "Port name or substring to set; omit to get current assignment",
            )
            .input_output_types(vec![
                (Type::Nothing, Type::Record(vec![].into())),
                (Type::Nothing, Type::Nothing),
            ])
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "port out").entered();
        tracing::debug!("port out: run");
        engine.set_gc_disabled(true).ok();

        let selector: Option<String> = call.opt(0)?;
        let is_set = selector.is_some();

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and receive response all inside
        // block_on — ZmqSubscriber::connect requires a Tokio reactor context.
        let update = plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::MidiOutputPort(selector))
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            Ok::<_, LabeledError>(sub.recv_update().await)
        })?;

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::ActivePort(port))) if !is_set => {
                let mut record = Record::new();
                record.push(
                    "out",
                    Value::string(port.unwrap_or_default(), Span::unknown()),
                );
                tracing::debug!("port out: get done");
                Ok(Value::record(record, Span::unknown()))
            }
            Some(EngineUpdate::Midi(MidiUpdate::ActivePort(_))) if is_set => {
                tracing::debug!("port out: set done");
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
