//! The ids sessions are named by: time-ordered, base58, backed by a UUIDv7.
//!
//! A session file's name *is* its id, so the id has to be sortable (the picker
//! lists newest first), legal as a file name on every platform (one alphabet,
//! no separators) and short enough to read in a transcript. A v7 UUID gives the
//! first two, base58 the third.
//!
//! Hand-rolled rather than pulled from `uuid` and `bs58`: two crates for
//! twenty lines of bit shuffling, and the crate already has `getrandom`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const UUID_BYTES: usize = 16;
/// The leading bytes a v7 UUID spends on the millisecond timestamp.
const MILLIS_BYTES: usize = 6;
const VERSION_7: u8 = 0x70;
const VARIANT_RFC4122: u8 = 0x80;
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const HEX_ID_LEN: usize = 32;
const HYPHENATED_ID_LEN: usize = 36;
const HYPHENS: [usize; 4] = [8, 13, 18, 23];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MakiIdParseError {
    Empty,
    InvalidBase58(char, usize),
    InvalidBase58Length,
    InvalidByteLen(usize),
}

impl std::fmt::Display for MakiIdParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("empty id"),
            Self::InvalidBase58(ch, index) => {
                write!(f, "invalid base58 character {ch:?} at {index}")
            }
            Self::InvalidBase58Length => {
                f.write_str("base58 string has a length that cannot decode to whole bytes")
            }
            Self::InvalidByteLen(len) => {
                write!(f, "id decoded to {len} bytes, expected {UUID_BYTES}")
            }
        }
    }
}

impl std::error::Error for MakiIdParseError {}

/// The canonical unique id for a session: time-ordered, base58-encoded, backed
/// by a UUIDv7.
///
/// Serializes as base58. Accepts legacy v4-hex-uuid strings on parse (either
/// hyphenated 8-4-4-4-12 or the unhyphenated 32 hex variant) so a session file
/// written by maki still resumes; the canonical form is base58.
///
/// base58 encoding is variable-length (21-22 chars for 16 bytes). New v7 ids
/// encode to a stable 21 chars, so lexical sort orders them chronologically;
/// a legacy v4 id carries no timestamp and sorts wherever it likes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MakiId([u8; UUID_BYTES]);

impl MakiId {
    /// Mirrors UUIDv7's layout: the top 48 bits are the millisecond clock, then
    /// the version and variant nibbles, then random. Two ids minted in one
    /// millisecond differ only in the random tail, which is why they still sort
    /// by creation time rather than colliding.
    pub fn generate() -> Self {
        let mut bytes = [0u8; UUID_BYTES];
        getrandom::fill(&mut bytes).expect("the OS has no entropy source");
        let millis = crate::now_epoch_millis();
        bytes[..MILLIS_BYTES].copy_from_slice(&millis.to_be_bytes()[2..8]);
        bytes[6] = VERSION_7 | (bytes[6] & 0x0f);
        bytes[8] = VARIANT_RFC4122 | (bytes[8] & 0x3f);
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; UUID_BYTES] {
        &self.0
    }
}

impl fmt::Display for MakiId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&encode_base58(&self.0))
    }
}

impl FromStr for MakiId {
    type Err = MakiIdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(MakiIdParseError::Empty);
        }
        if let Some(bytes) = parse_hex_uuid(s) {
            return Ok(Self(bytes));
        }
        decode_base58(s)
    }
}

fn encode_base58(bytes: &[u8]) -> String {
    let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
    let mut digits: Vec<u8> = Vec::with_capacity(bytes.len() * 2);
    for byte in &bytes[zeros..] {
        let mut carry = u32::from(*byte);
        for digit in digits.iter_mut() {
            let value = u32::from(*digit) * 256 + carry;
            *digit = (value % 58) as u8;
            carry = value / 58;
        }
        while carry > 0 {
            digits.push((carry % 58) as u8);
            carry /= 58;
        }
    }
    let mut out = String::with_capacity(zeros + digits.len());
    out.extend(std::iter::repeat_n('1', zeros));
    out.extend(
        digits
            .iter()
            .rev()
            .map(|digit| char::from(BASE58_ALPHABET[usize::from(*digit)])),
    );
    out
}

fn decode_base58(s: &str) -> Result<MakiId, MakiIdParseError> {
    let zeros = s.chars().take_while(|ch| *ch == '1').count();
    let mut bytes: Vec<u8> = Vec::with_capacity(UUID_BYTES);
    for (index, ch) in s.char_indices().skip(zeros) {
        let digit = BASE58_ALPHABET
            .iter()
            .position(|candidate| u32::from(*candidate) == u32::from(ch))
            .ok_or(MakiIdParseError::InvalidBase58(ch, index))?;
        let mut carry = digit;
        for byte in &mut bytes {
            let value = u32::from(*byte) * 58 + carry as u32;
            *byte = (value & 0xff) as u8;
            carry = (value >> 8) as usize;
        }
        while carry > 0 {
            bytes.push((carry & 0xff) as u8);
            carry >>= 8;
            if bytes.len() + zeros > UUID_BYTES {
                return Err(MakiIdParseError::InvalidBase58Length);
            }
        }
    }
    let decoded = zeros + bytes.len();
    if zeros > UUID_BYTES {
        return Err(MakiIdParseError::InvalidBase58Length);
    }
    if decoded != UUID_BYTES {
        return Err(MakiIdParseError::InvalidByteLen(decoded));
    }
    let mut out = [0u8; UUID_BYTES];
    for (slot, byte) in out[zeros..].iter_mut().zip(bytes.iter().rev()) {
        *slot = *byte;
    }
    Ok(MakiId(out))
}

/// A legacy hex spelling, hyphenated or not. Both are accepted so a session
/// directory written before this fork resumes untouched.
fn parse_hex_uuid(s: &str) -> Option<[u8; UUID_BYTES]> {
    let digits: Vec<u8> = match s.len() {
        HEX_ID_LEN => s.bytes().collect(),
        HYPHENATED_ID_LEN if HYPHENS.iter().all(|&at| s.as_bytes()[at] == b'-') => s
            .bytes()
            .enumerate()
            .filter(|(at, _)| !HYPHENS.contains(at))
            .map(|(_, byte)| byte)
            .collect(),
        _ => return None,
    };
    let mut bytes = [0u8; UUID_BYTES];
    for (slot, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
        let high = char::from(pair[0]).to_digit(16)?;
        let low = char::from(pair[1]).to_digit(16)?;
        *slot = ((high << 4) | low) as u8;
    }
    Some(bytes)
}

impl Serialize for MakiId {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        ser.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for MakiId {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// A reference to a session as an application boundary spelled it (a session
/// path the host handed over, a resumed id, a command-line argument).
///
/// The caller's exact string is kept verbatim so a legacy hex id resumes and
/// echoes unchanged, while the parsed [`MakiId`] is cached so
/// [`id`](Self::id) is infallible.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SessionRef {
    id: MakiId,
    raw: String,
}

impl SessionRef {
    pub fn from_id(id: MakiId) -> Self {
        Self {
            id,
            raw: id.to_string(),
        }
    }

    pub fn generate() -> Self {
        Self::from_id(MakiId::generate())
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn id(&self) -> MakiId {
        self.id
    }
}

impl From<MakiId> for SessionRef {
    fn from(id: MakiId) -> Self {
        Self::from_id(id)
    }
}

impl fmt::Display for SessionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

impl FromStr for SessionRef {
    type Err = MakiIdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let id = s.parse::<MakiId>()?;
        Ok(Self {
            id,
            raw: s.to_string(),
        })
    }
}

impl<'de> Deserialize<'de> for SessionRef {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl Serialize for SessionRef {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        ser.serialize_str(&self.raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_HEX: &str = "01965087-4c71-7f00-8000-000000000000";

    fn parse(s: &str) -> MakiId {
        s.parse().unwrap()
    }

    #[test]
    fn generate_is_a_v7_uuid() {
        let before = MakiId::generate();
        assert_eq!(before.0[6] >> 4, 7);
        assert_eq!(before.0[8] >> 6, 0b10);
        let after = MakiId::generate();
        assert!(
            before.0[..MILLIS_BYTES] <= after.0[..MILLIS_BYTES],
            "the timestamp has to lead, or lexical order is not chronological"
        );
    }

    #[test]
    fn roundtrip_base58() {
        let id = MakiId::generate();
        let s = id.to_string();
        assert!((21..=22).contains(&s.len()));
        assert_eq!(s.parse::<MakiId>().unwrap(), id);
    }

    #[test]
    fn roundtrips_leading_zero_bytes() {
        for hex in [
            "00000000-0000-7000-8000-000000000000",
            "00000001-0002-7000-8000-000000000000",
        ] {
            let id: MakiId = hex.parse().unwrap();
            assert_eq!(id.to_string().parse::<MakiId>().unwrap(), id);
        }
    }

    #[test]
    fn parses_legacy_and_canonical() {
        let expected = MakiId(parse_hex_uuid(SAMPLE_HEX).unwrap());
        for s in [SAMPLE_HEX, "019650874c717f008000000000000000"] {
            assert_eq!(parse(s), expected);
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!("".parse::<MakiId>(), Err(MakiIdParseError::Empty)));
        assert!(matches!(
            "O".parse::<MakiId>(),
            Err(MakiIdParseError::InvalidBase58('O', 0))
        ));
        assert!(matches!(
            "2j87v4grC".parse::<MakiId>(),
            Err(MakiIdParseError::InvalidByteLen(_))
        ));
    }

    #[test]
    fn serde_keyed_base58() {
        let id = MakiId::generate();
        let s = serde_json::to_string(&id).unwrap();
        assert!((23..=24).contains(&s.len()));
        let back: MakiId = serde_json::from_str(&s).unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn a_reference_preserves_the_caller_string() {
        let session_ref: SessionRef = SAMPLE_HEX.parse().unwrap();
        assert_eq!(session_ref.as_str(), SAMPLE_HEX);
        assert_eq!(session_ref.id(), parse(SAMPLE_HEX));
        let canonical = SessionRef::from(parse(SAMPLE_HEX));
        assert_eq!(canonical.as_str(), parse(SAMPLE_HEX).to_string());
    }
}
