use codec_macro::CodecTag;
use std::sync::Mutex;

#[cfg(feature = "serde_mode")]
pub mod serde_bridge;

#[derive(Debug, Eq, PartialEq)]
pub enum CodecError {
    EmptyInput,
    LockPoisoned,
}

pub trait Codec {
    fn encode(&self, input: &[u8]) -> Result<Vec<u8>, CodecError>;

    fn is_compact(&self) -> bool {
        false
    }
}

#[derive(CodecTag)]
pub struct FastCodec {
    state: Mutex<usize>,
}

impl FastCodec {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(0),
        }
    }
}

impl Default for FastCodec {
    fn default() -> Self {
        Self::new()
    }
}

impl Codec for FastCodec {
    fn encode(&self, input: &[u8]) -> Result<Vec<u8>, CodecError> {
        let mut guard = self.state.lock().map_err(|_| CodecError::LockPoisoned)?;
        if input.is_empty() {
            return Err(CodecError::EmptyInput);
        }
        *guard += input.len();
        #[cfg(feature = "audit")]
        audit_log(*guard);
        let mut out = Vec::with_capacity(input.len());
        out.extend_from_slice(input);
        Ok(out)
    }
}

#[derive(CodecTag)]
pub struct CompactCodec;

impl Codec for CompactCodec {
    fn encode(&self, input: &[u8]) -> Result<Vec<u8>, CodecError> {
        if input.is_empty() {
            return Err(CodecError::EmptyInput);
        }
        Ok(input.iter().copied().rev().collect())
    }

    fn is_compact(&self) -> bool {
        true
    }
}

#[cfg(feature = "audit")]
fn audit_log(total_bytes: usize) {
    let _ = total_bytes;
}

pub fn encode_with_default(codec: &dyn Codec, input: &[u8]) -> Result<Vec<u8>, CodecError> {
    if codec.is_compact() {
        codec.encode(input)
    } else {
        codec.encode(input)
    }
}
