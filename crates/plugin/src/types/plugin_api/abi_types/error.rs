use std::error::Error;

use crate::abi_types::string::AbiOwnedString;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginErrorKind {
    NotFound = 1,
    PermissionDenied = 2,
    ConnectionRefused = 3,
    ConnectionReset = 4,
    ConnectionAborted = 5,
    NotConnected = 6,
    AddrInUse = 7,
    AddrNotAvailable = 8,
    BrokenPipe = 9,
    AlreadyExists = 10,
    WouldBlock = 11,
    InvalidInput = 12,
    InvalidData = 13,
    TimedOut = 14,
    WriteZero = 15,
    Interrupted = 16,
    Unsupported = 17,
    UnexpectedEof = 18,
    OutOfMemory = 19,
    Other = 255,
}

/// Default Plugin error
pub struct PluginError {
    pub kind: PluginErrorKind,
    pub message: String,
}

#[repr(C)]
pub struct AbiPluginError {
    pub kind: PluginErrorKind,
    pub message: AbiOwnedString,
}

impl PluginError {
    /// Create new Plugin error with error kind
    pub fn new(message: impl Into<String>, kind: PluginErrorKind) -> Self {
        Self {
            message: message.into(),
            kind,
        }
    }
}

impl std::fmt::Debug for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PluginError(kind: {:?}, message: \"{}\")",
            self.kind, self.message
        )
    }
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Plugin error ({:?}): {}", self.kind, self.message)
    }
}

impl Error for PluginError {}

pub trait PluginResultExt<T, E> {
    fn into_plugin_error(self) -> Result<T, PluginError>;
}

impl<T, E: std::fmt::Display> PluginResultExt<T, E> for Result<T, E> {
    fn into_plugin_error(self) -> Result<T, PluginError> {
        self.map_err(|e| PluginError::new(e.to_string(), PluginErrorKind::Other))
    }
}
