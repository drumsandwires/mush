/// Top-level command envelope routed by the Conductor.
/// Each variant owns the command for exactly one engine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    Transport(TransportCommand),
    Midi(MidiCommand),
    Audio(AudioCommand),
    File(FileCommand),
    Ux(UxCommand),
}

/// Commands handled by the Transport engine.
/// The Transport engine is the single RT boundary — it owns the clock,
/// BPM, playhead, and tick bus.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TransportCommand {
    Play,
    Stop,
    Seek(u64),
    SetBpm(f64),
}

/// Commands handled by the MIDI engine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MidiCommand {
    PortSetOut(String),
    PortSetIn(String),
    PortGetOut,
    PortGetIn,
    PortList,
    /// Queue a single MIDI event from a Nushell pipeline.
    QueueEvent(crate::transport::state::MidiEvent),
    /// Raw MIDI wire bytes. Replaced by Send(MidiMessage) when
    /// mush-core::midi::types::MidiMessage is defined — see #134.
    Send(Vec<u8>),
    Record {
        start: bool,
        path: Option<std::path::PathBuf>,
    },
    Receive {
        count: Option<usize>,
        timeout: Option<std::time::Duration>,
    },
    Monitor {
        path: Option<std::path::PathBuf>,
    },
    Listen {
        path: Option<std::path::PathBuf>,
    },
    Ignore,
    SetAutosavePath(std::path::PathBuf),
}

/// Commands handled by the Audio engine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AudioCommand {
    DeviceSet(String),
    DeviceGet,
    DeviceList,
    HostSet(String),
    HostGet,
    HostList,
}

/// Commands handled by the File engine.
/// Load and save cross MIDI and audio — File owns the format boundary.
/// Format is determined by file extension — see `save_timeline`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FileCommand {
    LoadMidi(std::path::PathBuf),
    LoadMudl(std::path::PathBuf),
    Save(std::path::PathBuf),
}

/// Commands handled by the Ux engine.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum UxCommand {
    Subscribe,
    Unsubscribe,
    LiveView,
}
