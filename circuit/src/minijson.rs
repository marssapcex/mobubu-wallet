//! A small, strict JSON reader — no dependencies, on purpose.
//!
//! The crate has no `serde` because crates.io is unreachable in the build sandbox and a
//! verifier that cannot be rebuilt from a bare toolchain is not a verifier. The vectors in
//! `tests/zip2005_vectors.json` and the CLI's claim/witness files are the only JSON this
//! crate ever reads, so this parser implements exactly RFC 8259 minus the parts nothing
//! uses, and it is strict where strictness is free: duplicate-free lookup is the caller's
//! problem, but trailing bytes, control characters in strings, unterminated literals and
//! runaway nesting are all hard errors.
//!
//! Numbers are kept as their source text rather than parsed into a float. `v` in a claim is
//! a `u64` and `depth` is a `usize`; round-tripping money through `f64` is the kind of bug
//! that only shows up once someone sends 2^53 + 1 zats.

use core::fmt;

/// Nesting limit. The deepest real document here is 4 levels; 64 is generous and still
/// cannot blow the stack in a recursive descent parser.
const MAX_DEPTH: usize = 64;

/// Why a document was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// Input ended in the middle of a value.
    UnexpectedEof,
    /// A byte that cannot start a value.
    UnexpectedByte { byte: u8, offset: usize },
    /// A string literal reached end of input.
    UnterminatedString,
    /// A string contained a raw control character, which RFC 8259 forbids.
    ControlCharacter { byte: u8, offset: usize },
    /// A `\u` escape was malformed.
    BadEscape { offset: usize },
    /// Object keys must be strings.
    ExpectedKey { offset: usize },
    /// `{` / `[` / `,` / `:` in the wrong place.
    ExpectedToken { expected: &'static str, offset: usize },
    /// More than [`MAX_DEPTH`] nested containers.
    TooDeep,
    /// Bytes after the top-level value.
    TrailingBytes { offset: usize },
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of input"),
            Self::UnexpectedByte { byte, offset } => {
                write!(f, "unexpected byte {:?} at offset {offset}", *byte as char)
            }
            Self::UnterminatedString => write!(f, "unterminated string"),
            Self::ControlCharacter { byte, offset } => {
                write!(f, "raw control character {byte:#04x} at offset {offset}")
            }
            Self::BadEscape { offset } => write!(f, "bad escape at offset {offset}"),
            Self::ExpectedKey { offset } => write!(f, "expected a string key at offset {offset}"),
            Self::ExpectedToken { expected, offset } => {
                write!(f, "expected {expected} at offset {offset}")
            }
            Self::TooDeep => write!(f, "nesting deeper than {MAX_DEPTH}"),
            Self::TrailingBytes { offset } => write!(f, "trailing bytes from offset {offset}"),
        }
    }
}

impl std::error::Error for JsonError {}

/// A parsed JSON value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    /// Source text of the number, unparsed. See the module note on `f64`.
    Number(String),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Member of an object. The last duplicate wins, which is the behaviour every other
    /// JSON reader has; the vectors file has no duplicates.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Object(members) => members.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// `u64` from a number written without a fraction or exponent.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(text) => text.parse().ok(),
            _ => None,
        }
    }

    /// `usize` from a number, for indices and lengths.
    #[must_use]
    pub fn as_usize(&self) -> Option<usize> {
        match self {
            Self::Number(text) => text.parse().ok(),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Object member as a string, or `None` if the key is missing or not a string.
    #[must_use]
    pub fn str_at(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }

    /// Object member as a `u64`.
    #[must_use]
    pub fn u64_at(&self, key: &str) -> Option<u64> {
        self.get(key).and_then(Value::as_u64)
    }

    /// Object member as a `usize`.
    #[must_use]
    pub fn usize_at(&self, key: &str) -> Option<usize> {
        self.get(key).and_then(Value::as_usize)
    }
}

/// Parse one complete JSON document.
pub fn parse(text: &str) -> Result<Value, JsonError> {
    let mut p = Parser { bytes: text.as_bytes(), pos: 0, depth: 0 };
    p.skip_ws();
    let value = p.value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(JsonError::TrailingBytes { offset: p.pos });
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8, expected: &'static str) -> Result<(), JsonError> {
        match self.peek() {
            Some(b) if b == byte => {
                self.pos += 1;
                Ok(())
            }
            Some(_) => Err(JsonError::ExpectedToken { expected, offset: self.pos }),
            None => Err(JsonError::UnexpectedEof),
        }
    }

    fn value(&mut self) -> Result<Value, JsonError> {
        match self.peek() {
            None => Err(JsonError::UnexpectedEof),
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b't') => self.literal(b"true", Value::Bool(true)),
            Some(b'f') => self.literal(b"false", Value::Bool(false)),
            Some(b'n') => self.literal(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(byte) => Err(JsonError::UnexpectedByte { byte, offset: self.pos }),
        }
    }

    fn enter(&mut self) -> Result<(), JsonError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(JsonError::TooDeep);
        }
        Ok(())
    }

    fn object(&mut self) -> Result<Value, JsonError> {
        self.enter()?;
        self.pos += 1; // `{`
        let mut members = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(JsonError::ExpectedKey { offset: self.pos });
            }
            let key = self.string()?;
            self.skip_ws();
            self.expect(b':', "`:`")?;
            self.skip_ws();
            let value = self.value()?;
            members.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Object(members));
                }
                Some(_) => {
                    return Err(JsonError::ExpectedToken { expected: "`,` or `}`", offset: self.pos })
                }
                None => return Err(JsonError::UnexpectedEof),
            }
        }
    }

    fn array(&mut self) -> Result<Value, JsonError> {
        self.enter()?;
        self.pos += 1; // `[`
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_ws();
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Array(items));
                }
                Some(_) => {
                    return Err(JsonError::ExpectedToken { expected: "`,` or `]`", offset: self.pos })
                }
                None => return Err(JsonError::UnexpectedEof),
            }
        }
    }

    fn literal(&mut self, word: &[u8], value: Value) -> Result<Value, JsonError> {
        if self.bytes[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(JsonError::UnexpectedByte { byte: self.bytes[self.pos], offset: self.pos })
        }
    }

    fn number(&mut self) -> Result<Value, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        // The text is validated strictly on the way in, so `as_u64` cannot be handed
        // something like `1-2` that parses as a prefix.
        let text = &self.bytes[start..self.pos];
        let valid = match text {
            [] => false,
            [b'-', rest @ ..] => valid_unsigned(rest),
            rest => valid_unsigned(rest),
        };
        if !valid {
            return Err(JsonError::ExpectedToken { expected: "a valid number", offset: start });
        }
        Ok(Value::Number(String::from_utf8_lossy(text).into_owned()))
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(JsonError::UnterminatedString);
            };
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    let escape_at = self.pos;
                    self.pos += 1;
                    let Some(next) = self.peek() else {
                        return Err(JsonError::UnterminatedString);
                    };
                    self.pos += 1;
                    match next {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            // Surrogate pair, e.g. `\ud83d\ude00`.
                            if (0xD800..0xDC00).contains(&code) {
                                if !self.bytes[self.pos..].starts_with(b"\\u") {
                                    return Err(JsonError::BadEscape { offset: escape_at });
                                }
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(JsonError::BadEscape { offset: escape_at });
                                }
                                code = 0x1_0000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            } else if (0xDC00..0xE000).contains(&code) {
                                return Err(JsonError::BadEscape { offset: escape_at });
                            }
                            let Some(ch) = char::from_u32(code) else {
                                return Err(JsonError::BadEscape { offset: escape_at });
                            };
                            out.push(ch);
                        }
                        _ => return Err(JsonError::BadEscape { offset: escape_at }),
                    }
                }
                0x00..=0x1f => {
                    return Err(JsonError::ControlCharacter { byte: b, offset: self.pos })
                }
                _ => {
                    // Multi-byte UTF-8 passes through byte by byte; the input was a `&str`,
                    // so the whole sequence is already valid UTF-8.
                    let start = self.pos;
                    self.pos += 1;
                    while matches!(self.peek(), Some(n) if n & 0xc0 == 0x80) {
                        self.pos += 1;
                    }
                    out.push_str(
                        core::str::from_utf8(&self.bytes[start..self.pos])
                            .expect("input is valid UTF-8"),
                    );
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let at = self.pos;
        let slice = self.bytes.get(at..at + 4).ok_or(JsonError::UnexpectedEof)?;
        let mut code_value = 0u32;
        for &b in slice {
            let digit = match b {
                b'0'..=b'9' => u32::from(b - b'0'),
                b'a'..=b'f' => u32::from(b - b'a') + 10,
                b'A'..=b'F' => u32::from(b - b'A') + 10,
                _ => return Err(JsonError::BadEscape { offset: at }),
            };
            code_value = (code_value << 4) | digit;
        }
        self.pos += 4;
        Ok(code_value)
    }
}

/// JSON's number grammar: `0 | [1-9][0-9]*` then optional `.digits` then optional
/// `[eE][+-]?digits`. Leading zeroes are rejected, as the RFC requires.
fn valid_unsigned(bytes: &[u8]) -> bool {
    let Some(&first) = bytes.first() else { return false };
    if !first.is_ascii_digit() {
        return false;
    }
    let mut i = 0;
    if first == b'0' {
        i = 1;
        if bytes.get(1).is_some_and(u8::is_ascii_digit) {
            return false; // leading zero
        }
    } else {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_shape_the_vectors_use() {
        let text = r#"{"depth": 32, "notes": [{"v": 1001}], "ok": true, "none": null}"#;
        let v = parse(text).expect("valid");
        assert_eq!(v.usize_at("depth"), Some(32));
        assert_eq!(v.get("ok").and_then(Value::as_bool), Some(true));
        assert_eq!(v.get("none"), Some(&Value::Null));
        let notes = v.get("notes").and_then(Value::as_array).expect("array");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].u64_at("v"), Some(1001));
    }

    #[test]
    fn strings_handle_escapes_and_unicode() {
        let v = parse(r#"{"a": "x\"y\\z\/w\n\t\u00e9\ud83d\ude00"}"#).expect("valid");
        assert_eq!(v.str_at("a"), Some("x\"y\\z/w\n\t\u{e9}\u{1f600}"));
    }

    #[test]
    fn numbers_are_not_floats() {
        // 2^53 + 1 has no f64 representation; the parser must keep the digits.
        let v = parse(r#"{"v": 9007199254740993}"#).expect("valid");
        assert_eq!(v.u64_at("v"), Some(9_007_199_254_740_993));
        assert_eq!(parse("1e3").unwrap(), Value::Number("1e3".into()));
        assert_eq!(parse("1e3").unwrap().as_u64(), None, "exponents are not integers");
    }

    #[test]
    fn rejects_malformed_documents() {
        for (text, expected) in [
            ("{", JsonError::ExpectedKey { offset: 1 }),
            (r#"{"a" 1}"#, JsonError::ExpectedToken { expected: "`:`", offset: 5 }),
            ("[1,]", JsonError::UnexpectedByte { byte: b']', offset: 3 }),
            ("{}x", JsonError::TrailingBytes { offset: 2 }),
            ("tru", JsonError::UnexpectedByte { byte: b't', offset: 0 }),
            ("01", JsonError::ExpectedToken { expected: "a valid number", offset: 0 }),
            ("\"a\nb\"", JsonError::ControlCharacter { byte: b'\n', offset: 2 }),
            (r#""\q""#, JsonError::BadEscape { offset: 1 }),
        ] {
            assert_eq!(parse(text).unwrap_err(), expected, "input {text:?}");
        }
    }

    #[test]
    fn rejects_runaway_nesting() {
        let deep = "[".repeat(MAX_DEPTH + 1) + &"]".repeat(MAX_DEPTH + 1);
        assert_eq!(parse(&deep).unwrap_err(), JsonError::TooDeep);
        // One level less must parse, so the limit is the documented one and not an off-by-one.
        let ok = "[".repeat(MAX_DEPTH) + &"]".repeat(MAX_DEPTH);
        assert!(parse(&ok).is_ok());
    }
}
