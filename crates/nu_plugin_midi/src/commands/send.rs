use crate::MidiPlugin;
use mush_core::transport::TransportCommand;
use mush_midi_codec::parse;
use nu_plugin::{EvaluatedCall, PluginCommand};
use nu_protocol::{LabeledError, PipelineData, Signature, Span, SyntaxShape, Type, Value};

pub struct Send;

impl PluginCommand for Send {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi send"
    }

    fn description(&self) -> &str {
        "Send a raw MIDI message — symbolic (midi send NoteOn C4 mf) or \
         numeric (midi send 0x90 0x3C 0x64). \
         Use --receive to pipe a trigger token to `midi receive`."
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
            .switch(
                "receive",
                "Emit a trigger token for piping into `midi receive`",
                Some('r'),
            )
            .input_output_types(vec![
                (Type::Nothing, Type::Nothing),
                // With --receive: emits a trigger token
                (Type::Nothing, Type::Nothing),
            ])
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "send").entered();
        tracing::debug!("send: run");
        engine.set_gc_disabled(true).ok();

        let status: String = call.req(0)?;
        let data: Vec<String> = call.rest(1)?;
        let with_receive = call.has_flag("receive")?;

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

        if with_receive {
            // Emit an empty trigger record — `midi receive` accepts Nothing
            // from the pipeline so this is a convention token only.
            // The real synchronisation is ZMQ ordering: the conductor will
            // not emit MessageReceived events before SendMessage is processed.
            Ok(PipelineData::Value(Value::nothing(Span::unknown()), None))
        } else {
            Ok(PipelineData::Empty)
        }
    }
}
