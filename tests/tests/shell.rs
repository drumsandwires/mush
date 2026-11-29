use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str as pstr;
use std::path::Path;

// ── helpers ──────────────────────────────────────────────────────────────────

fn mish() -> Command {
    Command::new("../target/debug/mish")
}

fn mash() -> Command {
    Command::new("../target/debug/mash")
}

fn mush() -> Command {
    Command::new("../target/debug/mush")
}

fn fixture(name: &str) -> String {
    Path::new("fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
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

// ── SP-9-14 save song.mudl ────────────────────────────────────────────────────

#[test]
fn test_mi_save_mudl_ok() {
    let out = std::env::temp_dir().join("mish-test-out.mudl");
    mish()
        .write_stdin(format!(
            "load {}\nsave {}\nquit\n",
            fixture("test.mid"),
            out.display()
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
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi save {}\nquit\n",
            fixture("test.mid"),
            out.display()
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
    mish()
        .write_stdin(format!(
            "load {}\nsave {}\nquit\n",
            fixture("test.mid"),
            out.display()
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
    mush()
        .write_stdin(format!(
            "midi load {}\nmidi save {}\nquit\n",
            fixture("test.mid"),
            out.display()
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

#[test]
fn test_mash_banner() {
    trycmd::TestCases::new().case("cmd/mash-banner.toml");
}

#[test]
fn test_mish_banner() {
    trycmd::TestCases::new().case("cmd/mish-banner.toml");
}

#[test]
fn test_mush_banner() {
    trycmd::TestCases::new().case("cmd/mush-banner.toml");
}

#[test]
fn test_mash_cmd_devices() {
    assert_cmd::Command::new("../target/debug/mash")
        .write_stdin("devices\nquit\n")
        .assert()
        .success()
        .stderr(pstr::contains("ALSA lib"))
        .stdout(pstr::contains("Host:"))
        .stdout(pstr::contains("Bye!"));
}
