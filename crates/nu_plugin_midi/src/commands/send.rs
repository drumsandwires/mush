use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_midi_codec::parse;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, SyntaxShape, Type, Value};

pub struct Send;

impl SimplePluginCommand for Send {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi send"
    }

    fn description(&self) -> &str {
        "Send a raw MIDI message — symbolic (midi send NoteOn C4 mf) or numeric (midi send 0x90 0x3C 0x64)"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .required(
                "status",
                SyntaxShape::String,
                "Status byte or symbolic name (e.g. NoteOn, 0x90)",
            )
            .rest(
                "data",
                SyntaxShape::String,
                "Data bytes or symbolic values (e.g. C4 mf, 0x3C 0x64)",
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
        let _span = tracing::debug_span!("command", cmd = "send").entered();
        tracing::debug!("send: run");
        engine.set_gc_disabled(true).ok();

        let status: String = call.req(0)?;
        let data: Vec<String> = call.rest(1)?;

        // Reconstruct the message string for the codec parser.
        let message = if data.is_empty() {
            status
        } else {
            format!("{} {}", status, data.join(" "))
        };

        let bytes = parse(&message).map_err(|e| {
            LabeledError::new(e.to_string()).with_label("invalid MIDI message", call.head)
        })?;

        let mut client = plugin.client.lock().expect("client lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&TransportCommand::SendMessage(bytes)))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        tracing::debug!("send: done");
        Ok(Value::nothing(Span::unknown()))
    }
}