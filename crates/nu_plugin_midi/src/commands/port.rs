use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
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
        Signature::build(self.name())
            .input_output_type(Type::Nothing, Type::Record(vec![].into()))
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        _engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "port").entered();
        tracing::debug!("port: run");

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::MidiPortGet))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            Some(EngineUpdate::Midi(MidiUpdate::PortAssignments { input, output })) => {
                let mut record = Record::new();
                record.push("in",  Value::string(input.unwrap_or_default(),  Span::unknown()));
                record.push("out", Value::string(output.unwrap_or_default(), Span::unknown()));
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