use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str as pstr;
use std::path::Path;

const MASH_PATH: &str = "../target/release/mash";
const MISH_PATH: &str = "../target/release/mish";
const MUSH_PATH: &str = "../target/release/mush";

// ── helpers ──────────────────────────────────────────────────────────────────

fn mish() -> Command {
    Command::new(MISH_PATH)
}

fn mash() -> Command {
    Command::new(MASH_PATH)
}

fn mush() -> Command {
    Command::new(MUSH_PATH)
}

fn fixture(name: &str) -> String {
    // Forward slash on purpose: this is typed into the shell, which
    // treats `\` as an escape. Windows accepts `/` in file paths.
    format!("fixtures/{name}")
}

// ── SP-9-1 version ───────────────────────────────────────────────────────────

#[test]
fn test_mi_version() {
    mish()
        .write_stdin("version\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_match(r"\d+\.\d+\.\d+").unwrap());
}

#[test]
fn test_ma_version() {
    mash()
        .write_stdin("version\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_match(r"\d+\.\d+\.\d+").unwrap());
}

#[test]
fn test_mu_version() {
    mush()
        .write_stdin("version\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_match(r"\d+\.\d+\.\d+").unwrap());
}

// ── SP-9-2 ports ─────────────────────────────────────────────────────────────

#[test]
fn test_mi_ports_ok() {
    mish().write_stdin("ports\nquit\n").assert().success();
}

#[test]
fn test_mu_ports_ok() {
    mush().write_stdin("midi ports\nquit\n").assert().success();
}

// ── SP-9-3 port get ───────────────────────────────────────────────────────────

#[test]
fn test_mi_port_get_ok() {
    mish()
        .write_stdin("port\nquit\n")
        .assert()
        .success()
        .stdout(pstr::contains("in:"))
        .stdout(pstr::contains("out:"));
}

#[test]
fn test_mu_port_get_ok() {
    mush()
        .write_stdin("midi port\nquit\n")
        .assert()
        .success()
        .stdout(pstr::contains("in:"))
        .stdout(pstr::contains("out:"));
}

// ── SP-9-4 port set ───────────────────────────────────────────────────────────

#[test]
fn test_mi_port_set_invalid_err() {
    mish()
        .write_stdin("port out \"nonexistent port xyz\"\nport\nquit\n")
        .assert()
        .success()
        .stdout(pstr::contains("no port matching"));
}

#[test]
fn test_mu_port_set_invalid_err() {
    mush()
        .write_stdin("midi port out \"nonexistent port xyz\"\nmidi port\nquit\n")
        .assert()
        .success()
        .stdout(pstr::contains("no port matching"));
}

// ── SP-9-5 load song.mid ──────────────────────────────────────────────────────

#[test]
fn test_mi_load_mid_ok() {
    mish()
        .write_stdin(format!("load {}\nquit\n", fixture("test.mid")))
        .assert()
        .success()
        .stdout(pstr::contains("✓ loaded"));
}

#[test]
fn test_mu_load_mid_ok() {
    mush()
        .write_stdin(format!("midi load {}\nquit\n", fixture("test.mid")))
        .assert()
        .success()
        .stdout(pstr::contains("✓ loaded"));
}

// ── SP-9-6 load song.mudl ─────────────────────────────────────────────────────

#[test]
fn test_mi_load_mudl_ok() {
    mish()
        .write_stdin(format!("load {}\nquit\n", fixture("test.mudl")))
        .assert()
        .success()
        .stdout(pstr::contains("✓ loaded"));
}

#[test]
fn test_mu_load_mudl_ok() {
    mush()
        .write_stdin(format!("midi load {}\nquit\n", fixture("test.mudl")))
        .assert()
        .success()
        .stdout(pstr::contains("✓ loaded"));
}

// ── SP-9-7 play ───────────────────────────────────────────────────────────────
// Audible verification is manual (SP-9-7 Tier S).
// Piped stdin races the transport — marker assertions are not reliable
// here. Assert exit 0 and no panic only.

#[test]
fn test_mi_play_ok() {
    mish()
        .write_stdin(format!("load {}\nplay\nstop\nquit\n", fixture("test.mid")))
        .assert()
        .success();
}

#[test]
fn test_mu_play_ok() {
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi play\nmidi stop\nquit\n",
            fixture("test.mid")
        ))
        .assert()
        .success();
}

// ── SP-9-8 stop ───────────────────────────────────────────────────────────────

#[test]
fn test_mi_stop_no_play_ok() {
    mish().write_stdin("stop\nquit\n").assert().success();
}

#[test]
fn test_mu_stop_no_play_ok() {
    mush().write_stdin("midi stop\nquit\n").assert().success();
}

#[test]
fn test_mi_stop_after_play_ok() {
    mish()
        .write_stdin(format!("load {}\nplay\nstop\nquit\n", fixture("test.mid")))
        .assert()
        .success();
}

#[test]
fn test_mu_stop_after_play_ok() {
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi play\nmidi stop\nquit\n",
            fixture("test.mid")
        ))
        .assert()
        .success();
}

// ── SP-9-11 send ─────────────────────────────────────────────────────────────

#[test]
fn test_mi_send_ok() {
    mish()
        .write_stdin("send note-on 1 60 100\nquit\n")
        .assert()
        .success();
}

#[test]
fn test_mu_send_ok() {
    mush()
        .write_stdin("midi send note-on 1 60 100\nquit\n")
        .assert()
        .success();
}

#[test]
fn test_mi_send_hex_ok() {
    mish()
        .write_stdin("send 0x90 0x3C 0x64\nquit\n")
        .assert()
        .success();
}

#[test]
fn test_mu_send_hex_ok() {
    mush()
        .write_stdin("midi send 0x90 0x3C 0x64\nquit\n")
        .assert()
        .success();
}

#[test]
fn test_mi_send_invalid_err() {
    mish()
        .write_stdin("send garbage\nquit\n")
        .assert()
        .success()
        .stdout(
            pstr::contains("error")
                .or(pstr::contains("invalid"))
                .or(pstr::contains("✗")),
        );
}

#[test]
fn test_mu_send_invalid_err() {
    mush()
        .write_stdin("midi send garbage\nquit\n")
        .assert()
        .success()
        .stdout(
            pstr::contains("error")
                .or(pstr::contains("invalid"))
                .or(pstr::contains("✗")),
        );
}

// ── SP-9-12 monitor ───────────────────────────────────────────────────────────
// TODO: monitor launches a raw-mode TUI that reads keypresses from the TTY,
// not from stdin. write_stdin() cannot drive it. Proper testing requires a
// PTY harness such as expectrl. Tracked in #117.
// Plugin-side also blocked by #116.
#[cfg(target_os = "linux")]
const VIRMIDI_IN: &str = "Virtual Raw MIDI 1-0:VirMIDI 1-0 20:0";
#[cfg(target_os = "linux")]
const VIRMIDI_OUT: &str = "Virtual Raw MIDI 1-1:VirMIDI 1-1 21:0";

#[test]
#[ignore = "requires interactive TTY for ALSA sequencer client lifecycle — test manually via mish"]
#[cfg(target_os = "linux")]
fn test_mi_record_scale() -> Result<(), Box<dyn std::error::Error>> {
    use midir::MidiOutput;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;

    let out_dir = std::env::temp_dir();
    let out_path = out_dir.join("mish-test-record.mudl");
    let _ = std::fs::remove_file(&out_path);

    // Wire VirMIDI 1-1 OUT -> VirMIDI 1-0 IN
    Command::new("aconnect").args(["21:0", "20:0"]).status()?;

    let mut child = Command::new(MISH_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().unwrap();

    writeln!(stdin, "port in \"{VIRMIDI_IN}\"")?;
    writeln!(stdin, "record -p {}", &out_path.display())?;
    stdin.flush()?;

    thread::sleep(Duration::from_millis(500));

    let midi_thread = thread::spawn(|| -> Result<(), String> {
        let midi_out = MidiOutput::new("mush-test-out").map_err(|e| e.to_string())?;
        let ports = midi_out.ports();
        let port = ports
            .iter()
            .find(|p| midi_out.port_name(p).as_deref() == Ok(VIRMIDI_OUT))
            .ok_or("VirMIDI 1-1 output port not found".to_string())?;
        let mut conn = midi_out
            .connect(port, "mush-test-out")
            .map_err(|e| e.to_string())?;
        for &note in &[60u8, 62, 64, 65, 67, 69, 71, 72] {
            conn.send(&[0x90, note, 100]).map_err(|e| e.to_string())?;
            thread::sleep(Duration::from_millis(20));
            conn.send(&[0x80, note, 0]).map_err(|e| e.to_string())?;
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    });

    midi_thread
        .join()
        .expect("midi thread panicked")
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

    thread::sleep(Duration::from_millis(200));

    writeln!(stdin, "stop")?;
    writeln!(stdin, "quit")?;
    stdin.flush()?;

    let output = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);

    // Teardown
    let _ = Command::new("aconnect")
        .args(["-d", "21:0", "20:0"])
        .status();

    assert!(output.status.success(), "mish exited with failure");
    assert!(
        stdout.contains("16 events saved"),
        "expected record confirmation in stdout: {stdout}"
    );

    let out_fname = format!("{}", out_path.display());
    assert!(
        std::path::Path::new(&out_path).exists(),
        "Output file does not exist: {out_fname}"
    );

    std::fs::remove_file(out_path)?;
    Ok(())
}

#[test]
#[ignore = "requires interactive TTY for ALSA sequencer client lifecycle — test manually via mish"]
#[cfg(target_os = "linux")]
fn test_mu_record_scale() -> Result<(), Box<dyn std::error::Error>> {
    use midir::MidiOutput;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;

    let out_path = "/tmp/mush-test-record.mudl";
    let _ = std::fs::remove_file(out_path);

    // Wire VirMIDI 1-1 OUT -> VirMIDI 1-0 IN
    Command::new("aconnect").args(["21:0", "20:0"]).status()?;

    let mut child = Command::new(MUSH_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().unwrap();

    writeln!(stdin, "midi port in \"{VIRMIDI_IN}\"")?;
    writeln!(stdin, "midi record -p {out_path}")?;
    stdin.flush()?;

    thread::sleep(Duration::from_millis(500));

    let midi_thread = thread::spawn(|| -> Result<(), String> {
        let midi_out = MidiOutput::new("mush-test-out").map_err(|e| e.to_string())?;
        let ports = midi_out.ports();
        let port = ports
            .iter()
            .find(|p| midi_out.port_name(p).as_deref() == Ok(VIRMIDI_OUT))
            .ok_or("VirMIDI 1-1 output port not found".to_string())?;
        let mut conn = midi_out
            .connect(port, "mush-test-out")
            .map_err(|e| e.to_string())?;
        for &note in &[60u8, 62, 64, 65, 67, 69, 71, 72] {
            conn.send(&[0x90, note, 100]).map_err(|e| e.to_string())?;
            thread::sleep(Duration::from_millis(20));
            conn.send(&[0x80, note, 0]).map_err(|e| e.to_string())?;
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    });

    midi_thread
        .join()
        .expect("midi thread panicked")
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

    thread::sleep(Duration::from_millis(200));

    writeln!(stdin, "midi stop")?;
    writeln!(stdin, "quit")?;
    stdin.flush()?;

    let output = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);

    // Teardown
    let _ = Command::new("aconnect")
        .args(["-d", "21:0", "20:0"])
        .status();

    assert!(output.status.success(), "mush exited with failure");
    assert!(
        stdout.contains("16 events saved"),
        "expected record confirmation in stdout: {stdout}"
    );
    assert!(
        std::path::Path::new(out_path).exists(),
        "expected output file at {out_path}"
    );

    std::fs::remove_file(out_path)?;
    Ok(())
}

// ── SP-9-14 save song.mudl ────────────────────────────────────────────────────

/// The shell treats `\` as an escape, so type paths with `/`.
fn shell_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn test_mi_save_mudl_ok() {
    let out = std::env::temp_dir().join("mish-test-out.mudl");
    let _ = std::fs::remove_file(&out);
    mish()
        .write_stdin(format!(
            "load {}\nsave \"{}\"\nquit\n",
            fixture("test.mid"),
            shell_path(&out),
        ))
        .assert()
        .success()
        .stdout(pstr::contains("✓ saved"));
    assert!(out.exists(), "output file not written");
    assert!(out.metadata().unwrap().len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
}

#[test]
fn test_mu_save_mudl_ok() {
    let out = std::env::temp_dir().join("mush-test-out.mudl");
    let _ = std::fs::remove_file(&out);
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi save \"{}\"\nquit\n",
            fixture("test.mid"),
            shell_path(&out),
        ))
        .assert()
        .success()
        .stdout(pstr::contains("✓ saved"));
    assert!(out.exists(), "output file not written");
    assert!(out.metadata().unwrap().len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
}

// ── SP-9-15 save song.mid ─────────────────────────────────────────────────────

#[test]
fn test_mi_save_mid_ok() {
    let out = std::env::temp_dir().join("mish-test-out.mid");
    // Remove any leftover, so an old file can't make the test pass.
    let _ = std::fs::remove_file(&out);
    mish()
        .write_stdin(format!(
            "load {}\nsave \"{}\"\nquit\n",
            fixture("test.mid"),
            shell_path(&out),
        ))
        .assert()
        .success()
        .stdout(pstr::contains("✓ saved"));
    assert!(out.exists(), "output file not written");
    assert!(out.metadata().unwrap().len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
}

#[test]
fn test_mu_save_mid_ok() {
    let out = std::env::temp_dir().join("mush-test-out.mid");
    let _ = std::fs::remove_file(&out);
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi save \"{}\"\nquit\n",
            fixture("test.mid"),
            shell_path(&out),
        ))
        .assert()
        .success()
        .stdout(pstr::contains("✓ saved"));
    assert!(out.exists(), "output file not written");
    assert!(out.metadata().unwrap().len() > 0, "output file is empty");
    let _ = std::fs::remove_file(&out);
}

// ── SP-9-16 audio hosts ───────────────────────────────────────────────────────

#[test]
fn test_ma_hosts_ok() {
    mash()
        .write_stdin("hosts\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_empty().not());
}

#[test]
fn test_mu_hosts_ok() {
    mush()
        .write_stdin("audio hosts\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_empty().not());
}

// ── SP-9-17 audio host get ────────────────────────────────────────────────────

#[test]
fn test_ma_host_get_ok() {
    mash().write_stdin("host\nquit\n").assert().success();
}

#[test]
fn test_mu_host_get_ok() {
    mush().write_stdin("audio host\nquit\n").assert().success();
}

// ── SP-9-18 audio host set ────────────────────────────────────────────────────

#[test]
fn test_ma_host_set_ok() {
    mash()
        .write_stdin("host default\nhost\nquit\n")
        .assert()
        .success();
}

#[test]
fn test_mu_host_set_ok() {
    mush()
        .write_stdin("audio host default\naudio host\nquit\n")
        .assert()
        .success();
}

// ── SP-9-19 audio devices ─────────────────────────────────────────────────────

#[test]
fn test_ma_devices_ok() {
    mash()
        .write_stdin("devices\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_empty().not());
}

#[test]
fn test_mu_devices_ok() {
    mush()
        .write_stdin("audio devices\nquit\n")
        .assert()
        .success()
        .stdout(pstr::is_empty().not());
}

// ── SP-9-20 audio device get ──────────────────────────────────────────────────

#[test]
fn test_ma_device_get_ok() {
    mash().write_stdin("device\nquit\n").assert().success();
}

#[test]
fn test_mu_device_get_ok() {
    mush()
        .write_stdin("audio device\nquit\n")
        .assert()
        .success();
}

// ── existing trycmd banner tests ──────────────────────────────────────────────

/// Path to a release binary, with `.exe` on Windows.
fn release_bin(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!(
        "../target/release/{name}{}",
        std::env::consts::EXE_SUFFIX
    ))
}

#[test]
fn test_mash_banner() {
    trycmd::TestCases::new()
        .register_bin("mash", release_bin("mash"))
        .case("cmd/mash-banner.toml");
}

#[test]
fn test_mish_banner() {
    trycmd::TestCases::new()
        .register_bin("mish", release_bin("mish"))
        .case("cmd/mish-banner.toml");
}

#[test]
fn test_mush_banner() {
    trycmd::TestCases::new()
        .register_bin("mush", release_bin("mush"))
        .case("cmd/mush-banner.toml");
}

#[test]
fn test_mash_cmd_devices() {
    assert_cmd::Command::new(MASH_PATH)
        .write_stdin("devices\nquit\n")
        .assert()
        .success()
        // .stderr(pstr::contains("ALSA lib"))
        .stdout(pstr::contains("Host:"))
        .stdout(pstr::contains("Bye!"));
}
