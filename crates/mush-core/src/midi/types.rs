use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MidiPortDirection {
    Input,
    Output,
    Thru,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiPortInfo {
    pub index: usize,
    pub name: String,
    pub direction: MidiPortDirection,
}

#[derive(Debug, Error)]
pub enum MidiError {
    #[error("failed to initialise MIDI input: {0}")]
    InputInit(midir::InitError),
    #[error("failed to initialise MIDI output: {0}")]
    OutputInit(midir::InitError),
    #[error("failed to read port name: {0}")]
    PortName(#[from] midir::PortInfoError),
}

#[derive(Debug, Error)]
pub enum MidiLoadError {
    /// Failed to read the file from disk.
    #[error("MIDI file I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Failed to parse the SMF/MIDI byte stream.
    #[error("MIDI parse error: {0}")]
    Parse(#[from] midly::Error),
}
