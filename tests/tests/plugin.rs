use mush_core::conductor::Conductor;
use mush_core::zmq_client::ZmqClient;
use nu_plugin_midi::MidiPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::{Span, Value};

// ── helper ────────────────────────────────────────────────────────────────────

fn make_plugin() -> Result<MidiPlugin, Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    let rt_handle = rt.handle().clone();

    let (conductor, midi_queue, audio_tx, midi_tx, ctx, sub_handle) =
        rt_handle.block_on(async {
            let (mut conductor, midi_queue, audio_tx, midi_tx) = Conductor::new(
                mush_core::addrs::CMD_INPROC,
                mush_core::addrs::PUB_INPROC,
                44_100,
            )?;
            let sub_handle = conductor.subscribe();
            let ctx = conductor.context().clone();
            Ok::<_, anyhow::Error>((conductor, midi_queue, audio_tx, midi_tx, ctx, sub_handle))
        })?;

    let client = rt_handle.block_on(async {
        Ok::<_, anyhow::Error>(ZmqClient::connect(
            &ctx,
            mush_core::addrs::CMD_INPROC,
            mush_core::addrs::PUB_INPROC,
        )?)
    })?;

    rt_handle.spawn(async move { conductor.run().await });

    // Keep senders alive so conductor channels stay open.
    std::mem::forget((midi_queue, audio_tx, midi_tx));

    // Keep the runtime alive for the duration of the test by leaking it.
    // PluginTest is synchronous; the rt_handle embedded in MidiPlugin drives
    // all async calls via block_on.
    let handle = rt_handle.clone();
    std::mem::forget(rt);

    Ok(MidiPlugin::new(client, sub_handle, handle))
}

fn plugin_test(plugin: MidiPlugin) -> Result<PluginTest, Box<dyn std::error::Error>> {
    Ok(PluginTest::new("nu_plugin_midi", plugin.into())?)
}

// ── SP-9-9 midi ports ────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_ports_returns_list() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?
        .eval("midi ports")?
        .into_value(Span::test_data())?;

    assert!(
        matches!(result, Value::List { .. }),
        "expected a list, got: {result:?}"
    );
    Ok(())
}

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_ports_records_have_expected_columns() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?
        .eval("midi ports")?
        .into_value(Span::test_data())?;

    if let Value::List { vals, .. } = result {
        for row in vals {
            if let Value::Record { val, .. } = row {
                assert!(val.get("direction").is_some(), "missing column: direction");
                assert!(val.get("index").is_some(), "missing column: index");
                assert!(val.get("name").is_some(), "missing column: name");
            } else {
                panic!("expected record rows, got: {row:?}");
            }
        }
    } else {
        panic!("expected a list");
    }
    Ok(())
}

// ── SP-9-10 midi play pipeline ────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_play_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = plugin_test(make_plugin()?)?;

    // Load then play then stop — each as a separate eval.
    pt.eval("midi load fixtures/test.mid")?;
    pt.eval("midi play")?;
    pt.eval("midi stop")?;

    Ok(())
}

// ── SP-9-2 midi ports (nu) ────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_port_get_ok() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?
        .eval("midi port")?
        .into_value(Span::test_data())?;

    // midi port returns a record with `in` and `out` keys.
    if let Value::Record { val, .. } = result {
        assert!(val.get("in").is_some(), "missing key: in");
        assert!(val.get("out").is_some(), "missing key: out");
    } else {
        panic!("expected a record, got: {result:?}");
    }
    Ok(())
}

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_port_set_invalid_err() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?
        .eval("midi port out \"nonexistent port xyz\"");

    assert!(result.is_err(), "expected an error for unknown port");
    Ok(())
}

// ── SP-9-5 load .mid ─────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_load_mid_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?
        .eval("midi load fixtures/test.mid")?;
    Ok(())
}

// ── SP-9-6 load .mudl ────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_load_mudl_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?
        .eval("midi load fixtures/test.mudl")?;
    Ok(())
}

// ── SP-9-8 stop ──────────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_stop_no_play_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?
        .eval("midi stop")?;
    Ok(())
}

// ── SP-9-11 send ─────────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_send_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?
        .eval("midi send note-on 1 60 100")?;
    Ok(())
}

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_send_invalid_err() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?
        .eval("midi send garbage");

    assert!(result.is_err(), "expected an error for invalid send args");
    Ok(())
}

// ── SP-9-14 save .mudl ───────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_save_mudl_ok() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join("nu-plugin-test-out.mudl");
    plugin_test(make_plugin()?)?
        .eval(&format!("midi load fixtures/test.mid; midi save {}", out.display()))?;
    assert!(out.exists(), "output file not written");
    assert!(out.metadata()?.len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
    Ok(())
}

// ── SP-9-15 save .mid ────────────────────────────────────────────────────────

#[ignore = "requires live Conductor — run manually on a dev machine"]
#[test]
fn test_nu_midi_save_mid_ok() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join("nu-plugin-test-out.mid");
    plugin_test(make_plugin()?)?
        .eval(&format!("midi load fixtures/test.mid; midi save {}", out.display()))?;
    assert!(out.exists(), "output file not written");
    assert!(out.metadata()?.len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
    Ok(())
}