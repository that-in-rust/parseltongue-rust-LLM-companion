use codec_core::{Codec, CompactCodec, FastCodec};

#[test]
fn smoke_encode_fast_and_compact() {
    let fast = FastCodec::new();
    let compact = CompactCodec;
    assert!(!fast.is_compact());
    assert!(compact.is_compact());
    assert_eq!(fast.encode(b"abc"), Ok(b"abc".to_vec()));
    assert_eq!(compact.encode(b"abc"), Ok(b"cba".to_vec()));
}
