use crate::{Codec, CodecError};

pub fn encode_framed_json(codec: &dyn Codec, payload: &[u8]) -> Result<Vec<u8>, CodecError> {
    let body = codec.encode(payload)?;
    let mut framed = Vec::with_capacity(body.len() + 2);
    framed.push(b'[');
    framed.extend_from_slice(&body);
    framed.push(b']');
    Ok(framed)
}
