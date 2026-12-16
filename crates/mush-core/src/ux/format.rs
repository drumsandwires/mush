use crate::{
    audio::display::list_hosts_and_devices,
    midi::display::list_enumerated_devices,
    transport::update::{
        AudioUpdate, EngineUpdate, FileUpdate, MidiUpdate, TransportUpdate, UxUpdate,
    },
};

/// Convert an [`EngineUpdate`] into a display string.
///
/// Returns `None` for updates that should be silently suppressed —
/// currently only high-frequency [`AudioUpdate::PlayheadMoved`] ticks.
///
/// All three shells (`mish`, `mash`, `mush`) delegate to this function.
/// Shell-specific formatting can be layered on top by the caller if needed
/// in future, but for v1.0 the output is identical across shells.
pub fn format_update(update: &EngineUpdate) -> Option<String> {
    match update {
        EngineUpdate::Transport(TransportUpdate::Started) => Some("▶ transport started".into()),
        EngineUpdate::Transport(TransportUpdate::Stopped) => Some("■ transport stopped".into()),
        EngineUpdate::Transport(TransportUpdate::Status(_)) => None,

        EngineUpdate::Audio(AudioUpdate::PlayheadMoved(_)) => None,
        EngineUpdate::Audio(AudioUpdate::DeviceList(s)) => Some(list_hosts_and_devices(s)),
        EngineUpdate::Audio(AudioUpdate::HostList(hosts)) => {
            if hosts.is_empty() {
                Some("audio hosts: none found".into())
            } else {
                let lines: Vec<String> = hosts
                    .iter()
                    .enumerate()
                    .map(|(i, h)| format!("{i}: {h}"))
                    .collect();
                Some(format!("audio hosts:\n{}", lines.join("\n")))
            }
        }
        EngineUpdate::Audio(AudioUpdate::ActiveHost(name)) => Some(match name {
            Some(n) => format!("audio host: {n}"),
            None => "audio host: (default)".into(),
        }),
        EngineUpdate::Audio(AudioUpdate::ActiveDevice(name)) => Some(match name {
            Some(n) => format!("audio device: {n}"),
            None => "audio device: (default)".into(),
        }),
        EngineUpdate::Audio(AudioUpdate::Error(e)) => Some(format!("✗ audio error: {e}")),

        EngineUpdate::Midi(MidiUpdate::PortList(s)) => list_enumerated_devices(s),
        EngineUpdate::Midi(MidiUpdate::EventDispatched { channel, note, vel }) => {
            Some(format!("▶ MIDI event — ch:{channel} note:{note} vel:{vel}"))
        }
        EngineUpdate::Midi(MidiUpdate::PortAssignments { input, output }) => {
            let in_str = input.as_deref().unwrap_or("(none selected)");
            let out_str = output.as_deref().unwrap_or("(none selected)");
            Some(format!("in:  {in_str}\nout: {out_str}"))
        }
        EngineUpdate::Midi(MidiUpdate::ActivePort(name)) => Some(match name {
            Some(n) => format!("MIDI output port: {n}"),
            None => "MIDI output port: (none selected)".into(),
        }),
        EngineUpdate::Midi(MidiUpdate::ActiveInputPort(name)) => Some(match name {
            Some(n) => format!("MIDI input port: {n}"),
            None => "MIDI input port: (none selected)".into(),
        }),
        EngineUpdate::Midi(MidiUpdate::RecordStarted) => Some("⏺ recording started".into()),
        EngineUpdate::Midi(MidiUpdate::RecordSaved(path, count)) => {
            Some(format!("✓ {count} events saved to {path}"))
        }
        EngineUpdate::Midi(MidiUpdate::RecordEmpty) => {
            Some("recording stopped — 0 events captured".into())
        }
        EngineUpdate::Midi(MidiUpdate::MessageReceived { data, timestamp }) => Some(format!(
            "MIDI rx [{timestamp}µs]: {}",
            data.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        )),
        EngineUpdate::Midi(MidiUpdate::ReceiveComplete(count)) => {
            Some(format!("receive complete — {count} messages captured"))
        }
        EngineUpdate::Midi(MidiUpdate::Error(e)) => Some(format!("✗ MIDI error: {e}")),

        EngineUpdate::File(FileUpdate::SaveAck(path)) => Some(format!("✓ saved {path}")),
        EngineUpdate::File(FileUpdate::LoadAck(path)) => Some(format!("✓ loaded {path}")),
        EngineUpdate::File(FileUpdate::Error(e)) => Some(format!("✗ file error: {e}")),

        EngineUpdate::Ux(UxUpdate::Subscribed) => None,
        EngineUpdate::Ux(UxUpdate::Unsubscribed) => None,
        EngineUpdate::Ux(UxUpdate::LiveViewStarted) => None,
        EngineUpdate::Ux(UxUpdate::LiveViewStopped) => None,
        EngineUpdate::Ux(UxUpdate::Error(e)) => Some(format!("✗ ux error: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{AudioUpdate, EngineUpdate, MidiUpdate};

    use crate::audio::types::{AudioDeviceInfo, AudioHostInfo, AudioSystemInfo};

    use crate::midi::types::{MidiPortDirection, MidiPortInfo};
    // ── AudioUpdate ───────────────────────────────────────────────────────────

    #[test]
    fn transport_started_formats() {
        let u = EngineUpdate::Transport(TransportUpdate::Started);
        assert_eq!(format_update(&u), Some("▶ transport started".into()));
    }

    #[test]
    fn transport_stopped_formats() {
        let u = EngineUpdate::Transport(TransportUpdate::Stopped);
        assert_eq!(format_update(&u), Some("■ transport stopped".into()));
    }

    #[test]
    fn playhead_suppressed() {
        let u = EngineUpdate::Audio(AudioUpdate::PlayheadMoved(1024));
        assert_eq!(format_update(&u), None);
    }

    #[test]
    fn device_list_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::DeviceList(AudioSystemInfo {
            hosts: vec![AudioHostInfo {
                name: "ALSA".into(),
                devices: vec![AudioDeviceInfo {
                    description: "hw:0".into(),
                    is_default_input: false,
                    is_default_output: false,
                    input_channels: None,
                    output_channels: None,
                    supported_rates: None,
                }],
            }],
        }));
        assert_eq!(format_update(&u), Some("Host: ALSA\n  • hw:0\n".into()));
    }

    #[test]
    fn host_list_empty() {
        let u = EngineUpdate::Audio(AudioUpdate::HostList(vec![]));
        assert_eq!(format_update(&u), Some("audio hosts: none found".into()));
    }

    #[test]
    fn host_list_single() {
        let u = EngineUpdate::Audio(AudioUpdate::HostList(vec!["ALSA".into()]));
        assert_eq!(format_update(&u), Some("audio hosts:\n0: ALSA".into()));
    }

    #[test]
    fn host_list_multiple() {
        let u = EngineUpdate::Audio(AudioUpdate::HostList(vec!["ALSA".into(), "JACK".into()]));
        assert_eq!(
            format_update(&u),
            Some("audio hosts:\n0: ALSA\n1: JACK".into())
        );
    }

    #[test]
    fn active_host_some_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::ActiveHost(Some("JACK".into())));
        assert_eq!(format_update(&u), Some("audio host: JACK".into()));
    }

    #[test]
    fn active_host_none_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::ActiveHost(None));
        assert_eq!(format_update(&u), Some("audio host: (default)".into()));
    }

    #[test]
    fn active_device_some_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::ActiveDevice(Some("hw:0".into())));
        assert_eq!(format_update(&u), Some("audio device: hw:0".into()));
    }

    #[test]
    fn active_device_none_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::ActiveDevice(None));
        assert_eq!(format_update(&u), Some("audio device: (default)".into()));
    }

    #[test]
    fn audio_error_formats() {
        let u = EngineUpdate::Audio(AudioUpdate::Error("buffer underrun".into()));
        assert_eq!(
            format_update(&u),
            Some("✗ audio error: buffer underrun".into())
        );
    }

    // ── MidiUpdate ────────────────────────────────────────────────────────────

    #[test]
    fn port_list_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::PortList(vec![MidiPortInfo {
            index: 0,
            name: "IAC Driver".into(),
            direction: MidiPortDirection::Output,
        }]));
        assert_eq!(format_update(&u), Some("OUT  0: IAC Driver".into()));
    }

    #[test]
    fn event_dispatched_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::EventDispatched {
            channel: 1,
            note: 60,
            vel: 100,
        });
        assert_eq!(
            format_update(&u),
            Some("▶ MIDI event — ch:1 note:60 vel:100".into())
        );
    }

    #[test]
    fn active_port_some_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::ActivePort(Some(
            "FluidSynth virtual port".into(),
        )));
        assert_eq!(
            format_update(&u),
            Some("MIDI output port: FluidSynth virtual port".into())
        );
    }

    #[test]
    fn active_port_none_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::ActivePort(None));
        assert_eq!(
            format_update(&u),
            Some("MIDI output port: (none selected)".into())
        );
    }

    #[test]
    fn load_mudl_ack_formats() {
        let u = EngineUpdate::File(FileUpdate::LoadAck("song.mudl".into()));
        assert_eq!(format_update(&u), Some("✓ loaded song.mudl".into()));
    }

    #[test]
    fn save_ack_formats() {
        let u = EngineUpdate::File(FileUpdate::SaveAck("output/song.mid".into()));
        assert_eq!(format_update(&u), Some("✓ saved output/song.mid".into()));
    }

    #[test]
    fn record_saved_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::RecordSaved("/tmp/take-1.mudl".into(), 42));
        assert_eq!(
            format_update(&u),
            Some("✓ 42 events saved to /tmp/take-1.mudl".into())
        );
    }

    #[test]
    fn record_empty_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::RecordEmpty);
        assert_eq!(
            format_update(&u),
            Some("recording stopped — 0 events captured".into())
        );
    }

    #[test]
    fn midi_error_formats() {
        let u = EngineUpdate::Midi(MidiUpdate::Error("no device".into()));
        assert_eq!(format_update(&u), Some("✗ MIDI error: no device".into()));
    }
}
