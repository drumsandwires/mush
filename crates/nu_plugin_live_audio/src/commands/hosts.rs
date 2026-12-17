use crate::AudioPlugin;
use mush_core::update::{AudioUpdate, EngineUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, Type, Value};

use mush_core::transport::command::{AudioCommand, Command};
pub struct Hosts;

impl SimplePluginCommand for Hosts {
    type Plugin = AudioPlugin;

    fn name(&self) -> &str {
        "audio hosts"
    }

    fn description(&self) -> &str {
        "List available audio hosts"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .input_output_type(Type::Nothing, Type::List(Box::new(Type::String)))
    }

    fn run(
        &self,
        plugin: &AudioPlugin,
        _engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "hosts").entered();
        tracing::debug!("hosts: run");

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&Command::Audio(AudioCommand::HostList)))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            Some(EngineUpdate::Audio(AudioUpdate::HostList(names))) => {
                let span = Span::unknown();
                let rows = names
                    .into_iter()
                    .map(|n| Value::string(n, span))
                    .collect::<Vec<_>>();
                tracing::debug!("hosts: done");
                Ok(Value::list(rows, span))
            }
            Some(EngineUpdate::Audio(AudioUpdate::Error(e))) => {
                Err(LabeledError::new(e).with_label("audio error", call.head))
            }
            _ => Err(LabeledError::new("unexpected response from conductor")
                .with_label("here", call.head)),
        }
    }
}
