//! SP-9-9 and SP-9-10 — nu pipeline integration tests
//! Requires nu with midi and live_audio plugins registered.

use mush_core::conductor::Conductor;
use mush_core::zmq_client::ZmqClient;
use nu_plugin_midi::MidiPlugin;
use nu_plugin_test_support::PluginTest;
use nu_protocol::{Span, Value};

use assert_cmd::Command;

// ── helper ────────────────────────────────────────────────────────────────────
fn make_plugin() -> Result<MidiPlugin, Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    let rt_handle = rt.handle().clone();

    let (conductor, midi_queue, audio_tx, midi_tx, ctx, client, keep_alive) =
        rt_handle.block_on(async {
            let (mut conductor, midi_queue, _transport_tx, audio_tx, midi_tx) = Conductor::new(
                mush_core::addrs::CMD_INPROC,
                mush_core::addrs::PUB_INPROC,
                44_100,
            )?;
            let ctx = conductor.context().clone();
            let keep_alive = conductor.subscribe();
            let client = ZmqClient::connect(
                &ctx,
                mush_core::addrs::CMD_INPROC,
                mush_core::addrs::PUB_INPROC,
            )?;
            Ok::<_, anyhow::Error>((
                conductor, midi_queue, audio_tx, midi_tx, ctx, client, keep_alive,
            ))
        })?;
    rt_handle.spawn(async move { conductor.run().await });

    // Forget the runtime and keep-alives so they live for the test duration.
    std::mem::forget((midi_queue, audio_tx, midi_tx, keep_alive));
    std::mem::forget(rt);

    Ok(MidiPlugin::new(client, ctx, rt_handle))
}

fn repo_root() -> std::path::PathBuf {
    // CARGO_MANIFEST_DIR is testing/ — go up one level to the workspace root.
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn plugin_test(plugin: MidiPlugin) -> Result<PluginTest, Box<dyn std::error::Error>> {
    Ok(PluginTest::new("nu_plugin_midi", plugin.into())?)
}

// ── SP-9-2 midi ports (nu) ────────────────────────────────────────────────────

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

#[test]
fn test_nu_midi_port_set_invalid_err() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?.eval("midi port out \"nonexistent port xyz\"");

    assert!(result.is_err(), "expected an error for unknown port");
    Ok(())
}
#[test]
fn test_nu_midi_ports_returns_list() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = plugin_test(make_plugin()?)?;
    let result = pt.eval("midi ports")?.into_value(Span::test_data())?;
    assert!(
        matches!(result, Value::List { .. }),
        "expected a list, got: {result:?}"
    );
    Ok(())
}

#[test]
fn test_nu_midi_ports_records_have_expected_columns() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = plugin_test(make_plugin()?)?;
    let result = pt.eval("midi ports")?.into_value(Span::test_data())?;
    if let Value::List { vals, .. } = result {
        for row in vals {
            if let Value::Record { val, .. } = row {
                assert!(val.get("direction").is_some(), "missing column: direction");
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

// ── SP-9-4 midi port set ──────────────────────────────────────────────────────a

#[cfg(target_os = "linux")]
const VIRTUAL_PORT: &str = "Virtual Raw MIDI 1-0:VirMIDI 1-0 20:0";

#[test]
#[cfg(target_os = "linux")]
fn test_nu_midi_port_set_out_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = plugin_test(make_plugin()?)?;
    pt.eval(&format!("midi port out '{VIRTUAL_PORT}'"))?;
    let result = pt.eval("midi port")?.into_value(Span::test_data())?;
    if let Value::Record { val, .. } = result {
        let out = val.get("out").and_then(|v| v.as_str().ok()).unwrap_or("");
        assert_eq!(out, VIRTUAL_PORT, "port out not persisted");
    } else {
        panic!("expected a record from midi port get");
    }
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn test_nu_midi_port_set_in_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut pt = plugin_test(make_plugin()?)?;
    pt.eval(&format!("midi port in '{VIRTUAL_PORT}'"))?;
    let result = pt.eval("midi port")?.into_value(Span::test_data())?;
    if let Value::Record { val, .. } = result {
        let in_port = val.get("in").and_then(|v| v.as_str().ok()).unwrap_or("");
        assert_eq!(in_port, VIRTUAL_PORT, "port in not persisted");
    } else {
        panic!("expected a record from midi port get");
    }
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn test_nu_midi_port_set_invalid_does_not_clear_port() -> Result<(), Box<dyn std::error::Error>> {
    // Set a valid port first, then attempt an invalid set and confirm the
    // valid port is retained (regression for #79).
    let mut pt = plugin_test(make_plugin()?)?;
    pt.eval(&format!("midi port out '{VIRTUAL_PORT}'"))?;
    let _ = pt.eval("midi port out 'nonexistent port xyz'");
    let result = pt.eval("midi port")?.into_value(Span::test_data())?;
    if let Value::Record { val, .. } = result {
        let out = val.get("out").and_then(|v| v.as_str().ok()).unwrap_or("");
        assert_eq!(out, VIRTUAL_PORT, "valid port was cleared by failed set");
    } else {
        panic!("expected a record from midi port get");
    }
    Ok(())
}

// ── SP-9-5 load .mid ─────────────────────────────────────────────────────────

#[test]
fn test_nu_midi_load_mid_ok() -> Result<(), Box<dyn std::error::Error>> {
    let path = repo_root().join("testing/fixtures/test.mid");
    plugin_test(make_plugin()?)?.eval(&format!("midi load '{}'", path.display()))?;
    Ok(())
}

// ── SP-9-6 load .mudl ────────────────────────────────────────────────────────

#[test]
fn test_nu_midi_load_mudl_ok() -> Result<(), Box<dyn std::error::Error>> {
    let path = repo_root().join("testing/fixtures/test.mudl");
    plugin_test(make_plugin()?)?.eval(&format!("midi load '{}'", path.display()))?;
    Ok(())
}

// ── SP-9-7 load → play → stop ─────────────────────────────────────────────────

#[test]
fn test_nu_midi_play_ok() -> Result<(), Box<dyn std::error::Error>> {
    let path = repo_root().join("testing/fixtures/test.mid");
    let mut pt = plugin_test(make_plugin()?)?;
    pt.eval(&format!("midi load '{}'", path.display()))?;
    pt.eval("midi play")?;
    pt.eval("midi stop")?;
    Ok(())
}

// ── SP-9-8 stop ──────────────────────────────────────────────────────────────

#[test]
fn test_nu_midi_stop_no_play_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?.eval("midi stop")?;
    Ok(())
}

// ── SP-9-9 open | midi play ───────────────────────────────────────────────────

#[test]
fn test_nu_pipeline_open_midi_play() {
    Command::new("nu")
        .args(["-c", "open testing/fixtures/test.mudl | midi play"])
        .current_dir(repo_root())
        .assert()
        .success();
}

// ── SP-9-10 structured list | midi play ──────────────────────────────────────

#[test]
fn test_nu_pipeline_list_midi_play() {
    // Constructs a minimal valid note record inline and pipes it to midi play.
    // This exercises the List<Record> input path without requiring a file.
    Command::new("nu")
        .args([
            "-c",
            "[[note velocity duration beat channel vel]; [60 100 480.0 0.0 0 100] [64 100 480.0 1.0 0 100]] | midi play",
        ])
        .current_dir(repo_root())
        .assert()
        .success();
}

// ── SP-9-11 send ─────────────────────────────────────────────────────────────

#[test]
fn test_nu_midi_send_ok() -> Result<(), Box<dyn std::error::Error>> {
    plugin_test(make_plugin()?)?.eval("midi send NoteOn C4 mf")?;
    Ok(())
}

#[test]
fn test_nu_midi_send_invalid_err() -> Result<(), Box<dyn std::error::Error>> {
    let result = plugin_test(make_plugin()?)?.eval("midi send garbage");

    assert!(result.is_err(), "expected an error for invalid send args");
    Ok(())
}

// --- SP-9-12 -----------------------------------------------------------------

#[cfg(target_os = "linux")]
const VIRTUAL_IN_PORT: &str = "Virtual Raw MIDI 1-0:VirMIDI 1-0 20:0";

/// C major scale notes C4–C5.
#[cfg(target_os = "linux")]
const SCALE_NOTES: &[u8] = &[60, 62, 64, 65, 67, 69, 71, 72];
#[cfg(target_os = "linux")]
const SCALE_VEL: u8 = 100;

#[test]
#[ignore = "needs ALSA sequencer; no snd-seq on CI runners. TODO(#160): mock backend"]
#[cfg(target_os = "linux")]
fn test_nu_midi_record_scale() -> Result<(), Box<dyn std::error::Error>> {
    use kdl::KdlDocument;
    use midir::MidiOutput;
    use std::str::FromStr;
    use std::time::Duration;

    let mut pt = plugin_test(make_plugin()?)?;

    // 1. Set the input port for recording.
    pt.eval(&format!("midi port in '{VIRTUAL_IN_PORT}'"))?;

    // 2. Start recording (no path → default timestamped filename in cwd).
    pt.eval("midi record")?;

    // Give the conductor time to open the input port.
    std::thread::sleep(Duration::from_millis(50));

    // 3. Open a midir output to the loopback port and send the C scale.
    let midi_out = MidiOutput::new("mush-test-out")?;
    let ports = midi_out.ports();
    let port = ports
        .iter()
        .find(|p| midi_out.port_name(p).as_deref() == Ok(VIRTUAL_IN_PORT))
        .ok_or("VirMIDI output port not found — is snd-virmidi loaded?")?;

    let mut conn = midi_out.connect(port, "mush-test-out")?;

    for &note in SCALE_NOTES {
        conn.send(&[0x90, note, SCALE_VEL])?; // NoteOn
        std::thread::sleep(Duration::from_millis(20));
        conn.send(&[0x80, note, 0])?; // NoteOff
        std::thread::sleep(Duration::from_millis(20));
    }

    // Close the output before stopping — ensures all bytes are flushed.
    //drop(conn);
    std::thread::sleep(Duration::from_millis(50));

    // 4. Stop recording.
    // pt.eval("midi stop")?;

    // After pt.eval("midi record")?;
    eprintln!("DEBUG: record started");
    std::thread::sleep(Duration::from_millis(50));

    // After conn is opened
    eprintln!("DEBUG: midir output connected to {VIRTUAL_IN_PORT}");

    // After each note pair
    for &note in SCALE_NOTES {
        conn.send(&[0x90, note, SCALE_VEL])?;
        eprintln!("DEBUG: sent NoteOn {note}");
        std::thread::sleep(Duration::from_millis(20));
        conn.send(&[0x80, note, 0])?;
        eprintln!("DEBUG: sent NoteOff {note}");
        std::thread::sleep(Duration::from_millis(20));
    }

    drop(conn);
    eprintln!("DEBUG: conn dropped");
    std::thread::sleep(Duration::from_millis(50));

    pt.eval("midi stop")?;
    eprintln!("DEBUG: stop returned");

    std::thread::sleep(Duration::from_millis(100));

    // 5. Find the output file.
    let mudl_path = std::fs::read_dir(".")?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("mush-record-") && n.ends_with(".mudl"))
                .unwrap_or(false)
        })
        .ok_or("no mush-record-*.mudl file found in cwd")?;

    // 6. Parse the KDL and assert events — ignoring timestamps.
    let raw = std::fs::read_to_string(&mudl_path)?;
    let doc = KdlDocument::from_str(&raw)?;

    let track = doc
        .get("midi")
        .and_then(|n| n.children())
        .and_then(|d| d.get("track"))
        .and_then(|n| n.children())
        .ok_or("malformed mudl: missing midi > track")?;

    // Collect (node-name, key, vel) for note-on and note-off nodes only.
    let actual: Vec<(&str, i128, i128)> = track
        .nodes()
        .iter()
        .filter(|n| matches!(n.name().value(), "note-on" | "note-off"))
        .map(|n| {
            let name = n.name().value();
            let key = n.get("key").and_then(|v| v.as_integer()).unwrap_or(-1);
            let vel = n.get("vel").and_then(|v| v.as_integer()).unwrap_or(-1);
            (name, key, vel)
        })
        .collect();

    let mut expected: Vec<(&str, i128, i128)> = Vec::new();
    for &note in SCALE_NOTES {
        expected.push(("note-on", note as i128, SCALE_VEL as i128));
        expected.push(("note-off", note as i128, 0));
    }

    assert_eq!(
        actual, expected,
        "recorded MIDI events do not match sent scale"
    );

    // 7. Clean up.
    std::fs::remove_file(&mudl_path)?;

    Ok(())
}

// ── SP-9-14 save .mudl ───────────────────────────────────────────────────────

#[test]
fn test_nu_midi_save_mudl_ok() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join("nu-plugin-test-out.mudl");
    plugin_test(make_plugin()?)?.eval(&format!(
        "midi load fixtures/test.mid; midi save {}",
        out.display()
    ))?;
    assert!(out.exists(), "output file not written");
    assert!(out.metadata()?.len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
    Ok(())
}

// ── SP-9-15 save .mid ────────────────────────────────────────────────────────

#[test]
fn test_nu_midi_save_mid_ok() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join("nu-plugin-test-out.mid");
    plugin_test(make_plugin()?)?.eval(&format!(
        "midi load fixtures/test.mid; midi save {}",
        out.display()
    ))?;
    assert!(out.exists(), "output file not written");
    assert!(out.metadata()?.len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
    Ok(())
}
