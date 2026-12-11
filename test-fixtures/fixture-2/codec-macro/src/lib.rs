use proc_macro::TokenStream;

/// Minimal zero-dependency derive macro exercising `proc-macro = true` target discovery.
#[proc_macro_derive(CodecTag)]
pub fn derive_codec_tag(input: TokenStream) -> TokenStream {
    let text = input.to_string();
    let struct_name = text
        .split_whitespace()
        .skip_while(|tok| *tok != "struct")
        .nth(1)
        .unwrap_or("Unknown")
        .trim_end_matches(['{', '(', ';']);
    format!("impl {struct_name} {{ pub fn codec_tag() -> &'static str {{ \"{struct_name}\" }} }}")
        .parse()
        .unwrap_or_else(|_| TokenStream::new())
}
