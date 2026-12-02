use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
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
        "Get or set the active MIDI output port. Without argument: show current. With argument: set by name or substring."
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "port",
                SyntaxShape::String,
                "Port name or substring to set; omit to get current assignment",
            )
            .input_output_types(vec![
                (Type::Nothing, Type::Record(vec![].into())), // get
                (Type::Nothing, Type::Nothing),               // set
            ])
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        _engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "port out").entered();
        tracing::debug!("port out: run");

        let selector: Option<String> = call.opt(0)?;
        let is_set = selector.is_some();

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::MidiOutputPort(selector)))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            // get — no arg supplied, conductor returns current assignment
            Some(EngineUpdate::Midi(MidiUpdate::ActivePort(port))) if !is_set => {
                let mut record = Record::new();
                record.push("out", Value::string(port.unwrap_or_default(), Span::unknown()));
                tracing::debug!("port out: get done");
                Ok(Value::record(record, Span::unknown()))
            }
            // set — arg supplied, conductor acks with ActivePort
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