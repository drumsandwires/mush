// crates/nu_plugin_midi/src/commands/monitor.rs

use mush_core::transport::TransportCommand;
use mush_core::update::{EngineUpdate, MidiUpdate};
use mush_core::zmq_client::ZmqSubscriber;
use nu_plugin::{EvaluatedCall, PluginCommand};
use nu_protocol::{
    IntoInterruptiblePipelineData, LabeledError, PipelineData, Signature, Span, SyntaxShape, Type,
    Value,
};

use crate::MidiPlugin;

pub struct Monitor;

impl PluginCommand for Monitor {
    type Plugin = MidiPlugin;

    fn name(&self) -> &str {
        "midi monitor"
    }

    fn description(&self) -> &str {
        "Open the MIDI input port and stream incoming events. \
         Each event is a record with fields: channel, note, vel. \
         Runs until interrupted (Ctrl-C) or the conductor shuts down."
    }

    fn signature(&self) -> Signature {
        Signature::build(self.name())
            .optional(
                "path",
                SyntaxShape::Filepath,
                "Optional autosave path for the pre-roll buffer",
            )
            .input_output_type(
                Type::Nothing,
                Type::List(Box::new(Type::Record(vec![].into()))),
            )
    }

    fn run(
        &self,
        plugin: &MidiPlugin,
        engine: &nu_plugin::EngineInterface,
        call: &EvaluatedCall,
        _input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let _span = tracing::debug_span!("command", cmd = "monitor").entered();
        tracing::debug!("monitor: run");
        engine.set_gc_disabled(true).ok();

        let path: Option<String> = call.opt(0)?;
        let path = path
            .map(|s| crate::path::resolve_path(&s, engine))
            .transpose()?;

        let head = call.head;
        let mut client = plugin.client.lock().expect("client lock poisoned");

        // Connect subscriber, send Monitor command, and wait for port-open
        // confirmation all inside block_on — ZmqSubscriber::connect requires
        // a Tokio reactor context. Errors here are returned immediately before
        // the stream is handed to Nu.
        plugin.rt.block_on(async {
            let mut sub = ZmqSubscriber::connect_ready(&plugin.ctx, mush_core::addrs::PUB_INPROC)
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            client
                .send_command(&TransportCommand::Monitor { path })
                .await
                .map_err(|e| LabeledError::new(e.to_string()))?;
            match sub.recv_update().await {
                Some(EngineUpdate::Midi(MidiUpdate::ActiveInputPort(port))) => {
                    tracing::debug!(port = ?port, "monitor: input port opened");
                    Ok(())
                }
                Some(EngineUpdate::Midi(MidiUpdate::Error(e))) => {
                    Err(LabeledError::new(e).with_label("MIDI error", head))
                }
                _ => Err(LabeledError::new("unexpected response from conductor")
                    .with_label("here", head)),
            }
        })?;

        // Client lock no longer needed — release before spawning the thread.
        drop(client);

        let ctx = plugin.ctx.clone();
        let rt = plugin.rt.clone();
        let signals = engine.signals().clone();

        let (tx, rx) = std::sync::mpsc::channel::<Value>();

        // Spawn a thread to drive the async recv loop and feed the channel.
        // The thread exits when:
        //   - the conductor closes the channel (recv_update returns None)
        //   - Nu drops the stream (tx.send returns Err)
        //   - signals.interrupted() returns true (Ctrl-C)
        std::thread::spawn(move || {
            rt.block_on(async move {
                // Fresh subscriber for the streaming phase — the setup
                // subscriber above has already consumed the confirmation.
                let mut stream_sub =
                    match ZmqSubscriber::connect_ready(&ctx, mush_core::addrs::PUB_INPROC).await {
                        Ok(s) => s,
                        Err(e) => {
                            tracing::error!(
                                error = %e,
                                "monitor: failed to connect stream subscriber"
                            );
                            return;
                        }
                    };

                loop {
                    // Respect Ctrl-C / Nu pipeline interruption.
                    if signals.interrupted() {
                        tracing::debug!("monitor: interrupted");
                        break;
                    }

                    match stream_sub
                        .recv_update_or_cancelled(
                            || signals.interrupted(),
                            std::time::Duration::from_millis(100),
                        )
                        .await
                    {
                        Some(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                            channel,
                            note,
                            vel,
                        })) => {
                            let mut record = nu_protocol::Record::new();
                            record.push("channel", Value::int(channel as i64, Span::unknown()));
                            record.push("note", Value::int(note as i64, Span::unknown()));
                            record.push("vel", Value::int(vel as i64, Span::unknown()));
                            if tx.send(Value::record(record, Span::unknown())).is_err() {
                                // Nu dropped the stream — stop quietly.
                                tracing::debug!("monitor: stream consumer dropped");
                                break;
                            }
                        }
                        Some(_) => continue, // ignore unrelated updates
                        None => {
                            // Conductor shut down or channel closed.
                            tracing::debug!("monitor: conductor channel closed");
                            break;
                        }
                    }
                }
            });
        });

        Ok(rx
            .into_iter()
            .into_pipeline_data(call.head, engine.signals().clone()))
    }
}

