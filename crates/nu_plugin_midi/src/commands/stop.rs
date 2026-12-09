// crates/nu_plugin_midi/src/commands/stop.rs

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, TransportUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, SimplePluginCommand};
use nu_protocol::{LabeledError, Signature, Span, Type, Value};

use crate::MidiPlugin;

pub struct Stop;

impl SimplePluginCommand for Stop {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi stop"
    }

    fn description(&self) -> &str {
        "Stop transport playback"
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name()).input_output_type(Type::Nothing, Type::Nothing)
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: &Value,
    ) -> Result<Value, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "stop").entered();
        tracing::debug!("stop: run");
        engine.set_gc_disabled(true).ok();

        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send command, and loop for confirmation all
        // inside block_on — ZmqSubscriber::connect requires a Tokio reactor.
        // Loop discards unrelated updates (e.g. TransportStarted emitted by
        // a prior `midi play` that was not consumed) until TransportStopped
        // arrives or the conductor disconnects.
        plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::Stop)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;

            loop {
                match sub.recv_update().await {
                    Some(EngineUpdate::Transport(TransportUpdate::Stopped)) => {
                        tracing::debug!("stop: done");
                        return Ok(Value::nothing(Span::unknown()));
                    }
                    Some(EngineUpdate::Midi(mush_core::update::MidiUpdate::Error(e))) => {
                        return Err(LabeledError::new(e).with_label("MIDI error", call.head));
                    }
                    Some(_) => {
                        // Skip unrelated updates — TransportStarted, PlayheadMoved,
                        // EventDispatched, etc. may be in flight from prior commands.
                        continue;
                    }
                    None => {
                        return Err(LabeledError::new("conductor disconnected")
                            .with_label("here", call.head));
                    }
                }
            }
        })
    }
}

