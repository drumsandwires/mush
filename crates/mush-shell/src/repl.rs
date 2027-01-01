use clap::{Parser, Subcommand};
use mush_core::Response;
use mush_core::transport::command::{
    AudioCommand as CoreAudio, Command, FileCommand, MidiCommand as CoreMidi, TransportCommand,
};
use mush_core::wire::zmq::ZmqClient;
use mush_tracing::tracing;
use std::path::PathBuf;

use crate::version;

#[derive(Parser, Debug)]
#[command(no_binary_name = true, name = "mush")]
struct Cli {
    #[command(subcommand)]
    domain: Domain,
}

#[derive(Subcommand, Debug)]
enum Domain {
    /// Show mush version
    Version {
        /// Show extended build information
        #[arg(long)]
        long: bool,
    },
    /// Audio commands
    Audio {
        #[command(subcommand)]
        command: AudioCommand,
    },
    /// MIDI commands
    Midi {
        #[command(subcommand)]
        command: MidiCommand,
    },
}

#[derive(Subcommand, Debug)]
enum AudioCommand {
    /// List available audio hosts
    Hosts,
    /// Get or set the active audio host
    Host {
        /// Host name to select; omit to query the current host
        name: Option<String>,
    },
    /// List available audio devices on the active host
    Devices,
    /// Get or set the active audio output device
    Device {
        /// Device name to select; omit to query the current device
        name: Option<String>,
    },
    /// Load an audio file
    Load { path: PathBuf },
    /// Save the current session
    Save { path: PathBuf },
    /// Start audio playback
    Play,
    /// Start recording
    Record {
        /// Optional path to save the recording when stopped
        #[arg(short, long)]
        path: Option<PathBuf>,
    },
    /// Monitor live audio
    Monitor,
    /// Stop playback or recording
    Stop,
}

#[derive(Subcommand, Debug)]
enum MidiCommand {
    /// List available MIDI ports (input, output, and thru)
    Ports,
    /// Show current MIDI port assignments, or set input/output port
    Port {
        #[command(subcommand)]
        direction: Option<PortDirection>,
    },
    /// Load a MIDI file (.mid or .mudl)
    Load { path: PathBuf },
    /// Save the current timeline
    Save { path: PathBuf },
    /// Start MIDI playback
    Play,
    /// Start MIDI recording
    Record {
        /// Optional path to save the recording when stopped
        #[arg(short, long)]
        path: Option<PathBuf>,
    },
    /// Monitor live MIDI input
    Monitor {
        /// Optional autosave path for the pre-roll buffer
        path: Option<PathBuf>,
    },
    /// Stop playback or recording
    Stop,
    /// Send a raw MIDI message
    Send {
        /// Message in symbolic or numeric form, e.g. "NoteOn C4 mf" or "0x90 0x3C 0x64"
        #[arg(required = true, num_args = 1..)]
        args: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum PortDirection {
    /// Set the active MIDI input port by name, index, or substring
    In {
        /// Port selector — name, integer index, or substring; omit to clear
        selector: Option<String>,
    },
    /// Set the active MIDI output port by name, index, or substring
    Out {
        /// Port selector — name, integer index, or substring; omit to clear
        selector: Option<String>,
    },
}

pub async fn evaluate(client: &mut ZmqClient, input: &str) -> Response {
    if input.is_empty() {
        return Response::Empty;
    }
    let tokens = match mush_core::ux::split::split_line(input) {
        Some(t) => t,
        None => {
            return Response::Output(
                "error: malformed input (unclosed quote or trailing backslash)".into(),
            );
        }
    };
    match Cli::try_parse_from(tokens) {
        Err(e) => Response::Output(e.render().to_string()),
        Ok(cli) => dispatch(client, cli.domain).await,
    }
}

#[tracing::instrument(skip(client), fields(cmd = ?command))]
async fn dispatch(client: &mut ZmqClient, command: Domain) -> Response {
    match command {
        Domain::Version { long } => {
            if long {
                Response::Output(version::long())
            } else {
                Response::Output(version::short())
            }
        }
        Domain::Audio { command } => dispatch_audio(client, command).await,
        Domain::Midi { command } => dispatch_midi(client, command).await,
    }
}

#[tracing::instrument(skip(client), fields(cmd = ?command))]
async fn dispatch_audio(client: &mut ZmqClient, command: AudioCommand) -> Response {
    match command {
        AudioCommand::Hosts => send(client, Command::Audio(CoreAudio::HostList)).await,
        AudioCommand::Host { name } => {
            let cmd = match name {
                Some(n) => CoreAudio::HostSet(n),
                None => CoreAudio::HostGet,
            };
            send(client, Command::Audio(cmd)).await
        }
        AudioCommand::Devices => send(client, Command::Audio(CoreAudio::DeviceList)).await,
        AudioCommand::Device { name } => {
            let cmd = match name {
                Some(n) => CoreAudio::DeviceSet(n),
                None => CoreAudio::DeviceGet,
            };
            send(client, Command::Audio(cmd)).await
        }
        AudioCommand::Load { path } => {
            send(client, Command::File(FileCommand::LoadMidi(path))).await
        }
        AudioCommand::Save { path } => send(client, Command::File(FileCommand::Save(path))).await,
        AudioCommand::Play => send(client, Command::Transport(TransportCommand::Play)).await,
        AudioCommand::Stop => send(client, Command::Transport(TransportCommand::Stop)).await,
        AudioCommand::Record { .. } => Response::Output("audio record: not yet implemented".into()),
        AudioCommand::Monitor => Response::Output("audio monitor: not yet implemented".into()),
    }
}

#[tracing::instrument(skip(client), fields(cmd = ?command))]
async fn dispatch_midi(client: &mut ZmqClient, command: MidiCommand) -> Response {
    match command {
        MidiCommand::Ports => send(client, Command::Midi(CoreMidi::PortList)).await,
        MidiCommand::Port { direction } => match direction {
            // Unverified: which PortGet* the engine answers with PortAssignments.
            None => send(client, Command::Midi(CoreMidi::PortGetOut)).await,
            Some(PortDirection::In { selector }) => {
                let cmd = match selector {
                    Some(s) => CoreMidi::PortSetIn(s),
                    None => CoreMidi::PortGetIn,
                };
                send(client, Command::Midi(cmd)).await
            }
            Some(PortDirection::Out { selector }) => {
                let cmd = match selector {
                    Some(s) => CoreMidi::PortSetOut(s),
                    None => CoreMidi::PortGetOut,
                };
                send(client, Command::Midi(cmd)).await
            }
        },
        MidiCommand::Load { path } => {
            let cmd = match path.extension().and_then(|e| e.to_str()) {
                Some("mudl") => FileCommand::LoadMudl(path),
                _ => FileCommand::LoadMidi(path),
            };
            send(client, Command::File(cmd)).await
        }
        MidiCommand::Save { path } => send(client, Command::File(FileCommand::Save(path))).await,
        MidiCommand::Play => send(client, Command::Transport(TransportCommand::Play)).await,
        MidiCommand::Stop => send(client, Command::Transport(TransportCommand::Stop)).await,
        MidiCommand::Record { path } => {
            send(
                client,
                Command::Midi(CoreMidi::Record { start: true, path }),
            )
            .await
        }
        MidiCommand::Monitor { path } => {
            send(client, Command::Midi(CoreMidi::Monitor { path })).await
        }
        MidiCommand::Send { args } => {
            let joined = args.join(" ");
            match mush_midi_codec::parse(&joined) {
                Ok(bytes) => send(client, Command::Midi(CoreMidi::Send(bytes))).await,
                Err(e) => Response::Output(format!("error: {e}")),
            }
        }
    }
}

async fn send(client: &mut ZmqClient, cmd: Command) -> Response {
    tracing::debug!(?cmd, "send_command called");
    match client.send_command(&cmd).await {
        Ok(()) => {
            tracing::debug!(?cmd, "send_command ok");
            Response::Empty
        }
        Err(ref e) => {
            tracing::error!(?cmd, error = e, "send_command failed");
            Response::Output(format!("error: {e}"))
        }
    }
}
