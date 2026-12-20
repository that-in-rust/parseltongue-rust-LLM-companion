//! v2.1.0 Track 2 executable checks for the rust-analyzer overlay:
//! `REQ-RUST-255.1` C–D (symbol kinds, trailing `::` cleanup, origin tagging) and
//! `REQ-RUST-257.1` A (diagnostic code/severity normalization, deterministic ordering).
//!
//! Hover/moniker fixtures mirror real `rust-analyzer lsif` output shapes.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use parseltongue_core_row_types::{V2RaDiagnosticSeverity, V2RaSymbolRecord};
use parseltongue_v2_rustc_adapter::{
    classify_ra_symbol_origin, extract_kind_and_ident_from_sig, parse_hover_signature_metadata,
    parse_hover_signature_metadata_with_moniker, parse_lsif_semantic_enrichment,
    parse_ra_diagnostic_line, parse_ra_diagnostics_output, strip_ra_trailing_path_separator,
};
use std::path::Path;

fn hover(module_path: &str, signature: &str) -> String {
    if module_path.is_empty() {
        format!("\n```rust\n{signature}\n```")
    } else {
        format!("\n```rust\n{module_path}\n```\n\n```rust\n{signature}\n```")
    }
}

/// `(module_path, kind, short, signature)` with an LSIF moniker (`Some`) or a known-absent
/// moniker (`None`, i.e. a local binding / generic parameter).
fn infer(module_path: &str, signature: &str, moniker: Option<&str>) -> (String, String, String) {
    let (m, kind, short, _sig) =
        parse_hover_signature_metadata_with_moniker(&hover(module_path, signature), moniker);
    (m, kind, short)
}

fn kind_of(module_path: &str, signature: &str, moniker: Option<&str>) -> String {
    infer(module_path, signature, moniker).1
}

// ---------------------------------------------------------------------------------------------
// 1. Symbol kind inference (REQ-RUST-255.1 C)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_sig_line_kinds_cover_all_item_keywords() {
    let cases: &[(&str, &str, &str)] = &[
        ("pub struct Wrap<'a, T, const N: usize> {", "struct", "Wrap"),
        ("pub enum FromHexError {", "enum", "FromHexError"),
        ("pub union U {", "union", "U"),
        ("pub trait FromHex", "trait", "FromHex"),
        ("pub unsafe auto trait Send", "trait", "Send"),
        ("pub type Alias = Vec<u8>", "type_alias", "Alias"),
        ("pub const MAXV: usize = 4", "const", "MAXV"),
        ("pub static ST: u8 = 1", "static", "ST"),
        ("static mut COUNTER: u32 = 0", "static", "COUNTER"),
        ("macro_rules! mm", "macro", "mm"),
        ("macro derive", "macro", "derive"),
        ("pub mod error", "module", "error"),
        ("pub(crate) mod inner", "module", "inner"),
        ("extern crate probe", "extern_crate", "probe"),
        ("use std::collections::HashMap", "use", "HashMap"),
        ("pub fn free(o: Option<u8>) -> u8", "function", "free"),
        (
            "pub const unsafe fn raw(p: *const u8) -> u8",
            "function",
            "raw",
        ),
        ("pub(crate) async fn fetch(url: &str)", "function", "fetch"),
        (
            "pub extern \"C\" fn ffi_entry(x: i32) -> i32",
            "function",
            "ffi_entry",
        ),
        ("pub fn len(&self) -> usize", "method", "len"),
        ("fn push(&mut self, v: u8)", "method", "push"),
        ("fn into_inner(self) -> T", "method", "into_inner"),
        ("fn pinned(self: Pin<&mut Self>)", "method", "pinned"),
        ("fn borrow<'a>(&'a self) -> &'a str", "method", "borrow"),
        ("impl FromHex for Vec<u8>", "impl", "Vec"),
        ("impl<T: AsRef<[u8]>> ToHex for T", "impl", "T"),
        ("unsafe impl<'a, T> Send for Wrap<'a, T>", "impl", "Wrap"),
        ("impl<'a, T, const N: usize> Wrap<'a, T, N>", "impl", "Wrap"),
        ("'a", "lifetime", "'a"),
        ("'static", "lifetime", "'static"),
        ("T: AsRef<[u8]>", "type_param", "T"),
        ("FromHexError::OddLength", "enum_variant", "OddLength"),
        ("pub name: &'a T", "field", "name"),
        ("let h: &[u8]", "value", "h"),
        ("let mut acc: Vec<u8>", "value", "acc"),
    ];
    for (line, kind, ident) in cases {
        let (got_kind, got_ident) = extract_kind_and_ident_from_sig(line);
        assert_eq!(
            (got_kind.as_str(), got_ident.as_str()),
            (*kind, *ident),
            "signature line `{line}`"
        );
    }
}

#[test]
fn test_impl_lines_are_never_value_or_empty() {
    for line in [
        "impl Foo",
        "impl<T> Foo<T>",
        "unsafe impl Sync for Foo",
        "impl<T> Deref for &T",
        "impl<T> [T]",
        "pub impl Foo",
    ] {
        let (kind, _) = extract_kind_and_ident_from_sig(line);
        assert_eq!(kind, "impl", "line `{line}`");
        let (_, hover_kind, _, _) = parse_hover_signature_metadata(&hover("probe", line));
        assert_eq!(hover_kind, "impl", "hover `{line}`");
    }
}

#[test]
fn test_symbol_kind_is_never_empty() {
    for h in [
        "",
        "plain text hover without fences",
        "\n```rust\nu8\n```",
        "\n```rust\n#[macro_export]\n```\n",
        "\n```rust\nprobe\n```\n\n```rust\n???\n```",
    ] {
        for moniker in [None, Some("probe::x")] {
            let (_, kind, _, _) = parse_hover_signature_metadata_with_moniker(h, moniker);
            assert!(!kind.is_empty(), "empty kind for hover {h:?}");
        }
        let (_, kind, _, _) = parse_hover_signature_metadata(h);
        assert!(!kind.is_empty(), "empty kind for hover {h:?}");
    }
    let (kind, _) = extract_kind_and_ident_from_sig("");
    assert!(!kind.is_empty());
}

#[test]
fn test_impl_moniker_does_not_copy_self_type_struct_signature() {
    // Real RA output: the impl's result set hovers as the *self type's* struct definition.
    let vec_hover = hover(
        "probe",
        "pub struct Vec<T, A = Global>\nwhere\n    A: Allocator,\n{\n    buf: RawVec<T, A>,\n    len: usize,\n}",
    );
    let (module_path, kind, short, sig) = parse_hover_signature_metadata_with_moniker(
        &vec_hover,
        Some("probe::impl::Vec<u8>::FromHex"),
    );
    assert_eq!(kind, "impl");
    assert_eq!(module_path, "probe");
    assert_eq!(short, "Vec");
    assert_eq!(sig, "impl FromHex for Vec<u8>");
    assert!(
        !sig.contains("struct"),
        "impl must not copy struct signature"
    );

    let wrap_hover = hover(
        "probe",
        "pub struct Wrap<'a, T, const N: usize> {\n    pub name: &'a T,\n    arr: [u8; N],\n}",
    );
    let (_, kind, short, sig) = parse_hover_signature_metadata_with_moniker(
        &wrap_hover,
        Some("probe::impl::Wrap<'a, T, N>"),
    );
    assert_eq!((kind.as_str(), short.as_str()), ("impl", "Wrap"));
    assert_eq!(sig, "impl Wrap<'a, T, N>");

    // The struct itself (no `impl` moniker segment) stays a struct.
    let (_, kind, short, sig) =
        parse_hover_signature_metadata_with_moniker(&wrap_hover, Some("probe::Wrap"));
    assert_eq!((kind.as_str(), short.as_str()), ("struct", "Wrap"));
    assert!(sig.starts_with("pub struct Wrap"));
}

#[test]
fn test_signature_line_matching_moniker_target_is_selected() {
    // Container line first, member line second: the member must win.
    assert_eq!(
        infer(
            "probe::FromHex",
            "pub trait FromHex\npub fn from_hex<T>(hex: T) -> Result<Self, Self::Error>\nwhere\n    T: AsRef<[u8]>,",
            Some("probe::FromHex::from_hex"),
        ),
        ("probe::FromHex".into(), "method".into(), "from_hex".into())
    );
    assert_eq!(
        infer(
            "core::slice",
            "impl<T> [T]\npub const fn len(&self) -> usize",
            Some("core::slice::impl::[T]::len"),
        ),
        ("core::slice".into(), "method".into(), "len".into())
    );
    assert_eq!(
        infer(
            "probe::Wrap",
            "impl<'a, T, const N: usize> Wrap<'a, T, N>\npub fn new(name: &'a T) -> Self",
            Some("probe::impl::Wrap<'a, T, N>::new"),
        ),
        ("probe::Wrap".into(), "method".into(), "new".into())
    );
    // Hover-only API (no moniker knowledge) picks the member line as well.
    let (_, kind, short, _) = parse_hover_signature_metadata(&hover(
        "core::ops::deref",
        "impl<T> Deref for &T\nfn deref(&self) -> &T\nwhere\n    // Bounds from impl:\n    T: ?Sized,",
    ));
    assert_eq!((kind.as_str(), short.as_str()), ("method", "deref"));
    // A trait with a multi-line where clause is still the trait.
    assert_eq!(
        infer(
            "probe",
            "pub trait FromHex\nwhere\n    Self: Sized,",
            Some("probe::FromHex")
        ),
        ("probe".into(), "trait".into(), "FromHex".into())
    );
}

#[test]
fn test_method_vs_function() {
    // Free function.
    assert_eq!(
        kind_of(
            "probe",
            "pub fn free(o: Option<u8>) -> u8",
            Some("probe::free")
        ),
        "function"
    );
    // Trait-impl method without `self` and without a container line (real RA shape).
    assert_eq!(
        kind_of(
            "probe::Vec",
            "fn from_hex<T>(hex: T) -> Result<Self, Self::Error>\nwhere\n    T: AsRef<[u8]>,",
            Some("probe::impl::Vec<u8>::FromHex::from_hex"),
        ),
        "method"
    );
    assert_eq!(
        kind_of(
            "core::ops::arith",
            "fn rem(self, other: usize) -> usize",
            Some("core::ops::arith::impl::usize::Rem<Self>::rem"),
        ),
        "method"
    );
    // Associated items in impls keep their own kinds.
    assert_eq!(
        kind_of(
            "probe::Vec",
            "type Error = FromHexError",
            Some("probe::impl::Vec<u8>::FromHex::Error")
        ),
        "type_alias"
    );
    assert_eq!(
        kind_of(
            "probe::Vec",
            "const K: usize = 3",
            Some("probe::impl::Vec<u8>::FromHex::K")
        ),
        "const"
    );
    assert_eq!(
        kind_of(
            "probe::FromHex",
            "pub const K: usize",
            Some("probe::FromHex::K")
        ),
        "const"
    );
}

#[test]
fn test_type_param_lifetime_variant_field_and_locals() {
    // Generic parameters and locals carry NO moniker in rust-analyzer LSIF.
    assert_eq!(
        infer("probe::FromHex::from_hex", "T: AsRef<[u8]>", None),
        (
            "probe::FromHex::from_hex".into(),
            "type_param".into(),
            "T".into()
        )
    );
    assert_eq!(kind_of("probe::Wrap", "T", None), "type_param");
    assert_eq!(kind_of("probe::Wrap", "const N: usize", None), "type_param");
    assert_eq!(
        kind_of("probe::FromHex", "Self: FromHex", None),
        "type_param"
    );
    assert_eq!(
        infer("probe::Wrap", "'a", None),
        ("probe::Wrap".into(), "lifetime".into(), "'a".into())
    );
    assert_eq!(kind_of("", "'static", None), "lifetime");

    assert_eq!(
        infer(
            "probe::error::FromHexError",
            "OddLength",
            Some("probe::error::FromHexError::OddLength")
        ),
        (
            "probe::error::FromHexError".into(),
            "enum_variant".into(),
            "OddLength".into()
        )
    );
    assert_eq!(
        kind_of(
            "probe::error::FromHexError",
            "Bad(u8)",
            Some("probe::error::FromHexError::Bad")
        ),
        "enum_variant"
    );
    assert_eq!(
        kind_of(
            "core::result::Result",
            "Err(E)",
            Some("core::result::Result::Err")
        ),
        "enum_variant"
    );
    assert_eq!(
        kind_of("probe::E", "Three = 3", Some("probe::E::Three")),
        "enum_variant"
    );

    assert_eq!(
        infer("probe::Wrap", "pub name: &'a T", Some("probe::Wrap::name")),
        ("probe::Wrap".into(), "field".into(), "name".into())
    );
    assert_eq!(
        kind_of("probe::Wrap", "arr: [u8; N]", Some("probe::Wrap::arr")),
        "field"
    );
    assert_eq!(kind_of("probe::U", "a: u32", Some("probe::U::a")), "field");

    // Genuine locals / bindings fall back to "value".
    assert_eq!(infer("", "let h: &[u8]", None).1, "value");
    assert_eq!(
        infer("", "hex: T", None),
        (String::new(), "value".into(), "hex".into())
    );
    assert_eq!(kind_of("", "self: &Self", None), "value");
    assert_eq!(kind_of("", "let c: impl Fn(u8) -> u8", None), "value");

    // Hover-only heuristics (moniker presence unknown).
    let k = |m: &str, s: &str| parse_hover_signature_metadata(&hover(m, s)).1;
    assert_eq!(k("probe::Wrap", "arr: [u8; N]"), "field");
    assert_eq!(k("", "hex: T"), "value");
    assert_eq!(
        k("probe::FromHex::from_hex", "T: AsRef<[u8]>"),
        "type_param"
    );
    assert_eq!(k("", "const N: usize"), "type_param");
    assert_eq!(k("probe", "pub const MAXV: usize = 4"), "const");
    assert_eq!(k("probe::error::FromHexError", "OddLength"), "enum_variant");
    assert_eq!(k("probe::Wrap", "'a"), "lifetime");
}

#[test]
fn test_hover_docs_after_separator_do_not_pollute_metadata() {
    let h = "\n```rust\nextern crate probe\n```\n\n---\n\nCrate docs\n\n```rust\nlet x = probe::free(None);\n```\n";
    let (module_path, kind, short, sig) =
        parse_hover_signature_metadata_with_moniker(h, Some("probe::crate"));
    assert_eq!(module_path, "");
    assert_eq!(kind, "extern_crate");
    assert_eq!(short, "probe");
    assert_eq!(sig, "extern crate probe");
}

// ---------------------------------------------------------------------------------------------
// 2. Trailing `::` cleanup (REQ-RUST-255.1 C)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_trailing_path_separators_are_stripped() {
    assert_eq!(
        strip_ra_trailing_path_separator("hex::decode::{{closure#0}}::"),
        "hex::decode::{{closure#0}}"
    );
    assert_eq!(
        strip_ra_trailing_path_separator("hex::decode::{closure#1}:: "),
        "hex::decode::{closure#1}"
    );
    assert_eq!(
        strip_ra_trailing_path_separator("hex::error::::"),
        "hex::error"
    );
    assert_eq!(strip_ra_trailing_path_separator("hex::error"), "hex::error");
    assert_eq!(strip_ra_trailing_path_separator("::"), "");

    let (module_path, kind, short, _) = parse_hover_signature_metadata(&hover(
        "hex::decode::{{closure#0}}::",
        "fn helper(x: u8) -> u8",
    ));
    assert_eq!(module_path, "hex::decode::{{closure#0}}");
    assert_eq!((kind.as_str(), short.as_str()), ("function", "helper"));
}

// ---------------------------------------------------------------------------------------------
// 3. Origin tagging (REQ-RUST-255.1 D)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_classify_origin_rules() {
    let c = classify_ra_symbol_origin;
    assert_eq!(c(Some("src/lib.rs"), "hex::FromHex", "hex"), "workspace");
    assert_eq!(c(Some("crates/a/src/x.rs"), "a::x::f", "a::x"), "workspace");
    // A workspace definition wins even if the path *looks* like a sysroot crate name.
    assert_eq!(
        c(
            Some("library/core/src/option.rs"),
            "core::option::Option",
            "core::option"
        ),
        "workspace"
    );

    assert_eq!(c(None, "core::option::Option", "core::option"), "sysroot");
    assert_eq!(c(None, "alloc::vec::Vec", "alloc::vec"), "sysroot");
    assert_eq!(c(None, "std::io::Read", "std::io"), "sysroot");
    assert_eq!(c(None, "proc_macro::TokenStream", "proc_macro"), "sysroot");
    assert_eq!(c(None, "test::Bencher", "test"), "sysroot");
    assert_eq!(c(None, "std", ""), "sysroot");
    assert_eq!(c(None, "x#rs1", "core"), "sysroot");
    assert_eq!(c(None, "Vec#rs9", "alloc::vec"), "sysroot");
    assert_eq!(
        c(
            Some(
                "/home/u/.rustup/toolchains/nightly/lib/rustlib/src/rust/library/core/src/option.rs"
            ),
            "core::option::Option",
            "core::option"
        ),
        "sysroot"
    );

    assert_eq!(c(None, "rustc_hex::FromHex", "rustc_hex"), "dependency");
    assert_eq!(c(None, "serde::Serialize", "serde"), "dependency");
    assert_eq!(c(None, "hex::FromHex", "hex"), "dependency");
    // Sysroot-prefix lookalikes are NOT sysroot.
    assert_eq!(c(None, "core_foo::Bar", "core_foo"), "dependency");
    assert_eq!(c(None, "stdx::Thing", "stdx"), "dependency");
    assert_eq!(c(None, "testing::Thing", "testing"), "dependency");
    assert_eq!(
        c(
            Some(
                "/home/u/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.0/src/lib.rs"
            ),
            "serde::Serialize",
            "serde"
        ),
        "dependency"
    );
    assert_eq!(
        c(
            Some(".cargo/registry/src/x/serde/src/lib.rs"),
            "serde::Serialize",
            "serde"
        ),
        "dependency"
    );
    assert_eq!(
        c(
            Some("vendor/registry/src/x/lib.rs"),
            "serde::Serialize",
            "serde"
        ),
        "dependency"
    );
}

/// One LSIF result set with a hover, a moniker, one reference at `src/lib.rs:(line+1)`, and an
/// optional definition range in the same document.
fn lsif_symbol(
    base: i64,
    module_path: &str,
    sig: &str,
    moniker: Option<&str>,
    with_def: bool,
) -> Vec<String> {
    let line = base;
    let hover_json = serde_json::to_string(&hover(module_path, sig)).expect("json string");
    let mut out = vec![
        format!(
            r#"{{"id":{},"type":"vertex","label":"range","start":{{"line":{line},"character":4}},"end":{{"line":{line},"character":9}}}}"#,
            base + 1
        ),
        format!(
            r#"{{"id":{},"type":"edge","label":"contains","outV":1,"inVs":[{}]}}"#,
            base + 2,
            base + 1
        ),
        format!(
            r#"{{"id":{},"type":"vertex","label":"resultSet"}}"#,
            base + 3
        ),
        format!(
            r#"{{"id":{},"type":"edge","label":"next","outV":{},"inV":{}}}"#,
            base + 4,
            base + 1,
            base + 3
        ),
        format!(
            r#"{{"id":{},"type":"vertex","label":"hoverResult","result":{{"contents":{{"kind":"markdown","value":{hover_json}}}}}}}"#,
            base + 5
        ),
        format!(
            r#"{{"id":{},"type":"edge","label":"textDocument/hover","outV":{},"inV":{}}}"#,
            base + 6,
            base + 3,
            base + 5
        ),
        format!(
            r#"{{"id":{},"type":"vertex","label":"referenceResult"}}"#,
            base + 7
        ),
        format!(
            r#"{{"id":{},"type":"edge","label":"textDocument/references","outV":{},"inV":{}}}"#,
            base + 8,
            base + 3,
            base + 7
        ),
        format!(
            r#"{{"id":{},"type":"edge","label":"item","outV":{},"inVs":[{}],"document":1,"property":"references"}}"#,
            base + 9,
            base + 7,
            base + 1
        ),
    ];
    if let Some(m) = moniker {
        let m_json = serde_json::to_string(m).expect("json string");
        out.push(format!(
            r#"{{"id":{},"type":"vertex","label":"moniker","scheme":"rust-analyzer","identifier":{m_json}}}"#,
            base + 10
        ));
        out.push(format!(
            r#"{{"id":{},"type":"edge","label":"moniker","outV":{},"inV":{}}}"#,
            base + 11,
            base + 3,
            base + 10
        ));
    }
    if with_def {
        out.push(format!(
            r#"{{"id":{},"type":"vertex","label":"definitionResult"}}"#,
            base + 12
        ));
        out.push(format!(
            r#"{{"id":{},"type":"edge","label":"textDocument/definition","outV":{},"inV":{}}}"#,
            base + 13,
            base + 3,
            base + 12
        ));
        out.push(format!(
            r#"{{"id":{},"type":"edge","label":"item","outV":{},"inVs":[{}],"document":1}}"#,
            base + 14,
            base + 12,
            base + 1
        ));
    }
    out
}

fn parse_fixture_symbols() -> Vec<V2RaSymbolRecord> {
    let ws = Path::new("/tmp/fake-hex");
    let mut lines = vec![
        r#"{"id":1,"type":"vertex","label":"document","uri":"file:///tmp/fake-hex/src/lib.rs"}"#
            .to_string(),
    ];
    lines.extend(lsif_symbol(
        100,
        "hex",
        "pub trait FromHex\nwhere\n    Self: Sized,",
        Some("hex::FromHex"),
        true,
    ));
    lines.extend(lsif_symbol(
        200,
        "rustc_hex",
        "pub trait FromHex",
        Some("rustc_hex::FromHex"),
        false,
    ));
    lines.extend(lsif_symbol(
        300,
        "core::option",
        "pub enum Option<T> {\n    None,\n    Some( /* … */ ),\n}",
        Some("core::option::Option"),
        false,
    ));
    lines.extend(lsif_symbol(
        400,
        "serde::ser",
        "pub trait Serialize",
        Some("serde::ser::Serialize"),
        false,
    ));
    lines.extend(lsif_symbol(
        500,
        "hex",
        "pub struct Vec<T, A = Global>\nwhere\n    A: Allocator,\n{\n    buf: RawVec<T, A>,\n    len: usize,\n}",
        Some("hex::impl::Vec<u8>::FromHex"),
        true,
    ));
    lines.extend(lsif_symbol(
        600,
        "hex::FromHex::from_hex",
        "T: AsRef<[u8]>",
        None,
        true,
    ));
    lines.extend(lsif_symbol(
        700,
        "hex::error::FromHexError",
        "OddLength",
        Some("hex::error::FromHexError::OddLength"),
        true,
    ));
    lines.extend(lsif_symbol(800, "hex::Wrap", "'a", None, true));
    lines.extend(lsif_symbol(900, "", "let h: &[u8]", None, true));
    lines.extend(lsif_symbol(
        1000,
        "alloc::vec::",
        "impl<T, A> Vec<T, A>\npub fn len(&self) -> usize",
        Some("alloc::vec::impl::Vec<T, A>::len::"),
        false,
    ));
    lines.extend(lsif_symbol(
        1100,
        "hex::decode::{{closure#0}}::",
        "fn helper(x: u8) -> u8",
        None,
        true,
    ));
    let (symbols, refs) = parse_lsif_semantic_enrichment(&lines.join("\n"), ws).expect("parse ok");
    for r in &refs {
        assert!(
            !r.symbol_id.ends_with("::"),
            "reference symbol_id ends with `::`: {}",
            r.symbol_id
        );
        assert!(!r.symbol_kind.is_empty());
    }
    symbols
}

fn by_id<'a>(symbols: &'a [V2RaSymbolRecord], id: &str) -> &'a V2RaSymbolRecord {
    symbols
        .iter()
        .find(|s| s.symbol_id == id)
        .unwrap_or_else(|| {
            panic!(
                "missing symbol {id}; have {:?}",
                symbols.iter().map(|s| &s.symbol_id).collect::<Vec<_>>()
            )
        })
}

#[test]
fn test_lsif_enrichment_tags_origin_per_symbol() {
    let symbols = parse_fixture_symbols();

    let ws_trait = by_id(&symbols, "hex::FromHex");
    assert_eq!(ws_trait.def_file.as_deref(), Some("src/lib.rs"));
    assert_eq!(ws_trait.origin, "workspace");
    assert_eq!(ws_trait.symbol_kind, "trait");

    let dep_trait = by_id(&symbols, "rustc_hex::FromHex");
    assert_eq!(dep_trait.def_file, None);
    assert_eq!(
        dep_trait.origin, "dependency",
        "rustc_hex::FromHex must not be tagged workspace"
    );

    assert_eq!(
        by_id(&symbols, "serde::ser::Serialize").origin,
        "dependency"
    );

    let opt = by_id(&symbols, "core::option::Option");
    assert_eq!(opt.origin, "sysroot");
    assert_eq!(opt.symbol_kind, "enum");

    let len = by_id(&symbols, "alloc::vec::impl::Vec<T, A>::len");
    assert_eq!(len.origin, "sysroot");

    for s in &symbols {
        assert!(
            matches!(s.origin.as_str(), "workspace" | "dependency" | "sysroot"),
            "bad origin {:?} for {}",
            s.origin,
            s.symbol_id
        );
    }
}

#[test]
fn test_lsif_enrichment_kinds_and_no_trailing_separators() {
    let symbols = parse_fixture_symbols();

    let imp = by_id(&symbols, "hex::impl::Vec<u8>::FromHex");
    assert_eq!(imp.symbol_kind, "impl");
    assert_eq!(imp.signature, "impl FromHex for Vec<u8>");
    assert_eq!(imp.origin, "workspace");

    let variant = by_id(&symbols, "hex::error::FromHexError::OddLength");
    assert_eq!(variant.symbol_kind, "enum_variant");

    let len = by_id(&symbols, "alloc::vec::impl::Vec<T, A>::len");
    assert_eq!(len.symbol_kind, "method");
    assert_eq!(len.module_path, "alloc::vec");

    let tp = symbols
        .iter()
        .find(|s| s.symbol_short == "T")
        .expect("type param symbol");
    assert_eq!(tp.symbol_kind, "type_param");
    let lt = symbols
        .iter()
        .find(|s| s.symbol_short == "'a")
        .expect("lifetime symbol");
    assert_eq!(lt.symbol_kind, "lifetime");
    let local = symbols
        .iter()
        .find(|s| s.symbol_short == "h")
        .expect("local symbol");
    assert_eq!(local.symbol_kind, "value");

    let helper = symbols
        .iter()
        .find(|s| s.symbol_short == "helper")
        .expect("closure-owned fn");
    assert_eq!(helper.module_path, "hex::decode::{{closure#0}}");
    assert!(
        helper
            .symbol_id
            .starts_with("hex::decode::{{closure#0}}::helper")
    );

    assert_eq!(symbols.len(), 11);
    for s in &symbols {
        assert!(!s.symbol_kind.is_empty(), "empty kind for {}", s.symbol_id);
        assert_ne!(s.symbol_kind, "unknown", "unknown kind for {}", s.symbol_id);
        assert!(
            !s.symbol_id.trim_end().ends_with("::"),
            "symbol_id ends with `::`: {}",
            s.symbol_id
        );
        assert!(
            !s.module_path.trim_end().ends_with("::"),
            "module_path ends with `::`: {}",
            s.module_path
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 4. Diagnostic normalization (REQ-RUST-257.1 A)
// ---------------------------------------------------------------------------------------------

fn diag_line(file: &str, sev_and_code: &str, line: u32, col: u32, msg: &str) -> String {
    format!(
        "at crate hex, file /tmp/fake-hex/{file}: {sev_and_code} from LineCol {{ line: {line}, col: {col} }} to LineCol {{ line: {line}, col: {} }}: {msg}",
        col + 3
    )
}

#[test]
fn test_ra_lint_inactive_code_is_normalized() {
    let ws = Path::new("/tmp/fake-hex");
    let line = diag_line(
        "src/lib.rs",
        r#"WeakWarning RaLint("inactive_code", WeakWarning)"#,
        154,
        1,
        "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled",
    );
    let d = parse_ra_diagnostic_line(&line, ws).expect("parsed");
    assert_eq!(d.code, "inactive_code");
    assert_eq!(d.code_source, "ra_lint");
    assert_eq!(d.severity, V2RaDiagnosticSeverity::WeakWarning);
    assert_eq!(
        d.severity_rank,
        V2RaDiagnosticSeverity::WeakWarning.severity_rank()
    );
    assert_eq!(d.severity_rank, 2);
    assert_eq!(d.file_path, "src/lib.rs");
    assert_eq!((d.line_start, d.col_start), (155, 2));
    assert!(!d.code.contains('('), "raw Debug code leaked: {}", d.code);

    let all = parse_ra_diagnostics_output(&line, ws);
    assert_eq!(all, vec![d]);
}

#[test]
fn test_other_code_sources_are_normalized() {
    let ws = Path::new("/tmp/fake-hex");
    let parse = |sev_and_code: &str| {
        parse_ra_diagnostic_line(&diag_line("src/lib.rs", sev_and_code, 9, 0, "msg"), ws)
            .unwrap_or_else(|| panic!("unparsed: {sev_and_code}"))
    };

    let d = parse(r#"Warning RustcLint("dead_code", Warning)"#);
    assert_eq!(
        (d.code.as_str(), d.code_source.as_str()),
        ("dead_code", "rustc_lint")
    );
    assert_eq!(
        (d.severity, d.severity_rank),
        (V2RaDiagnosticSeverity::Warning, 1)
    );

    let d = parse(r#"Warning Clippy("needless_return", Warning)"#);
    assert_eq!(d.code_source, "clippy");
    assert_eq!(d.code, "clippy::needless_return");
    assert_eq!(d.severity_rank, 1);

    let d = parse("Error SyntaxError");
    assert_eq!(
        (d.code.as_str(), d.code_source.as_str()),
        ("syntax_error", "syntax_error")
    );
    assert_eq!(
        (d.severity, d.severity_rank),
        (V2RaDiagnosticSeverity::Error, 0)
    );

    let d = parse(r#"Error RustcHardError("E0382")"#);
    assert_eq!(
        (d.code.as_str(), d.code_source.as_str()),
        ("E0382", "rustc_error")
    );
    assert_eq!(d.severity_rank, 0);

    let d = parse("Error E0382");
    assert_eq!(
        (d.code.as_str(), d.code_source.as_str()),
        ("E0382", "rustc_error")
    );

    // Codeless diagnostics store an empty code instead of repeating the severity word.
    let d = parse("Error");
    assert_eq!(d.code, "");
    assert_eq!(d.severity, V2RaDiagnosticSeverity::Error);
    let d = parse("Warning Warning");
    assert_eq!(d.code, "");
    assert_eq!(d.severity, V2RaDiagnosticSeverity::Warning);

    for d in [
        parse(r#"Hint RaLint("unused_variables", Hint)"#),
        parse(r#"Warning RustcLint("dead_code", Warning)"#),
        parse("Error SyntaxError"),
    ] {
        assert_eq!(d.severity_rank, d.severity.severity_rank());
        assert!(
            !d.code.contains('(') && !d.code.contains('"'),
            "raw code: {}",
            d.code
        );
    }
}

#[test]
fn test_unknown_severity_is_preserved_not_mapped_to_hint() {
    let ws = Path::new("/tmp/fake-hex");
    for label in ["Allow", "Fatal", "Note"] {
        let line = diag_line(
            "src/lib.rs",
            &format!(r#"{label} RaLint("mystery_lint", {label})"#),
            3,
            0,
            "msg",
        );
        let d = parse_ra_diagnostic_line(&line, ws).expect("parsed");
        assert_eq!(d.severity, V2RaDiagnosticSeverity::Unknown, "label {label}");
        assert_ne!(d.severity, V2RaDiagnosticSeverity::Hint);
        assert_eq!(d.severity.as_str(), "unknown");
        assert_eq!(
            d.severity_rank,
            V2RaDiagnosticSeverity::Unknown.severity_rank()
        );
        assert!(d.severity_rank > V2RaDiagnosticSeverity::Hint.severity_rank());
        assert_eq!(
            (d.code.as_str(), d.code_source.as_str()),
            ("mystery_lint", "ra_lint")
        );
    }
}

#[test]
fn test_non_diagnostic_lines_are_rejected() {
    let ws = Path::new("/tmp/fake-hex");
    assert!(parse_ra_diagnostic_line("processing crate: hex, module: src/lib.rs", ws).is_none());
    assert!(parse_ra_diagnostic_line("", ws).is_none());
    assert!(parse_ra_diagnostic_line("diagnostic scan complete", ws).is_none());
}

#[test]
fn test_diagnostics_sorted_by_rank_file_line_col_code() {
    let ws = Path::new("/tmp/fake-hex");
    let lines = [
        diag_line(
            "src/b.rs",
            r#"Bogus RaLint("zzz", Bogus)"#,
            0,
            0,
            "unknown sev",
        ),
        diag_line(
            "src/a.rs",
            r#"Hint RaLint("unused_variables", Hint)"#,
            0,
            0,
            "hint",
        ),
        diag_line(
            "src/a.rs",
            r#"WeakWarning RaLint("inactive_code", WeakWarning)"#,
            0,
            0,
            "weak",
        ),
        diag_line(
            "src/b.rs",
            r#"Warning RustcLint("dead_code", Warning)"#,
            4,
            2,
            "w3",
        ),
        diag_line(
            "src/b.rs",
            r#"Warning RustcLint("dead_code", Warning)"#,
            4,
            0,
            "w2",
        ),
        diag_line(
            "src/b.rs",
            r#"Warning Clippy("needless_return", Warning)"#,
            4,
            0,
            "w1",
        ),
        diag_line(
            "src/a.rs",
            r#"Warning RustcLint("unused_mut", Warning)"#,
            90,
            0,
            "w0",
        ),
        diag_line(
            "src/z.rs",
            r#"Error RustcHardError("E0382")"#,
            7,
            0,
            "use of moved value",
        ),
        diag_line("src/a.rs", "Error SyntaxError", 50, 0, "expected SEMICOLON"),
        diag_line(
            "src/a.rs",
            r#"Error RustcHardError("E0382")"#,
            50,
            0,
            "use of moved value",
        ),
    ];
    let forward = lines.join("\n");
    let reversed = lines.iter().rev().cloned().collect::<Vec<_>>().join("\n");

    let diags = parse_ra_diagnostics_output(&forward, ws);
    let keys: Vec<(u8, &str, u32, u32, &str)> = diags
        .iter()
        .map(|d| {
            (
                d.severity_rank,
                d.file_path.as_str(),
                d.line_start,
                d.col_start,
                d.code.as_str(),
            )
        })
        .collect();
    let unknown_rank = V2RaDiagnosticSeverity::Unknown.severity_rank();
    assert_eq!(
        keys,
        vec![
            (0, "src/a.rs", 51, 1, "E0382"),
            (0, "src/a.rs", 51, 1, "syntax_error"),
            (0, "src/z.rs", 8, 1, "E0382"),
            (1, "src/a.rs", 91, 1, "unused_mut"),
            (1, "src/b.rs", 5, 1, "clippy::needless_return"),
            (1, "src/b.rs", 5, 1, "dead_code"),
            (1, "src/b.rs", 5, 3, "dead_code"),
            (2, "src/a.rs", 1, 1, "inactive_code"),
            (3, "src/a.rs", 1, 1, "unused_variables"),
            (unknown_rank, "src/b.rs", 1, 1, "zzz"),
        ]
    );
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);

    // Input order must not matter, and duplicates collapse.
    assert_eq!(parse_ra_diagnostics_output(&reversed, ws), diags);
    let doubled = format!("{forward}\n{forward}");
    assert_eq!(parse_ra_diagnostics_output(&doubled, ws), diags);
}

#[test]
fn test_multiline_messages_survive_normalization() {
    let ws = Path::new("/tmp/fake-hex");
    let out = [
        "processing crate: hex, module: /tmp/fake-hex/src/lib.rs".to_string(),
        diag_line(
            "src/lib.rs",
            r#"Error RustcHardError("E0282")"#,
            221,
            31,
            "type annotations needed",
        ),
        "full type: `Result<{unknown}, {unknown}>`".to_string(),
        String::new(),
        "diagnostic scan complete".to_string(),
    ]
    .join("\n");
    let diags = parse_ra_diagnostics_output(&out, ws);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "E0282");
    assert_eq!(
        diags[0].message,
        "type annotations needed\nfull type: `Result<{unknown}, {unknown}>`"
    );
    assert_eq!(diags[0].evidence_source, "rust_analyzer");
}
