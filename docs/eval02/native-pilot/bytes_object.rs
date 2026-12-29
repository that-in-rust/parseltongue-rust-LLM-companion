extern crate bytes;
use bytes::Buf;
use std::io::Cursor;

#[test]
fn can_read_through_boxed_buf() {
    let mut value: Box<dyn Buf> = Box::new(Cursor::new(vec![65u8]));
    assert_eq!(value.get_u8(), 65);
    assert_eq!(value.remaining(), 0);
}
