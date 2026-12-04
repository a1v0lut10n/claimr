// SPDX-License-Identifier: Apache-2.0

//! The parser is checked in (`src/parser/generated.rs`), so it could fall
//! behind the grammar it was generated from. It carries that grammar's
//! fingerprint; this test compares it with the grammar's.

/// FNV-1a, 64 bits, over the bytes of the text, carriage returns left out:
/// what grammr computes.
fn fingerprint(text: &str) -> u64 {
    let bytes = text.bytes().filter(|&byte| byte != b'\r');
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[test]
fn the_parser_checked_in_is_the_grammars() {
    let grammar = include_str!("../src/parser/claimr.grammr");
    let parser = include_str!("../src/parser/generated.rs");
    let line = format!(
        "pub const GRAMMAR_FINGERPRINT: u64 = 0x{:016x};",
        fingerprint(grammar)
    );
    assert!(
        parser.lines().any(|l| l == line),
        "src/parser/claimr.grammr has changed since src/parser/generated.rs was generated: \
         run `grammr src/parser/claimr.grammr -o src/parser/generated.rs`"
    );
}
