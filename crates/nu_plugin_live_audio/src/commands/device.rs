use crate::AudioPlugin;
use mush_core::update::{AudioUpdate, EngineUpdate};
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Record, Signature, Span, SyntaxShape, Type, Value};

use mush_core::transport::command::{AudioCommand, Command};

pub struct Device;

impl SimplePluginCommand for Device {
    type Plugin = AudioPlugin;

    fn name(&self) -> &str {
        "audio device"
    }

    fn description(&self) -> &str {
        "Get or set the active audio output device"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "name",
                SyntaxShape::String,
                "Device name to select; omit to query the current device",
            )
            .input_output_types(vec![
                (Type::Nothing, Type::Record(vec![].into())), // get
                (Type::Nothing, Type::Nothing),               // set
            ])
    }

    fn run(
        &self,
        plugin: &AudioPlugin,
        _engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "device").entered();
        tracing::debug!("device: run");

        let name: Option<String> = call.opt(0)?;
        let is_set = name.is_some();

        let cmd = match name {
            Some(n) => Command::Audio(AudioCommand::DeviceSet(n)),
            None => Command::Audio(AudioCommand::DeviceGet),
        };

        let mut client = plugin.client.lock().expect("client lock poisoned");
        let mut handle = plugin.handle.lock().expect("handle lock poisoned");

        plugin
            .rt
            .block_on(client.send_command(&cmd))
            .map_err(|e| LabeledError::new(e.to_string()))?;

        let update = plugin.rt.block_on(handle.recv());

        match update {
            Some(EngineUpdate::Audio(AudioUpdate::ActiveDevice(device))) if !is_set => {
                let mut record = Record::new();
                record.push(
                    "device",
                    Value::string(device.unwrap_or_default(), Span::unknown()),
                );
                tracing::debug!("device: get done");
                Ok(Value::record(record, Span::unknown()))
            }
            Some(EngineUpdate::Audio(AudioUpdate::ActiveDevice(_))) if is_set => {
                tracing::debug!("device: set done");
                Ok(Value::nothing(Span::unknown()))
            }
            Some(EngineUpdate::Audio(AudioUpdate::Error(e))) => {
                Err(LabeledError::new(e).with_label("audio error", call.head))
            }
            _ => Err(LabeledError::new("unexpected response from conductor")
                .with_label("here", call.head)),
        }
    }
}
