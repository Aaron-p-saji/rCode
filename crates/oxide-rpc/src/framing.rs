//! 13-byte big-endian RPC wire framing mirroring `vs/workbench/services/extensions/common/rpcProtocol.ts`.

use oxide_base::VSBuffer;
use thiserror::Error;

/// Fixed 13-byte big-endian header: `msg_type(1) + req_id(4) + ack_or_meta(4) + payload_len(4)`.
pub const RPC_HEADER_LEN: usize = 13;

/// Hard defensive cap (64 MiB) preventing malformed IPC packets from causing OOM.
pub const MAX_FRAME_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RpcFrameError {
    #[error("incomplete RPC frame: need at least {needed} bytes, got {available}")]
    Incomplete { needed: usize, available: usize },
    #[error("unknown RPC message type discriminant: {0}")]
    UnknownMessageType(u8),
    #[error("RPC payload length {0} exceeds maximum allowed ({MAX_FRAME_PAYLOAD_BYTES} bytes)")]
    PayloadTooLarge(usize),
}

/// Canonical Code-OSS `MessageType` discriminants (`rpcProtocol.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RpcMessageType {
    RequestJsonArgs = 1,
    RequestJsonArgsWithCancellation = 2,
    RequestMixedArgs = 3,
    RequestMixedArgsWithCancellation = 4,
    Acknowledged = 5,
    Cancel = 6,
    ReplyOkEmpty = 7,
    ReplyOkBuffer = 8,
    ReplyOkJson = 9,
    ReplyErrError = 10,
    ReplyErrEmpty = 11,
}

impl TryFrom<u8> for RpcMessageType {
    type Error = RpcFrameError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::RequestJsonArgs),
            2 => Ok(Self::RequestJsonArgsWithCancellation),
            3 => Ok(Self::RequestMixedArgs),
            4 => Ok(Self::RequestMixedArgsWithCancellation),
            5 => Ok(Self::Acknowledged),
            6 => Ok(Self::Cancel),
            7 => Ok(Self::ReplyOkEmpty),
            8 => Ok(Self::ReplyOkBuffer),
            9 => Ok(Self::ReplyOkJson),
            10 => Ok(Self::ReplyErrError),
            11 => Ok(Self::ReplyErrEmpty),
            other => Err(RpcFrameError::UnknownMessageType(other)),
        }
    }
}

/// Single framed RPC message crossing the Workbench <-> Extension Host boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcFrame {
    pub msg_type: RpcMessageType,
    pub req_id: u32,
    pub ack_or_meta: u32,
    pub payload: VSBuffer,
}

impl RpcFrame {
    pub fn new(msg_type: RpcMessageType, req_id: u32, ack_or_meta: u32, payload: VSBuffer) -> Self {
        Self {
            msg_type,
            req_id,
            ack_or_meta,
            payload,
        }
    }

    /// Encodes the frame into wire bytes.
    pub fn encode(&self) -> Result<Vec<u8>, RpcFrameError> {
        let len = self.payload.len();
        if len > MAX_FRAME_PAYLOAD_BYTES {
            return Err(RpcFrameError::PayloadTooLarge(len));
        }
        let mut out = Vec::with_capacity(RPC_HEADER_LEN + len);
        out.push(self.msg_type as u8);
        out.extend_from_slice(&self.req_id.to_be_bytes());
        out.extend_from_slice(&self.ack_or_meta.to_be_bytes());
        out.extend_from_slice(&(len as u32).to_be_bytes());
        out.extend_from_slice(self.payload.as_slice());
        Ok(out)
    }

    /// Decodes a single frame from `input`, returning `(frame, bytes_consumed)`.
    pub fn decode(input: &[u8]) -> Result<(Self, usize), RpcFrameError> {
        if input.len() < RPC_HEADER_LEN {
            return Err(RpcFrameError::Incomplete {
                needed: RPC_HEADER_LEN,
                available: input.len(),
            });
        }
        let msg_type = RpcMessageType::try_from(input[0])?;
        let req_id = u32::from_be_bytes([input[1], input[2], input[3], input[4]]);
        let ack_or_meta = u32::from_be_bytes([input[5], input[6], input[7], input[8]]);
        let payload_len = u32::from_be_bytes([input[9], input[10], input[11], input[12]]) as usize;

        if payload_len > MAX_FRAME_PAYLOAD_BYTES {
            return Err(RpcFrameError::PayloadTooLarge(payload_len));
        }
        let total = RPC_HEADER_LEN + payload_len;
        if input.len() < total {
            return Err(RpcFrameError::Incomplete {
                needed: total,
                available: input.len(),
            });
        }

        let payload = VSBuffer::from_vec(input[RPC_HEADER_LEN..total].to_vec());
        Ok((
            Self {
                msg_type,
                req_id,
                ack_or_meta,
                payload,
            },
            total,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_encode_decode_roundtrip() {
        let frame = RpcFrame::new(
            RpcMessageType::RequestJsonArgsWithCancellation,
            42,
            7,
            VSBuffer::from_string(r#"{"method":"$executeCommand"}"#),
        );
        let bytes = frame.encode().expect("encode");
        let (decoded, consumed) = RpcFrame::decode(&bytes).expect("decode");
        assert_eq!(consumed, bytes.len());
        assert_eq!(decoded, frame);
    }
}
