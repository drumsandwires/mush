use mush_core::conductor::Conductor;
use mush_core::zmq_client::ZmqClient;
use nu_plugin_live_audio::AudioPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::{Span, Value};

fn make_audio_plugin() -> Result<AudioPlugin, Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    let rt_handle = rt.handle().clone();

    let (conductor, midi_queue, audio_tx, midi_tx, ctx, sub_handle) =
        rt_handle.block_on(async {
            let (mut conductor, midi_queue, _transport_tx, audio_tx, midi_tx) = Conductor::new(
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
    std::mem::forget((midi_queue, audio_tx, midi_tx));

    let handle = rt_handle.clone();
    std::mem::forget(rt);

    Ok(AudioPlugin::new(client, sub_handle, handle))
}

fn audio_plugin_test(plugin: AudioPlugin) -> Result<PluginTest, Box<dyn std::error::Error>> {
    Ok(PluginTest::new("nu_plugin_live_audio", plugin.into())?)
}

// ── SP-9-16 audio hosts ───────────────────────────────────────────────────────

#[test]
fn test_nu_audio_hosts_returns_list() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio hosts")?
        .into_value(Span::test_data())?;
    assert!(
        matches!(result, Value::List { .. }),
        "expected a list, got: {result:?}"
    );
    Ok(())
}

#[test]
fn test_nu_audio_hosts_non_empty() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio hosts")?
        .into_value(Span::test_data())?;
    if let Value::List { vals, .. } = result {
        assert!(!vals.is_empty(), "expected at least one audio host");
    } else {
        panic!("expected a list");
    }
    Ok(())
}

// ── SP-9-17 audio host get ────────────────────────────────────────────────────

#[test]
fn test_nu_audio_host_get_returns_record() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio host")?
        .into_value(Span::test_data())?;
    if let Value::Record { val, .. } = result {
        assert!(val.get("host").is_some(), "missing key: host");
    } else {
        panic!("expected a record, got: {result:?}");
    }
    Ok(())
}

// ── SP-9-18 audio host set ────────────────────────────────────────────────────
#[test]
fn test_nu_audio_host_set_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = audio_plugin_test(make_audio_plugin()?)?;
    let result = pt.eval("audio host")?.into_value(Span::test_data())?;
    let host_name = if let Value::Record { val, .. } = result {
        val.get("host")
            .and_then(|v| v.as_str().ok())
            .unwrap_or_default()
            .to_string()
    } else {
        panic!("expected a record from audio host get");
    };

    // If no host is configured yet, use the first available host instead.
    let host_name = if host_name.is_empty() {
        let hosts = pt.eval("audio hosts")?.into_value(Span::test_data())?;
        if let Value::List { vals, .. } = hosts {
            vals.into_iter()
                .next()
                .and_then(|v| v.as_str().ok().map(|s| s.to_string()))
                .unwrap_or_default()
        } else {
            String::new()
        }
    } else {
        host_name
    };

    if host_name.is_empty() {
        // No hosts available in this environment — skip.
        return Ok(());
    }

    pt.eval(&format!("audio host '{host_name}'"))?;
    Ok(())
}

#[test]
fn test_nu_audio_host_set_invalid_err() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?.eval("audio host 'nonexistent host xyz'");
    assert!(result.is_err(), "expected an error for unknown host");
    Ok(())
}

// ── SP-9-19 audio devices ─────────────────────────────────────────────────────

#[test]
fn test_nu_audio_devices_returns_list() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio devices")?
        .into_value(Span::test_data())?;
    assert!(
        matches!(result, Value::List { .. }),
        "expected a list, got: {result:?}"
    );
    Ok(())
}

#[test]
fn test_nu_audio_devices_records_have_expected_columns() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio devices")?
        .into_value(Span::test_data())?;
    if let Value::List { vals, .. } = result {
        for row in vals {
            if let Value::Record { val, .. } = row {
                assert!(val.get("host").is_some(), "missing column: host");
                assert!(val.get("devices").is_some(), "missing column: devices");
            } else {
                panic!("expected record rows, got: {row:?}");
            }
        }
    } else {
        panic!("expected a list");
    }
    Ok(())
}

// ── SP-9-20 audio device get ──────────────────────────────────────────────────

#[test]
fn test_nu_audio_device_get_returns_record() -> Result<(), Box<dyn std::error::Error>> {
    let result = audio_plugin_test(make_audio_plugin()?)?
        .eval("audio device")?
        .into_value(Span::test_data())?;
    if let Value::Record { val, .. } = result {
        assert!(val.get("device").is_some(), "missing key: device");
    } else {
        panic!("expected a record, got: {result:?}");
    }
    Ok(())
}
