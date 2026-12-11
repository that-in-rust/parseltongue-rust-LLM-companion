# Understanding Rust syntax

**110 fixed spellings and 351 named grammar productions** in the Rust 1.100.0 Reference. The 110 spellings comprise **52 punctuation and delimiter symbols** plus **58 keyword spellings**. Of the 351 productions, **269 describe syntax** and **82 describe the lexer**. Within syntax, the Reference devotes **29 productions** to patterns in the narrower Rust sense of matching and destructuring.

Rust has arbitrarily many valid programs, identifiers and combinations of syntax. The count here uses each distinct name in the Reference grammar summary once. For example, `RangeExpression` is one production with six named forms. A symbol such as `&` has one spelling and several grammatical roles. These two inventories overlap. Library idioms compose these forms, and user-defined macros can introduce additional input languages. The Rust Book teaches how to use the language. The versioned Reference supplies the auditable list and the edition rules. [Grammar](https://doc.rust-lang.org/1.100.0/reference/grammar.html) · [Syntax index](https://doc.rust-lang.org/1.100.0/reference/syntax-index.html) · [Reference repository](https://github.com/rust-lang/reference) · [Book](https://doc.rust-lang.org/1.100.0/book/)

## How to read a score

**Files** counts source files with at least one detection. **Score** is the percentage of the 994 sampled files, rounded to the nearest integer with a minimum of 1. Use the Files column to distinguish a zero from a rare observation. Repeating a form 1,000 times in one file still earns one file hit. Rows can match the same file.

For example, 270 files contain the `?` token (27/100), and 208 have a parsed `expr?` (21/100). For a concrete example, bytes uses `?` in `self.try_get_u32()?` and uses the same spelling in `T: BufMut + ?Sized`. Only the former propagates a failure. The token can also appear in macro repetitions. Similarly, `union` occurs in 17 files and just three have a parsed union declaration. [Propagation in bytes](https://github.com/tokio-rs/bytes/blob/19d1427c971f6b619356966163459e43f797de2f/src/buf/buf_impl.rs#L2185) · [Relaxed bound in bytes](https://github.com/tokio-rs/bytes/blob/19d1427c971f6b619356966163459e43f797de2f/src/buf/buf_mut.rs#L1477)

The corpus spans async I/O, OS bindings, parsing, data structures and macros. Tokio and rustix account for 670 of the 994 files. Scores describe how often you encounter a form when opening a file in **this corpus**. Application code, a crate-weighted sample, or newer edition-2024 code can give a different ranking. [Corpus and measurement details](#corpus-and-measurement)

## Find a form

- [Common combinations](#common-combinations) covers familiar spellings such as `if let`, `let … else`, `async fn` and turbofish.
- [Symbol inventory](#symbol-inventory) covers punctuation, delimiters, strict keywords, reserved keywords and weak keywords.
- The grammar inventory is grouped by the Reference sections below. Each production name opens its exact grammar rule.

| Grammar section | Unique productions |
|---|---:|
| [Items](#items) | 55 |
| [Statements](#statements) | 3 |
| [Expressions](#expressions) | 75 |
| [Patterns](#patterns) | 29 |
| [Types](#types) | 21 |
| [Paths](#paths) | 17 |
| [Bounds and lifetimes](#bounds-and-lifetimes) | 9 |
| [Macros](#macros) | 14 |
| [Attributes](#attributes) | 18 |
| [Conditional compilation](#conditional-compilation) | 12 |
| [Inline assembly](#inline-assembly) | 16 |
| [Lexical grammar](#lexical-grammar) | 82 |
| **Total** | **351** |

## Common combinations

These rows index familiar combinations of grammar rules. Each row measures the particular combination shown. For example, the function rule covers all functions, while the `async fn` row requires the async qualifier. These combinations add no entries to the production total.

| Form | Grammar entry | Files | Score |
|---|---|---:|---:|
| `pub(crate)` | [`Visibility`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Visibility) | 506 | 51 |
| `&'a mut T or &mut T` | [`ReferenceType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ReferenceType) | 385 | 39 |
| `let mut x = …` | [`LetStatement`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetStatement) | 319 | 32 |
| `#[derive(…)]` | [`OuterAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OuterAttribute) | 285 | 29 |
| `&mut value` | [`BorrowExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BorrowExpression) | 238 | 24 |
| `path::<T> or method::<T>` | [`GenericArgs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgs) | 199 | 20 |
| `if let PAT = value` | [`IfExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IfExpression) | 198 | 20 |
| `unsafe fn f(…)` | [`ItemSafety`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ItemSafety) | 179 | 18 |
| `use path::*` | [`UseTree`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseTree) | 178 | 18 |
| `#[test]` | [`OuterAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OuterAttribute) | 172 | 17 |
| `use path as alias` | [`UseTree`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseTree) | 132 | 13 |
| `const fn f(…)` | [`FunctionQualifiers`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionQualifiers) | 93 | 9 |
| `move \|x\| …` | [`ClosureExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClosureExpression) | 76 | 8 |
| `async fn f(…)` | [`FunctionQualifiers`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionQualifiers) | 74 | 7 |
| `unsafe impl Trait for T` | [`TraitImpl`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TraitImpl) | 68 | 7 |
| `A \| B in a pattern` | [`Pattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Pattern) | 48 | 5 |
| `while let PAT = value` | [`PredicateLoopExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PredicateLoopExpression) | 43 | 4 |
| `[value; count]` | [`ArrayElements`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ArrayElements) | 40 | 4 |
| `async move { … }` | [`AsyncBlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsyncBlockExpression) | 13 | 1 |
| `binding @ pattern` | [`IdentifierPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IdentifierPattern) | 10 | 1 |
| `unsafe trait Trait` | [`Trait`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Trait) | 6 | 1 |
| `let PAT = value else { … };` | [`LetStatement`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetStatement) | 2 | 1 |
| `if/while let PAT = value && cond` | [`LetChain`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetChain) | 0 | 1 |
| `async \|x\| …` | [`ClosureExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClosureExpression) | 0 | 1 |
| `&raw const place or &raw mut place` | [`BorrowExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BorrowExpression) | 0 | 1 |

## Symbol inventory

A symbol here is a spelling in the Reference’s `PUNCTUATION` production, including six individual delimiters. The expanded total also includes the three keyword lists. The Reference classifies `_` as strict and `'static` as weak. Literal quotes, lifetime apostrophes and comment openers belong to lexical productions. Delimited, multi-token forms such as `#[…]` appear in the grammar inventory. [Tokens](https://doc.rust-lang.org/1.100.0/reference/tokens.html) · [Keywords and editions](https://doc.rust-lang.org/1.100.0/reference/keywords.html)

Symbol frequencies count lexical spellings across all source, including macro input. Adjacent punctuation is grouped longest-first, so `>>` may close two nested type arguments as well as spell a right shift. Keyword spelling counts exclude raw identifiers like `r#type`, literal contents and comments. A reserved word can appear in a macro matcher and a weak keyword can be an ordinary name. The edition determines which uses are legal.

### Punctuation and delimiters (52)

| Spelling | Uses | Files | Score |
|---|---|---:|---:|
| `(` | Open a group, tuple, parameter list or call | 975 | 98 |
| `)` | Close a group, tuple, parameter list or call | 975 | 98 |
| `;` | terminator for various items and statements, array expressions, array types | 974 | 98 |
| `::` | path separator | 892 | 90 |
| `,` | various separators | 891 | 90 |
| `{` | Open a block, field list or token tree | 891 | 90 |
| `}` | Close a block, field list or token tree | 891 | 90 |
| `[` | Open an array, slice, index or attribute | 850 | 86 |
| `]` | Close an array, slice, index or attribute | 850 | 86 |
| `:` | various separators | 839 | 84 |
| `=` | assignment, let statements, attributes, various type definitions | 823 | 83 |
| `#` | Attribute marker and macro input. The lexical count excludes hashes inside literals. | 801 | 81 |
| `->` | functions, closures, function pointer type | 750 | 75 |
| `.` | field access, tuple index, method calls, await expressions | 737 | 74 |
| `<` | less than, generics, paths, use bounds | 726 | 73 |
| `>` | greater than, generics, paths, use bounds | 723 | 73 |
| `&` | bitwise and logical AND, borrow, references, reference patterns | 694 | 70 |
| `!` | bitwise and logical NOT, macro calls, inner attributes, never type, negative impls | 687 | 69 |
| `*` | multiplication, dereference, raw pointers, macro Kleene matcher, glob imports | 483 | 49 |
| `=>` | match arms, macros | 382 | 38 |
| `\|` | bitwise and logical OR, closures, or patterns, if let, while let | 340 | 34 |
| `>>` | shift right, nested generics | 332 | 33 |
| `+` | addition, trait bounds, macro Kleene matcher | 286 | 29 |
| `==` | equal | 278 | 28 |
| `?` | try propagation expressions, relaxed trait bounds, macro Kleene matcher | 270 | 27 |
| `\|\|` | lazy OR, closures | 224 | 23 |
| `..` | range expressions, struct expressions, rest pattern, range patterns, struct patterns | 189 | 19 |
| `-` | subtraction, negation | 151 | 15 |
| `&&` | lazy AND, borrow, references, reference patterns | 130 | 13 |
| `!=` | not equal | 125 | 13 |
| `+=` | addition assignment | 97 | 10 |
| `<=` | less than or equal to | 91 | 9 |
| `>=` | greater than or equal to, generics | 85 | 9 |
| `$` | macros | 81 | 8 |
| `<<` | shift left, nested generics | 66 | 7 |
| `-=` | subtraction assignment | 46 | 5 |
| `/` | division | 46 | 5 |
| `%` | remainder | 43 | 4 |
| `\|=` | bitwise OR assignment | 33 | 3 |
| `..=` | inclusive range expressions, range patterns | 32 | 3 |
| `@` | subpattern binding | 20 | 2 |
| `&=` | bitwise AND assignment | 17 | 2 |
| `^` | bitwise and logical XOR | 14 | 1 |
| `*=` | multiplication assignment | 9 | 1 |
| `<<=` | shift left assignment | 9 | 1 |
| `^=` | bitwise XOR assignment | 8 | 1 |
| `...` | variadic functions, range patterns | 7 | 1 |
| `/=` | division assignment | 5 | 1 |
| `>>=` | shift right assignment, nested generics | 4 | 1 |
| `%=` | remainder assignment | 3 | 1 |
| `<-` | Legacy single token, usable in macro input | 2 | 1 |
| `~` | Legacy token, usable in macro input | 2 | 1 |

### Strict keywords (39)

| Spelling | Uses | Files | Score |
|---|---|---:|---:|
| `pub` | visibility | 919 | 92 |
| `crate` | extern crate, visibility, paths | 886 | 89 |
| `use` | use items, use bounds | 858 | 86 |
| `fn` | functions, function pointer types | 791 | 80 |
| `mut` | borrow expressions, identifier patterns, reference patterns, struct patterns, reference types, raw pointer types, self parameters, static items | 617 | 62 |
| `let` | let statements, if let patterns | 608 | 61 |
| `impl` | inherent impls, trait impls, impl trait types, anonymous type parameters | 580 | 58 |
| `self` | extern crate, self parameters, visibility, self paths | 566 | 57 |
| `struct` | structs | 511 | 51 |
| `for` | trait implementations, iterator loops, higher-ranked trait bounds | 492 | 49 |
| `if` | if expressions, match guards | 424 | 43 |
| `_` | Wildcard, type or const placeholder, or ignored assignment target | 416 | 42 |
| `Self` | Self type paths, use bounds | 396 | 40 |
| `as` | extern crate, use declarations, type cast expressions, qualified paths | 365 | 37 |
| `mod` | modules | 347 | 35 |
| `super` | super paths, visibility | 347 | 35 |
| `const` | const functions, const items, const generics, const blocks, raw borrow operator, raw pointer type, const assembly operands | 336 | 34 |
| `unsafe` | unsafe blocks, unsafe attributes, unsafe modules, unsafe functions, unsafe external blocks, unsafe external functions, unsafe external statics, unsafe traits, unsafe trait implementations | 332 | 33 |
| `match` | match expressions | 329 | 33 |
| `else` | let statements, if expressions | 299 | 30 |
| `return` | return expressions | 291 | 29 |
| `type` | type aliases | 250 | 25 |
| `false` | Boolean literal or configuration predicate | 218 | 22 |
| `true` | Boolean literal or configuration predicate | 212 | 21 |
| `where` | where clauses | 210 | 21 |
| `in` | visibility, iterator loops, assembly operands | 199 | 20 |
| `enum` | enumerations | 161 | 16 |
| `async` | async functions, async blocks, async closures | 108 | 11 |
| `while` | predicate loops | 106 | 11 |
| `await` | await expressions | 100 | 10 |
| `trait` | trait items | 96 | 10 |
| `loop` | infinite loops | 92 | 9 |
| `move` | closure expressions, async blocks | 89 | 9 |
| `break` | break expressions | 64 | 6 |
| `static` | Static item or static item in an extern block | 52 | 5 |
| `ref` | identifier patterns, struct patterns | 48 | 5 |
| `continue` | continue expressions | 46 | 5 |
| `dyn` | trait objects | 37 | 4 |
| `extern` | extern crate, extern function qualifier, external blocks, extern function pointer types | 24 | 2 |

### Reserved keywords (14)

| Spelling | Uses | Files | Score |
|---|---|---:|---:|
| `try` | reserved keyword | 5 | 1 |
| `macro` | reserved keyword | 3 | 1 |
| `become` | reserved keyword | 2 | 1 |
| `box` | reserved keyword | 2 | 1 |
| `gen` | reserved keyword | 2 | 1 |
| `yield` | reserved keyword | 2 | 1 |
| `abstract` | reserved keyword | 1 | 1 |
| `do` | reserved keyword | 1 | 1 |
| `final` | reserved keyword | 1 | 1 |
| `override` | reserved keyword | 1 | 1 |
| `priv` | reserved keyword | 1 | 1 |
| `typeof` | reserved keyword | 1 | 1 |
| `unsized` | reserved keyword | 1 | 1 |
| `virtual` | reserved keyword | 1 | 1 |

### Weak keywords (5)

| Spelling | Uses | Files | Score |
|---|---|---:|---:|
| `'static` | Static lifetime | 149 | 15 |
| `macro_rules` | macros by example | 88 | 9 |
| `raw` | Raw borrow or raw assembly option. Also an ordinary name in other contexts. | 66 | 7 |
| `union` | union items | 17 | 2 |
| `safe` | external block functions, external block statics | 1 | 1 |

## Grammar inventory

Examples are Rust fragments or descriptions of lexical characters. An ellipsis marks omitted code except where the rule itself specifies `...`. The lexer section includes reserved forms and end-of-input because both appear in the published grammar. For each production, **Files** and **Score** are estimates from lexical or syntax-tree evidence. A file can contribute to both a parent rule and any number of its children. See the measurement notes for the treatment of helpers, opaque macro input and ambiguous patterns.

### Items

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Item`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Item) | `a declaration such as fn run() {}` | 989 | 99 |
| [`VisItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-VisItem) | `an item such as pub struct Meter;` | 959 | 96 |
| [`Visibility`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Visibility) | `pub(crate) or pub(in crate::parser)` | 876 | 88 |
| [`UseDeclaration`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseDeclaration) | `use std::io::{self, Read};` | 839 | 84 |
| [`UseTree`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseTree) | `std::io::{self, Read as Reader}` | 839 | 84 |
| [`Function`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Function) | `fn double(x: u32) -> u32 { x * 2 }` | 768 | 77 |
| [`FunctionParameters`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionParameters) | `&self, x: T` | 731 | 74 |
| [`FunctionReturnType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionReturnType) | `-> Result<(), Error>` | 728 | 73 |
| [`FunctionParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionParam) | `x: u32` | 710 | 71 |
| [`FunctionParamPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionParamPattern) | `(x, y): (i32, i32)` | 710 | 71 |
| [`AssociatedItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AssociatedItem) | `fn run(&self); inside a trait` | 531 | 53 |
| [`Implementation`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Implementation) | `impl Meter { ... } or impl Read for Meter { ... }` | 530 | 53 |
| [`SelfParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SelfParam) | `&mut self or self: Box<Self>` | 508 | 51 |
| [`ShorthandSelf`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ShorthandSelf) | `&mut self` | 479 | 48 |
| [`GenericParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericParam) | `T: Read` | 429 | 43 |
| [`GenericParams`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericParams) | `<'a, T, const N: usize>` | 429 | 43 |
| [`Struct`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Struct) | `struct Point { x: i32 }` | 424 | 43 |
| [`TraitImpl`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TraitImpl) | `impl Default for Meter { ... }` | 421 | 42 |
| [`InherentImpl`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-InherentImpl) | `impl Meter { fn get(&self) {} }` | 412 | 41 |
| [`TypeParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeParam) | `T: Read` | 384 | 39 |
| [`StructStruct`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructStruct) | `struct Point { x: i32 } or struct Unit;` | 361 | 36 |
| [`StructField`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructField) | `pub x: i32` | 342 | 34 |
| [`StructFields`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructFields) | `x: i32, y: i32` | 342 | 34 |
| [`Module`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Module) | `mod parser; or mod parser { ... }` | 331 | 33 |
| [`MacroItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroItem) | `macro_rules! m { () => {} }` | 306 | 31 |
| [`FunctionQualifiers`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionQualifiers) | `const or unsafe extern "C" before fn` | 288 | 29 |
| [`TypeAlias`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeAlias) | `type Bytes = Vec<u8>;` | 237 | 24 |
| [`TupleField`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleField) | `pub u64 in struct Count(pub u64);` | 193 | 19 |
| [`TupleFields`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleFields) | `i32, i32 in struct Pair(i32, i32);` | 193 | 19 |
| [`LifetimeParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LifetimeParam) | `'a: 'b` | 190 | 19 |
| [`ConstantItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConstantItem) | `const BUFFER: usize = 64;` | 189 | 19 |
| [`TypeBoundWhereClauseItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeBoundWhereClauseItem) | `T::Item: Debug` | 189 | 19 |
| [`WhereClause`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-WhereClause) | `where T: Read, U: Write` | 189 | 19 |
| [`WhereClauseItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-WhereClauseItem) | `T: Read` | 189 | 19 |
| [`ItemSafety`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ItemSafety) | `safe or unsafe on an item` | 179 | 18 |
| [`Enumeration`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Enumeration) | `enum Mode { Read, Write }` | 145 | 15 |
| [`EnumVariant`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EnumVariant) | `Write` | 143 | 14 |
| [`EnumVariants`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EnumVariants) | `Read, Write` | 143 | 14 |
| [`TupleStruct`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleStruct) | `struct Count(u64);` | 136 | 14 |
| [`Trait`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Trait) | `trait Read { fn read(&self); }` | 88 | 9 |
| [`TypedSelf`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypedSelf) | `self: Box<Self>` | 81 | 8 |
| [`EnumVariantTuple`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EnumVariantTuple) | `Data(u8)` | 78 | 8 |
| [`StaticItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StaticItem) | `static COUNT: usize = 0;` | 35 | 4 |
| [`EnumVariantDiscriminant`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EnumVariantDiscriminant) | `Read = 1` | 33 | 3 |
| [`EnumVariantStruct`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EnumVariantStruct) | `Error { code: u8 }` | 17 | 2 |
| [`Crate`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Crate) | `a lib.rs or main.rs entry point` | 12 | 1 |
| [`ConstParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConstParam) | `const N: usize` | 11 | 1 |
| [`Abi`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Abi) | `"C" in extern "C"` | 10 | 1 |
| [`CrateRef`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CrateRef) | `alloc in extern crate alloc;` | 9 | 1 |
| [`ExternCrate`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExternCrate) | `extern crate alloc;` | 9 | 1 |
| [`ExternBlock`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExternBlock) | `unsafe extern "C" { fn tick(); }` | 7 | 1 |
| [`ExternalItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExternalItem) | `fn tick(); inside an extern block` | 7 | 1 |
| [`AsClause`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsClause) | `as alloc2 in extern crate alloc as alloc2;` | 3 | 1 |
| [`Union`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Union) | `union Bits { n: u32, f: f32 }` | 3 | 1 |
| [`LifetimeWhereClauseItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LifetimeWhereClauseItem) | `'a: 'b` | 1 | 1 |

### Statements

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Statement`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Statement) | `let x = f();` | 737 | 74 |
| [`ExpressionStatement`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExpressionStatement) | `process(x);` | 639 | 64 |
| [`LetStatement`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetStatement) | `let Some(x) = input else { return };` | 578 | 58 |

### Expressions

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Expression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Expression) | `value + 1` | 805 | 81 |
| [`ExpressionWithoutBlock`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExpressionWithoutBlock) | `f(x)` | 804 | 81 |
| [`ExpressionWithoutBlockNoAttrs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExpressionWithoutBlockNoAttrs) | `f(x)` | 804 | 81 |
| [`PathExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PathExpression) | `crate::module::VALUE` | 781 | 79 |
| [`BlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BlockExpression) | `{ let x = 1; x + 1 }` | 765 | 77 |
| [`BlockExpressionNoInnerAttributes`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BlockExpressionNoInnerAttributes) | `{ x + 1 }` | 765 | 77 |
| [`ExpressionWithBlock`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExpressionWithBlock) | `if ok { run() }` | 765 | 77 |
| [`ExpressionWithBlockNoAttrs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExpressionWithBlockNoAttrs) | `if ok { run() }` | 765 | 77 |
| [`Statements`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Statements) | `let x = 1; x + 1 inside a block` | 765 | 77 |
| [`CallParams`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CallParams) | `buf, offset in decode(buf, offset)` | 723 | 73 |
| [`CallExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CallExpression) | `decode(input)` | 714 | 72 |
| [`MethodCallExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MethodCallExpression) | `reader.read(buf)` | 682 | 69 |
| [`OperatorExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OperatorExpression) | `a + b, *ptr, or expr?` | 622 | 63 |
| [`LiteralExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LiteralExpression) | `42, "ok", or false` | 543 | 55 |
| [`ExcludedConditions`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExcludedConditions) | `e.g. an unparenthesized assignment excluded as a chain operand` | 487 | 49 |
| [`FieldExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FieldExpression) | `point.x` | 449 | 45 |
| [`BorrowExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BorrowExpression) | `&value, &mut value, or &raw const place` | 433 | 44 |
| [`Conditions`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Conditions) | `ready or let Some(x) = value` | 409 | 41 |
| [`IfExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IfExpression) | `if ready { a } else { b }` | 400 | 40 |
| [`StructExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructExpression) | `Point { x, y: 0 }` | 396 | 40 |
| [`StructExprField`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructExprField) | `x or y: 0` | 393 | 40 |
| [`StructExprFields`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructExprFields) | `x, y: 0` | 393 | 40 |
| [`Scrutinee`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Scrutinee) | `x in match x { ... }` | 368 | 37 |
| [`ExcludedMatchConditions`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExcludedMatchConditions) | `e.g. an unparenthesized assignment excluded from a guard chain` | 343 | 35 |
| [`ClosureExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClosureExpression) | `move \|x\| x + 1` | 341 | 34 |
| [`ComparisonExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ComparisonExpression) | `a <= b` | 319 | 32 |
| [`MatchArm`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchArm) | `Some(x) in Some(x) => x` | 311 | 31 |
| [`MatchArms`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchArms) | `Some(x) => x, None => 0` | 311 | 31 |
| [`MatchExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchExpression) | `match x { Some(v) => v, None => 0 }` | 311 | 31 |
| [`TupleExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleExpression) | `(x, y) or ()` | 306 | 31 |
| [`ClosureParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClosureParam) | `x: i32 in \|x: i32\| ...` | 288 | 29 |
| [`ClosureParameters`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClosureParameters) | `x: i32, y in \|x: i32, y\| ...` | 288 | 29 |
| [`ReturnExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ReturnExpression) | `return Ok(value)` | 275 | 28 |
| [`AssignmentExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AssignmentExpression) | `slot = value` | 261 | 26 |
| [`UnsafeBlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UnsafeBlockExpression) | `unsafe { *ptr }` | 256 | 26 |
| [`DereferenceExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DereferenceExpression) | `*ptr` | 248 | 25 |
| [`LoopExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LoopExpression) | `loop { ... } or for x in xs { ... }` | 247 | 25 |
| [`TypeCastExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeCastExpression) | `n as u64` | 242 | 24 |
| [`ArithmeticOrLogicalExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ArithmeticOrLogicalExpression) | `a + b, a & b, or a << b` | 217 | 22 |
| [`GroupedExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GroupedExpression) | `(a + b)` | 211 | 21 |
| [`LetChain`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetChain) | `if let Some(x) = opt && x > 0 { ... }` | 208 | 21 |
| [`LetChainCondition`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LetChainCondition) | `let Some(x) = opt` | 208 | 21 |
| [`TryPropagationExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TryPropagationExpression) | `read()?` | 208 | 21 |
| [`TupleElements`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleElements) | `x, y in (x, y)` | 189 | 19 |
| [`NegationExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-NegationExpression) | `-n or !ready` | 182 | 18 |
| [`IteratorLoopExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IteratorLoopExpression) | `for x in xs { use_it(x); }` | 167 | 17 |
| [`TupleIndexingExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleIndexingExpression) | `pair.0` | 164 | 16 |
| [`RangeExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeExpression) | `lo..hi` | 159 | 16 |
| [`IndexExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IndexExpression) | `buffer[i]` | 152 | 15 |
| [`LazyBooleanExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LazyBooleanExpression) | `ready && check()` | 138 | 14 |
| [`ArrayExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ArrayExpression) | `[a, b] or [0; 32]` | 123 | 12 |
| [`CompoundAssignmentExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CompoundAssignmentExpression) | `n += 1` | 123 | 12 |
| [`ArrayElements`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ArrayElements) | `a, b or 0; 32` | 107 | 11 |
| [`PredicateLoopExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PredicateLoopExpression) | `while ready { step(); }` | 101 | 10 |
| [`RangeExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeExpr) | `lo..hi` | 96 | 10 |
| [`AwaitExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AwaitExpression) | `read().await` | 90 | 9 |
| [`InfiniteLoopExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-InfiniteLoopExpression) | `loop { break 42; }` | 88 | 9 |
| [`BreakExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BreakExpression) | `break 'outer` | 60 | 6 |
| [`RangeToExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeToExpr) | `..hi` | 55 | 6 |
| [`MatchArmGuard`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchArmGuard) | `if *x > 0 in Some(x) if *x > 0 => ...` | 52 | 5 |
| [`MatchConditions`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchConditions) | `x > 0 in a match guard` | 52 | 5 |
| [`RangeFromExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeFromExpr) | `lo..` | 50 | 5 |
| [`ContinueExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ContinueExpression) | `continue 'outer` | 44 | 4 |
| [`RangeFullExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeFullExpr) | `..` | 31 | 3 |
| [`AsyncBlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsyncBlockExpression) | `async move { read().await }` | 30 | 3 |
| [`LoopLabel`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LoopLabel) | `'outer: in 'outer: loop { ... }` | 16 | 2 |
| [`StructBase`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructBase) | `..previous in Point { x, ..previous }` | 15 | 2 |
| [`RangeInclusiveExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeInclusiveExpr) | `lo..=hi` | 14 | 1 |
| [`RangeToInclusiveExpr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeToInclusiveExpr) | `..=hi` | 5 | 1 |
| [`UnderscoreExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UnderscoreExpression) | `_ = value;` | 2 | 1 |
| [`ConstBlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConstBlockExpression) | `const { 1 + 2 }` | 0 | 1 |
| [`LabelBlockExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LabelBlockExpression) | `'done: { break 'done 42; }` | 0 | 1 |
| [`MatchGuardChain`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchGuardChain) | `if let Some(x) = v && x > 0 in a guard` | 0 | 1 |
| [`MatchGuardCondition`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchGuardCondition) | `let Some(x) = v inside the guard chain` | 0 | 1 |
| [`MatchGuardScrutinee`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MatchGuardScrutinee) | `v in that guard's let pattern` | 0 | 1 |

### Patterns

The Reference syntax index groups matching syntax into 12 families covering literals, identifiers, wildcards, rest, ranges, references, structs, tuple structs, tuples, grouping, slices and paths. The grammar uses 29 productions to specify them, including range endpoints, field lists and alternation. For `A | B` and `x @ subpattern`, see the separately measured forms in [Common combinations](#common-combinations).

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Pattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Pattern) | `Some(1) \| None` | 747 | 75 |
| [`PatternNoTopAlt`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PatternNoTopAlt) | `Some(x)` | 747 | 75 |
| [`PatternWithoutModernRange`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PatternWithoutModernRange) | `Some(x)` | 747 | 75 |
| [`IdentifierPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IdentifierPattern) | `ref mut x or x @ Some(_)` | 743 | 75 |
| [`TupleStructItems`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleStructItems) | `x, y in Pair(x, y)` | 342 | 34 |
| [`TupleStructPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleStructPattern) | `Some(x)` | 342 | 34 |
| [`WildcardPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-WildcardPattern) | `_ in match value { _ => 0 }` | 293 | 29 |
| [`PathPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PathPattern) | `None or Mode::Read` | 245 | 25 |
| [`TuplePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TuplePattern) | `(x, _) or ()` | 228 | 23 |
| [`TuplePatternItems`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TuplePatternItems) | `x, _ in (x, _)` | 212 | 21 |
| [`LiteralPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LiteralPattern) | `42 or -1 in a pattern` | 51 | 5 |
| [`ReferencePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ReferencePattern) | `&Some(x)` | 44 | 4 |
| [`StructPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructPattern) | `Point { x, .. }` | 44 | 4 |
| [`StructPatternElements`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructPatternElements) | `x, .. in Point { x, .. }` | 44 | 4 |
| [`StructPatternField`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructPatternField) | `y: other` | 43 | 4 |
| [`StructPatternFields`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructPatternFields) | `x, y: other` | 43 | 4 |
| [`StructPatternEtCetera`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-StructPatternEtCetera) | `.. in Point { x, .. }` | 21 | 2 |
| [`ModernRangePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ModernRangePattern) | `1..=9` | 11 | 1 |
| [`RangePatternBound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangePatternBound) | `LIMIT in 0..=LIMIT` | 11 | 1 |
| [`RangeInclusivePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeInclusivePattern) | `1..=9` | 10 | 1 |
| [`RestPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RestPattern) | `.. in [head, ..]` | 10 | 1 |
| [`SlicePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SlicePattern) | `[first, .., last]` | 8 | 1 |
| [`SlicePatternItems`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SlicePatternItems) | `first, .., last` | 8 | 1 |
| [`GroupedPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GroupedPattern) | `(x) in pattern position` | 2 | 1 |
| [`RangeFromPattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeFromPattern) | `10..` | 2 | 1 |
| [`ObsoleteRangePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ObsoleteRangePattern) | `1...9 (legacy editions)` | 0 | 1 |
| [`RangeExclusivePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeExclusivePattern) | `1..9` | 0 | 1 |
| [`RangeToExclusivePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeToExclusivePattern) | `..10` | 0 | 1 |
| [`RangeToInclusivePattern`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RangeToInclusivePattern) | `..=10` | 0 | 1 |

### Types

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Type`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Type) | `Option<&'a str>` | 821 | 83 |
| [`TypeNoBounds`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeNoBounds) | `&'a str` | 821 | 83 |
| [`ReferenceType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ReferenceType) | `&'a mut [u8]` | 579 | 58 |
| [`TupleType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TupleType) | `(u8, bool), (u8,), or ()` | 384 | 39 |
| [`SliceType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SliceType) | `[u8] in &[u8]` | 222 | 22 |
| [`RawPointerType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RawPointerType) | `*const u8 or *mut u8` | 155 | 16 |
| [`InferredType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-InferredType) | `_ in let x: _ = 1;` | 115 | 12 |
| [`ImplTraitType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ImplTraitType) | `impl Iterator<Item = u8> + Send` | 111 | 11 |
| [`ImplTraitTypeOneBound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ImplTraitTypeOneBound) | `impl Debug` | 109 | 11 |
| [`ArrayType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ArrayType) | `[u8; 16]` | 77 | 8 |
| [`TraitObjectType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TraitObjectType) | `dyn Read + Send` | 32 | 3 |
| [`NeverType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-NeverType) | `! in fn abort() -> !` | 22 | 2 |
| [`TraitObjectTypeOneBound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TraitObjectTypeOneBound) | `dyn Read` | 18 | 2 |
| [`BareFunctionType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BareFunctionType) | `unsafe extern "C" fn(u32) -> i32` | 17 | 2 |
| [`FunctionParametersMaybeNamedVariadic`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionParametersMaybeNamedVariadic) | `u32, ... in extern "C" fn(u32, ...)` | 16 | 2 |
| [`MaybeNamedFunctionParameters`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MaybeNamedFunctionParameters) | `u32, bool in fn(u32, bool)` | 16 | 2 |
| [`MaybeNamedParam`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MaybeNamedParam) | `x: u32 or u32 in a function pointer` | 16 | 2 |
| [`BareFunctionReturnType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BareFunctionReturnType) | `-> i32 in fn(u32) -> i32` | 13 | 1 |
| [`FunctionTypeQualifiers`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FunctionTypeQualifiers) | `unsafe extern "C" before a function pointer's fn` | 7 | 1 |
| [`ParenthesizedType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ParenthesizedType) | `(u8) in type position` | 6 | 1 |
| [`MaybeNamedFunctionParametersVariadic`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MaybeNamedFunctionParametersVariadic) | `u32, ... in extern "C" fn(u32, ...)` | 0 | 1 |

### Paths

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`SimplePath`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SimplePath) | `crate::io::Read` | 914 | 92 |
| [`SimplePathSegment`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SimplePathSegment) | `io in crate::io::Read` | 914 | 92 |
| [`PathIdentSegment`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PathIdentSegment) | `self, Self, crate, super, or a name` | 828 | 83 |
| [`TypePath`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypePath) | `std::io::Result<T>` | 819 | 82 |
| [`TypePathSegment`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypePathSegment) | `Result<T>` | 819 | 82 |
| [`PathExprSegment`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PathExprSegment) | `read::<T> in a value path` | 781 | 79 |
| [`PathInExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PathInExpression) | `crate::parse::read` | 781 | 79 |
| [`GenericArgs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgs) | `<T, 4> or (u8) -> bool on Fn` | 687 | 69 |
| [`GenericArg`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArg) | `u8 in Vec<u8>` | 685 | 69 |
| [`GenericArgList`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgList) | `'a, T, 4` | 685 | 69 |
| [`TypeList`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TypeList) | `u8, u8 in Fn(u8, u8)` | 85 | 9 |
| [`GenericArgsBinding`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgsBinding) | `Item = u8 in Iterator<Item = u8>` | 66 | 7 |
| [`QualifiedPathType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-QualifiedPathType) | `<T as Read>` | 28 | 3 |
| [`QualifiedPathInExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-QualifiedPathInExpression) | `<T as Read>::read` | 16 | 2 |
| [`QualifiedPathInType`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-QualifiedPathInType) | `<T as Iterator>::Item` | 12 | 1 |
| [`GenericArgsConst`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgsConst) | `4 in Buffer<u8, 4>` | 6 | 1 |
| [`GenericArgsBounds`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-GenericArgsBounds) | `Item: Copy in Iterator<Item: Copy>` | 0 | 1 |

### Bounds and lifetimes

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Lifetime`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Lifetime) | `'a, 'static, or '_` | 469 | 47 |
| [`Bound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Bound) | `Send in Read + Send` | 359 | 36 |
| [`Bounds`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Bounds) | `Read + Send + 'a` | 359 | 36 |
| [`TraitBound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TraitBound) | `?Sized or for<'a> Fn(&'a str)` | 354 | 36 |
| [`ForLifetimes`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ForLifetimes) | `for<'a> Fn(&'a str)` | 4 | 1 |
| [`LifetimeBounds`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LifetimeBounds) | `'a + 'b` | 4 | 1 |
| [`UseBound`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseBound) | `use<'a, T> in impl Trait + use<'a, T>` | 0 | 1 |
| [`UseBoundGenericArg`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseBoundGenericArg) | `T in use<'a, T>` | 0 | 1 |
| [`UseBoundGenericArgs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UseBoundGenericArgs) | `<'a, T> in use<'a, T>` | 0 | 1 |

### Macros

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`DelimTokenTree`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DelimTokenTree) | `(a + b) inside a macro call` | 822 | 83 |
| [`TokenTree`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TokenTree) | `a token or nested group in a macro` | 818 | 82 |
| [`MacroInvocation`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroInvocation) | `vec![1, 2]` | 600 | 60 |
| [`MacroInvocationSemi`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroInvocationSemi) | `println!("ok");` | 506 | 51 |
| [`MacroMatcher`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroMatcher) | `($e:expr)` | 83 | 8 |
| [`MacroRule`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRule) | `($e:expr) => { $e }` | 83 | 8 |
| [`MacroRules`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRules) | `($e:expr) => { $e };` | 83 | 8 |
| [`MacroRulesDef`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRulesDef) | `{ ($e:expr) => { $e }; }` | 83 | 8 |
| [`MacroRulesDefinition`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRulesDefinition) | `macro_rules! id { ($e:expr) => { $e }; }` | 83 | 8 |
| [`MacroTranscriber`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroTranscriber) | `{ $e } on the right of =>` | 83 | 8 |
| [`MacroFragSpec`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroFragSpec) | `expr in $e:expr` | 76 | 8 |
| [`MacroMatch`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroMatch) | `$e:expr` | 76 | 8 |
| [`MacroRepOp`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRepOp) | `* in $($v:expr),*` | 42 | 4 |
| [`MacroRepSep`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MacroRepSep) | `, in $($v:expr),*` | 19 | 2 |

### Attributes

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`Attr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Attr) | `allow(dead_code)` | 754 | 76 |
| [`MetaItem`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaItem) | `feature = "json"` | 754 | 76 |
| [`OuterAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OuterAttribute) | `#[derive(Debug)]` | 735 | 74 |
| [`MetaWord`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaWord) | `test` | 724 | 73 |
| [`AttrInput`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AttrInput) | `(Debug) or = "docs"` | 681 | 69 |
| [`MetaItemInner`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaItemInner) | `unix in any(unix, windows)` | 680 | 68 |
| [`MetaSeq`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaSeq) | `unix, feature = "json"` | 680 | 68 |
| [`MetaListPaths`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaListPaths) | `derive(Debug, serde::Serialize)` | 567 | 57 |
| [`MetaListIdents`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaListIdents) | `allow(dead_code, unused_imports)` | 557 | 56 |
| [`MetaNameValueStr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaNameValueStr) | `path = "alt.rs"` | 452 | 45 |
| [`MetaListNameValueStr`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-MetaListNameValueStr) | `cfg(feature = "json")` | 416 | 42 |
| [`InlineAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-InlineAttribute) | `#[inline(always)]` | 317 | 32 |
| [`InnerAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-InnerAttribute) | `#![no_std]` | 184 | 19 |
| [`DeriveMacroAttributes`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DeriveMacroAttributes) | `attributes(wire)` | 1 | 1 |
| [`DeriveMacroName`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DeriveMacroName) | `Wire in proc_macro_derive(Wire)` | 1 | 1 |
| [`ProcMacroDeriveAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ProcMacroDeriveAttribute) | `#[proc_macro_derive(Wire, attributes(wire))]` | 1 | 1 |
| [`CollapseDebuginfoAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CollapseDebuginfoAttribute) | `#[collapse_debuginfo(yes)]` | 0 | 1 |
| [`CollapseDebuginfoOption`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CollapseDebuginfoOption) | `yes / no / external` | 0 | 1 |

### Conditional compilation

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`ConfigurationOption`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationOption) | `target_os = "linux"` | 538 | 54 |
| [`ConfigurationPredicate`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationPredicate) | `any(unix, windows)` | 538 | 54 |
| [`CfgAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgAttribute) | `#[cfg(unix)]` | 494 | 50 |
| [`ConfigurationNot`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationNot) | `not(test)` | 316 | 32 |
| [`ConfigurationPredicateList`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationPredicateList) | `unix, target_feature = "sse2"` | 265 | 27 |
| [`ConfigurationAny`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationAny) | `any(unix, windows)` | 201 | 20 |
| [`CfgAttrAttribute`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgAttrAttribute) | `#[cfg_attr(test, derive(Debug))]` | 195 | 20 |
| [`CfgAttrs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgAttrs) | `derive(Debug) in cfg_attr(test, derive(Debug))` | 195 | 20 |
| [`ConfigurationAll`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ConfigurationAll) | `all(unix, target_pointer_width = "64")` | 168 | 17 |
| [`CfgSelect`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgSelect) | `cfg_select! { unix => { 1 } _ => { 0 } }` | 0 | 1 |
| [`CfgSelectArms`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgSelectArms) | `unix => { 1 } _ => { 0 }` | 0 | 1 |
| [`CfgSelectConfigurationPredicate`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CfgSelectConfigurationPredicate) | `unix or _ in a cfg_select! arm` | 0 | 1 |

### Inline assembly

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`AsmArgs`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmArgs) | `"nop", options(nostack) inside asm!` | 14 | 1 |
| [`AsmAttrFormatString`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmAttrFormatString) | `an optionally attributed assembly template` | 14 | 1 |
| [`FormatString`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FormatString) | `"mov {dst}, {src}" in assembly` | 14 | 1 |
| [`AsmAttrOperand`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmAttrOperand) | `an optionally attributed assembly operand` | 13 | 1 |
| [`AsmOperand`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmOperand) | `in(reg) value` | 13 | 1 |
| [`AsmOption`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmOption) | `preserves_flags` | 13 | 1 |
| [`AsmOptions`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-AsmOptions) | `options(nomem, nostack)` | 13 | 1 |
| [`DirSpec`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DirSpec) | `in, out, or lateout` | 13 | 1 |
| [`DualDirSpec`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DualDirSpec) | `inout or inlateout` | 13 | 1 |
| [`DualDirSpecExpression`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DualDirSpecExpression) | `input => output inside an inout operand` | 13 | 1 |
| [`ExplicitRegister`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ExplicitRegister) | `"eax"` | 13 | 1 |
| [`RegOperand`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RegOperand) | `out(reg) result` | 13 | 1 |
| [`RegSpec`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RegSpec) | `reg or "eax"` | 13 | 1 |
| [`RegisterClass`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RegisterClass) | `reg` | 4 | 1 |
| [`ParamName`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ParamName) | `src in src = in(reg) value` | 2 | 1 |
| [`ClobberAbi`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ClobberAbi) | `clobber_abi("C")` | 0 | 1 |

### Lexical grammar

These 82 entries cover the lexical building blocks. A raw string delimiter, for instance, belongs here even though the quote itself is absent from the punctuation inventory.

| Production | Example or recognition cue | Files | Score |
|---|---|---:|---:|
| [`ASCII`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ASCII) | `A or U+0009` | 994 | 100 |
| [`CHAR`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CHAR) | `any Unicode scalar, such as λ` | 994 | 100 |
| [`EOF`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-EOF) | `end of source input` | 994 | 100 |
| [`LF`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LF) | `U+000A` | 994 | 100 |
| [`WHITESPACE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-WHITESPACE) | `space, tab, or newline` | 994 | 100 |
| [`IDENTIFIER`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IDENTIFIER) | `total_bytes or r#type` | 989 | 99 |
| [`IDENTIFIER_OR_KEYWORD`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-IDENTIFIER_OR_KEYWORD) | `count, café, async` | 989 | 99 |
| [`NON_KEYWORD_IDENTIFIER`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-NON_KEYWORD_IDENTIFIER) | `total_bytes` | 989 | 99 |
| [`PUNCTUATION`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-PUNCTUATION) | `:: or ->` | 989 | 99 |
| [`SP`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SP) | `U+0020` | 989 | 99 |
| [`Token`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-Token) | `count, 42, or ->` | 989 | 99 |
| [`XID_Continue`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-XID_Continue) | `2 in x2` | 989 | 99 |
| [`XID_Start`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-XID_Start) | `c in café` | 989 | 99 |
| [`STRICT_KEYWORDS`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-STRICT_KEYWORDS) | `fn` | 985 | 99 |
| [`COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-COMMENT) | `// explanation or /* note */` | 879 | 88 |
| [`LINE_DOC_COMMENT_CONTENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LINE_DOC_COMMENT_CONTENT) | `Text after //! or ///` | 767 | 77 |
| [`OUTER_LINE_DOC`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OUTER_LINE_DOC) | `/// Item docs` | 665 | 67 |
| [`STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-STRING_LITERAL) | `"hello"` | 656 | 66 |
| [`LINE_COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LINE_COMMENT) | `// explanation` | 596 | 60 |
| [`INTEGER_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-INTEGER_LITERAL) | `1_024usize` | 524 | 53 |
| [`DEC_DIGIT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DEC_DIGIT) | `9 in 19` | 521 | 52 |
| [`DEC_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DEC_LITERAL) | `1_024` | 521 | 52 |
| [`LIFETIME_TOKEN`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LIFETIME_TOKEN) | `'a or 'static` | 492 | 49 |
| [`LIFETIME_OR_LABEL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-LIFETIME_OR_LABEL) | `'a or 'outer` | 432 | 43 |
| [`INNER_LINE_DOC`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-INNER_LINE_DOC) | `//! Crate or module docs` | 338 | 34 |
| [`WEAK_KEYWORDS`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-WEAK_KEYWORDS) | `union` | 273 | 27 |
| [`TUPLE_INDEX`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TUPLE_INDEX) | `0 in pair.0` | 164 | 16 |
| [`HEX_DIGIT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-HEX_DIGIT) | `F in 0xFF` | 78 | 8 |
| [`CHAR_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CHAR_LITERAL) | `'λ'` | 56 | 6 |
| [`HEX_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-HEX_LITERAL) | `0xff` | 56 | 6 |
| [`DOC_BLOCK_CHAR`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-DOC_BLOCK_CHAR) | `x inside /** x */` | 48 | 5 |
| [`INNER_BLOCK_DOC`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-INNER_BLOCK_DOC) | `/*! Module docs */` | 47 | 5 |
| [`SUFFIX`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SUFFIX) | `u16 in 42u16` | 45 | 5 |
| [`ASCII_ESCAPE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ASCII_ESCAPE) | `\n or \x7f` | 42 | 4 |
| [`BYTE_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BYTE_LITERAL) | `b'x'` | 36 | 4 |
| [`BYTE_ESCAPE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BYTE_ESCAPE) | `\xff in b'\xff'` | 26 | 3 |
| [`STRING_CONTINUE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-STRING_CONTINUE) | `backslash followed by a newline in a string` | 26 | 3 |
| [`ASCII_FOR_CHAR`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ASCII_FOR_CHAR) | `x in b'x'` | 25 | 3 |
| [`UNICODE_ESCAPE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-UNICODE_ESCAPE) | `\u{03bb}` | 25 | 3 |
| [`BYTE_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BYTE_STRING_LITERAL) | `b"hello"` | 17 | 2 |
| [`QUOTE_ESCAPE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-QUOTE_ESCAPE) | `\' or \"` | 15 | 2 |
| [`ASCII_FOR_STRING`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ASCII_FOR_STRING) | `x in b"x"` | 14 | 1 |
| [`BIN_DIGIT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BIN_DIGIT) | `1 in 0b10` | 14 | 1 |
| [`BIN_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BIN_LITERAL) | `0b1010` | 14 | 1 |
| [`BLOCK_CHAR`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BLOCK_CHAR) | `x inside /* x */` | 10 | 1 |
| [`BLOCK_COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-BLOCK_COMMENT) | `/* outer /* inner */ end */` | 10 | 1 |
| [`RAW_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_STRING_LITERAL) | `r#"say "hi""#` | 10 | 1 |
| [`FLOAT_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FLOAT_LITERAL) | `1.5f64` | 9 | 1 |
| [`OCT_DIGIT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OCT_DIGIT) | `7 in 0o70` | 9 | 1 |
| [`RAW_STRING_CONTENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_STRING_CONTENT) | `text in r"text"` | 8 | 1 |
| [`RESERVED_KEYWORDS`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_KEYWORDS) | `gen (reserved in edition 2024)` | 8 | 1 |
| [`RAW_STRING_CONTENT_HASHED`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_STRING_CONTENT_HASHED) | `"x" in r#""x""#` | 6 | 1 |
| [`FLOAT_EXPONENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-FLOAT_EXPONENT) | `e-3 in 1e-3` | 2 | 1 |
| [`OCT_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OCT_LITERAL) | `0o755` | 1 | 1 |
| [`OUTER_BLOCK_DOC`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-OUTER_BLOCK_DOC) | `/** Item docs */` | 1 | 1 |
| [`RAW_IDENTIFIER`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_IDENTIFIER) | `r#type` | 1 | 1 |
| [`TAB`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-TAB) | `U+0009` | 1 | 1 |
| [`ASCII_FOR_RAW`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-ASCII_FOR_RAW) | `x in br"x"` | 0 | 1 |
| [`CR`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-CR) | `U+000D` | 0 | 1 |
| [`C_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-C_STRING_LITERAL) | `c"hello"` | 0 | 1 |
| [`NESTED_BLOCK_DOC_COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-NESTED_BLOCK_DOC_COMMENT) | `/* nested */ inside a block doc comment` | 0 | 1 |
| [`NUL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-NUL) | `actual U+0000 byte` | 0 | 1 |
| [`RAW_BYTE_STRING_CONTENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_BYTE_STRING_CONTENT) | `abc in br"abc"` | 0 | 1 |
| [`RAW_BYTE_STRING_CONTENT_HASHED`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_BYTE_STRING_CONTENT_HASHED) | `abc in br#"abc"#` | 0 | 1 |
| [`RAW_BYTE_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_BYTE_STRING_LITERAL) | `br#"bytes"#` | 0 | 1 |
| [`RAW_C_STRING_CONTENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_C_STRING_CONTENT) | `abc in cr"abc"` | 0 | 1 |
| [`RAW_C_STRING_CONTENT_HASHED`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_C_STRING_CONTENT_HASHED) | `abc in cr#"abc"#` | 0 | 1 |
| [`RAW_C_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_C_STRING_LITERAL) | `cr#"hello"#` | 0 | 1 |
| [`RAW_LIFETIME`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RAW_LIFETIME) | `'r#type` | 0 | 1 |
| [`RESERVED_FLOAT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_FLOAT) | `the dot after 0x1 in 0x1.0 (reserved)` | 0 | 1 |
| [`RESERVED_GUARDED_STRING_LITERAL`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_GUARDED_STRING_LITERAL) | `#"text"# (reserved in 2024)` | 0 | 1 |
| [`RESERVED_POUNDS`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_POUNDS) | `## (reserved in 2024)` | 0 | 1 |
| [`RESERVED_RAW_IDENTIFIER`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_RAW_IDENTIFIER) | `r#self (reserved)` | 0 | 1 |
| [`RESERVED_RAW_LIFETIME`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_RAW_LIFETIME) | `'r#self (reserved)` | 0 | 1 |
| [`RESERVED_TOKEN`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_TOKEN) | `reserved prefix or guarded spelling` | 0 | 1 |
| [`RESERVED_TOKEN_DOUBLE_QUOTE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_TOKEN_DOUBLE_QUOTE) | `foo"x" (reserved prefix)` | 0 | 1 |
| [`RESERVED_TOKEN_LIFETIME`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_TOKEN_LIFETIME) | `'foo# (reserved prefix)` | 0 | 1 |
| [`RESERVED_TOKEN_POUND`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_TOKEN_POUND) | `foo# (reserved prefix)` | 0 | 1 |
| [`RESERVED_TOKEN_SINGLE_QUOTE`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-RESERVED_TOKEN_SINGLE_QUOTE) | `foo'x' (reserved prefix)` | 0 | 1 |
| [`SHEBANG`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SHEBANG) | `#!/usr/bin/env rust-script` | 0 | 1 |
| [`SHEBANG_BLOCK_COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SHEBANG_BLOCK_COMMENT) | `/*...*/ during shebang lookahead` | 0 | 1 |
| [`SHEBANG_NESTED_BLOCK_COMMENT`](https://doc.rust-lang.org/1.100.0/reference/grammar.html#grammar-summary-SHEBANG_NESTED_BLOCK_COMMENT) | `nested /*...*/ during that lookahead` | 0 | 1 |

## Corpus and measurement

The input was every distributed `.rs` file beneath `src/` in the following crates.io releases. Unit tests, target-specific modules, checked-in generated code and feature-gated branches in that tree count. Standalone integration tests, examples and build scripts outside it are excluded. Each source link points to the package’s recorded Git revision and directory. The packaged releases define the exact input if their file lists differ from Git.

| Crate release | Edition | Source files | Upstream source |
|---|---:|---:|---|
| [tokio-1.32.0](https://crates.io/crates/tokio/1.32.0) | 2021 | 354 | [GitHub](https://github.com/tokio-rs/tokio/tree/a7d52c2fede5ebd8f6e49d52a4af77138e0bd6e1/tokio) |
| [rustix-1.1.4](https://crates.io/crates/rustix/1.1.4) | 2021 | 316 | [GitHub](https://github.com/bytecodealliance/rustix/tree/c4caf5caaa7e93828a2e4a4cdba1dd0171e45717) |
| [clap_builder-4.6.0](https://crates.io/crates/clap_builder/4.6.0) | 2024 | 57 | [GitHub](https://github.com/clap-rs/clap/tree/9ab6dee710aa384e02ec5e9e2cfeadb2f35abf2a/clap_builder) |
| [syn-2.0.119](https://crates.io/crates/syn/2.0.119) | 2021 | 55 | [GitHub](https://github.com/dtolnay/syn/tree/3295f9e9841785ac88a5e558c884854d5fb7d67f) |
| [memchr-2.8.0](https://crates.io/crates/memchr/2.8.0) | 2021 | 45 | [GitHub](https://github.com/BurntSushi/memchr/tree/886ca4ca4820297191c6e9f7b023dc356f31a4d1) |
| [serde_json-1.0.149](https://crates.io/crates/serde_json/1.0.149) | 2021 | 37 | [GitHub](https://github.com/serde-rs/json/tree/4f6dbfac79647d032b0997b5ab73022340c6dab7) |
| [regex-syntax-0.7.5](https://crates.io/crates/regex-syntax/0.7.5) | 2021 | 33 | [GitHub](https://github.com/rust-lang/regex/tree/990979bbdc28fa841e3ad55934ee445cd710d110/regex-syntax) |
| [hashbrown-0.16.0](https://crates.io/crates/hashbrown/0.16.0) | 2021 | 28 | [GitHub](https://github.com/rust-lang/hashbrown/tree/8d4def0edce042f71b72520d05901c2a6990e451) |
| [rayon-core-1.13.0](https://crates.io/crates/rayon-core/1.13.0) | 2021 | 26 | [GitHub](https://github.com/rayon-rs/rayon/tree/7af20d7692d5decbcb4adcaa079cd607e3e50814/rayon-core) |
| [bytes-1.10.1](https://crates.io/crates/bytes/1.10.1) | 2018 | 19 | [GitHub](https://github.com/tokio-rs/bytes/tree/19d1427c971f6b619356966163459e43f797de2f) |
| [tracing-core-0.1.31](https://crates.io/crates/tracing-core/0.1.31) | 2018 | 14 | [GitHub](https://github.com/tokio-rs/tracing/tree/bec82286e8b048b031fb070360f397b3da9185d3/tracing-core) |
| [thiserror-impl-1.0.69](https://crates.io/crates/thiserror-impl/1.0.69) | 2021 | 10 | [GitHub](https://github.com/dtolnay/thiserror/tree/41938bd3a03a70d34ed8e53d99c89c770c7c9c41/impl) |
| **Total** | | **994** | |

1. **Enumerate.** Collect distinct IDs beginning with `grammar-summary-` from the versioned Reference grammar. Extract literal spellings from the four productions `PUNCTUATION`, `STRICT_KEYWORDS`, `RESERVED_KEYWORDS` and `WEAK_KEYWORDS`. The local toolchain copy and the hosted 1.100.0 grammar matched on every production ID and right-hand side.
2. **Lex.** Tokenize UTF-8 source with the Rust 1.100.0 compiler’s lexer. Collect a set of spellings per file. Keep comment styles and literal kinds for the lexical rules, and inspect literal prefixes, suffixes and escapes inside their tokens. Whitespace counts come from whitespace tokens. [Pinned compiler lexer](https://github.com/rust-lang/rust/tree/0ef1bc386059596dada8fb65b50425aab2ea637a/compiler/rustc_lexer)
3. **Parse.** Use Tree-sitter 0.25.2 with the Rust grammar 0.24.0 on source before macro expansion or conditional compilation. Match nodes and inspect their children and positions. For example, `try_expression` identifies propagation, `await_expression` identifies awaiting, and a call whose callee is a field selection identifies a method call. Macro arguments and transcribers are opaque token trees. Special-purpose detectors inspect attributes, macro matchers, `cfg!` and inline assembly. Tree-sitter reported parse errors in four files. Their lexical results and parseable subtrees are included, and error and missing nodes are skipped. [Rust parser](https://github.com/tree-sitter/tree-sitter-rust/tree/v0.24.0)
4. **Aggregate.** Take the union of all detectors for a rule within each file. Divide the number of matching files by 994 and apply the score formula above. The score is a file prevalence, so it cannot tell you how many times a feature executes or how many tokens it occupies.

### Where the estimates are coarse

- The Reference and Tree-sitter use different grammars. Direct forms such as a match, method call, `?` or pointer type have identifiable tree shapes. Some Reference helpers share a detector with their parent. For example, `MacroRule`, `MacroMatcher` and `MacroTranscriber` can all be inferred from a complete macro rule. For general type and expression wrappers, a union of constituent node kinds estimates coverage. Optional slots count visible syntax, and simply being able to match an empty production earns no hit.
- A bare identifier in pattern position can resolve to a binding or a constant. The scan uses position, qualification and capitalization as a proxy. Name resolution, macro expansion and compilation could change the classification. Macro-heavy crates can have lexical hits with few parsed inner expressions. Explicit attribute counts use written attribute syntax. Documentation comments also have their own lexical rows.
- Predicates and attribute meta-items use token-shape tests. The excluded-condition productions count a constituent shape elsewhere in the file, such as an assignment. They measure exposure to that shape. The `Crate` row recognizes conventional crate roots. The assembly rows estimate forms inside assembly macro inputs, and reserved-token rows measure source spellings independent of language edition.
- Zero observed files can mean a rare feature, a newer form absent from these releases, or a form hidden from the detector. A 1/100 score alone cannot distinguish these cases.

---

License: MIT
