//! What can fail: starting the hub, and sending a device a command.

use crate::diagnostics::{Feature, Reason};

/// Why [`Builder::build`](crate::Builder::build) failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A process has one hub: SDL's state is global.
    AlreadyRunning,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str("an Automatix is already running in this process"),
        }
    }
}

impl std::error::Error for Error {}

/// Why a command (rumble, lights, trigger effects) was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// No such device (any more).
    UnknownDevice,
    /// The device cannot do it, and why: a pad without motors, or a
    /// streaming tool's virtual pad that carries no rumble.
    Unsupported { feature: Feature, reason: Reason },
    /// Too many commands at once; try again next frame.
    Busy,
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownDevice => f.write_str("no such device"),
            Self::Unsupported { feature, reason } => write!(f, "no {feature}: {reason}"),
            Self::Busy => f.write_str("too many commands at once"),
        }
    }
}

impl std::error::Error for CommandError {}
