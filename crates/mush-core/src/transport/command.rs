/// Top-level command envelope routed by the Conductor.
/// Each variant owns the command for exactly one engine.
#[derive(Debug, Clone)]
pub enum Command {
    Midi(MidiCommand),
    Audio(AudioCommand),
    File(FileCommand),
    Ux(UxCommand),
}

/// Commands handled by the MIDI engine.
#[derive(Debug, Clone)]
pub enum MidiCommand {
    PortSetOut(String),
    PortSetIn(String),
    PortGetOut,
    PortGetIn,
    PortList,
    Play,
    Record,
    Receive,
    /// Raw MIDI wire bytes. Replaced by Send(MidiMessage) when
    /// mush-core::midi::types::MidiMessage is defined — see #134.
    Send(Vec<u8>),
    Monitor,
    Stop,
}

/// Commands handled by the Audio engine.
#[derive(Debug, Clone)]
pub enum AudioCommand {
    DeviceSet(String),
    DeviceGet,
    DeviceList,
    HostSet(String),
    HostGet,
    HostList,
    Play,
    Record,
    Stop,
}

/// Commands handled by the File engine.
/// Load and save cross MIDI and audio — File owns the format boundary.
/// The MIDI engine never touches files directly.
#[derive(Debug, Clone)]
pub enum FileCommand {
    LoadMidi(std::path::PathBuf),
    LoadMudl(std::path::PathBuf),
    SaveMidi(std::path::PathBuf),
    SaveMudl(std::path::PathBuf),
}

/// Commands handled by the Ux engine.
#[derive(Debug, Clone)]
pub enum UxCommand {
    Subscribe,
    Unsubscribe,
    LiveView,
}
