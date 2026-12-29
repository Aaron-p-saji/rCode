//! Zero-copy byte buffer mirroring `vs/base/common/buffer.ts` (`VSBuffer`).

use bytes::Bytes;

/// Reference-counted immutable byte buffer for IPC framing and file I/O.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VSBuffer {
    bytes: Bytes,
}

impl VSBuffer {
    pub fn empty() -> Self {
        Self {
            bytes: Bytes::new(),
        }
    }

    pub fn from_vec(data: Vec<u8>) -> Self {
        Self {
            bytes: Bytes::from(data),
        }
    }

    pub fn from_bytes(bytes: Bytes) -> Self {
        Self { bytes }
    }

    pub fn from_string(text: impl Into<String>) -> Self {
        Self {
            bytes: Bytes::from(text.into().into_bytes()),
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Bytes {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}
