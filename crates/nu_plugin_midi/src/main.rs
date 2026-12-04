// crates/nu_plugin_midi/src/main.rs

use mush_core::conductor::Conductor;
use mush_core::zmq_client::ZmqClient;
use mush_tracing::tracing;
use nu_plugin::{MsgPackSerializer, serve_plugin};
use nu_plugin_midi::MidiPlugin;

mod version;

fn main() -> anyhow::Result<()> {
    let _guard = mush_tracing::init(mush_tracing::TracingConfig::default());
    tracing::info!(plugin = "nu_plugin_midi", version = version::compact(), "starting");
    tracing::debug!(version = version::long(), "full version");

    let rt        = tokio::runtime::Runtime::new()?;
    let rt_handle = rt.handle().clone();

    let (conductor, midi_queue, audio_tx, midi_tx, ctx, client) =
        rt_handle.block_on(async {
            let (mut conductor, midi_queue, audio_tx, midi_tx) = Conductor::new(
                mush_core::addrs::CMD_INPROC,
                mush_core::addrs::PUB_INPROC,
                44_100,
            )?;
            let ctx = conductor.context().clone();

            // Keep-alive: prevents emit_all from seeing subs=0 and shutting
            // the conductor down. Drained by a background task so the channel
            // never fills. Must be spawned here, inside the runtime context.
            let mut keep_alive = conductor.subscribe();
            tokio::spawn(async move {
                while keep_alive.recv().await.is_some() {
                    // discard — exists only to keep subs non-empty
                }
            });

            let client = ZmqClient::connect(
                &ctx,
                mush_core::addrs::CMD_INPROC,
                mush_core::addrs::PUB_INPROC,
            )?;
            Ok::<_, anyhow::Error>((conductor, midi_queue, audio_tx, midi_tx, ctx, client))
        })?;

    // Conductor runs for the lifetime of the plugin process.
    rt_handle.spawn(async move { conductor.run().await });

    // Keep the runtime alive on a dedicated thread so async tasks
    // (conductor loop, ZMQ I/O, keep-alive drain) continue running
    // while serve_plugin blocks on the Nu plugin protocol.
    let _rt_guard = std::thread::spawn(move || {
        rt.block_on(std::future::pending::<()>());
    });

    // Keep queue/channel handles alive — dropping them would signal
    // the conductor to shut down.
    let _keep = (midi_queue, audio_tx, midi_tx);

    let plugin = MidiPlugin::new(client, ctx, rt_handle);
    serve_plugin(&plugin, MsgPackSerializer);
    Ok(())
}