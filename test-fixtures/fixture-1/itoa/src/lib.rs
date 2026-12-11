//! Self-contained minimal `itoa`-style leaf crate for Parseltongue Fixture 1.
//! Exercises inherent impls, explicit trait impls, `macro_rules!`-generated trait impls,
//! an optional `no-panic` Cargo feature, and zero compiler warnings.

#[derive(Clone)]
pub struct Buffer {
    bytes: [u8; 20],
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Self { bytes: [0; 20] }
    }

    pub fn format<I: Integer>(&mut self, value: I) -> &str {
        value.write(&mut self.bytes)
    }
}

pub trait Integer: private::Sealed {}

mod private {
    pub trait Sealed {
        fn write(self, buf: &mut [u8; 20]) -> &str;
    }
}

fn write_unsigned(mut n: u64, buf: &mut [u8; 20]) -> &str {
    let mut idx = buf.len();
    loop {
        idx -= 1;
        buf[idx] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    core::str::from_utf8(&buf[idx..]).unwrap_or("0")
}

macro_rules! impl_unsigned {
    ($($t:ty),+ $(,)?) => {
        $(
            impl Integer for $t {}

            impl private::Sealed for $t {
                fn write(self, buf: &mut [u8; 20]) -> &str {
                    write_unsigned(u64::from(self), buf)
                }
            }
        )+
    };
}

impl_unsigned!(u8, u16, u32, u64);

#[cfg(feature = "no-panic")]
pub fn format_no_panic(value: u64) -> String {
    let mut buf = Buffer::new();
    buf.format(value).to_string()
}
