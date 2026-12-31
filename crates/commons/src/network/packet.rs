//! Packet body read/write helpers with L2 conventions: little-endian
//! integers, `f64` doubles, UTF-16LE null-terminated strings.
//! Port of the `ReadableBuffer`/`WritableBuffer` surface actually used.

use crate::number::ToNumber;
pub struct PacketReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> PacketReader<'a> {
    #[must_use]
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.remaining() < n {
            return None;
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(slice)
    }

    fn take_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    /// The next field, or the next few as a tuple: `None` when the packet ends
    /// before the last of them.
    pub fn read<T: ReadField>(&mut self) -> Option<T> {
        T::read_from(self)
    }

    pub fn read_i32_array<const N: usize>(&mut self) -> Option<[i32; N]> {
        let mut out = [0i32; N];
        for slot in &mut out {
            *slot = self.read_i32()?;
        }
        Some(out)
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }

    pub fn read_i16(&mut self) -> Option<i16> {
        self.take_array().map(i16::from_le_bytes)
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        self.take_array().map(i32::from_le_bytes)
    }

    pub fn read_i64(&mut self) -> Option<i64> {
        self.take_array().map(i64::from_le_bytes)
    }

    pub fn read_f64(&mut self) -> Option<f64> {
        self.take_array().map(f64::from_le_bytes)
    }

    pub fn read_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        self.take(n)
    }

    /// Null-terminated UTF-16LE string (`readString`).
    pub fn read_string(&mut self) -> Option<String> {
        let mut units = Vec::new();
        loop {
            let unit = u16::from_le_bytes(self.take_array()?);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        Some(String::from_utf16_lossy(&units))
    }

    pub fn read_string_array<const N: usize>(&mut self) -> Option<[String; N]> {
        let mut out = [const { String::new() }; N];
        for slot in &mut out {
            *slot = self.read_string()?;
        }
        Some(out)
    }

    /// `readSizedString`: a 2-byte char count, then that many UTF-16LE units.
    pub fn read_sized_string(&mut self) -> Option<String> {
        let len = usize::try_from(self.read_i16()?).ok()?;
        let units: Vec<u16> = self
            .take(len * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// What [`PacketReader::read`] reads: one field, or a tuple of them in the
/// order they stand in the packet.
pub trait ReadField: Sized {
    fn read_from(reader: &mut PacketReader) -> Option<Self>;
}

macro_rules! fields {
    ($($ty:ty: $read:ident),+ $(,)?) => {
        $(impl ReadField for $ty {
            fn read_from(reader: &mut PacketReader) -> Option<Self> {
                reader.$read()
            }
        })+
    };
}

fields! {
    u8: read_u8,
    i16: read_i16,
    i32: read_i32,
    i64: read_i64,
    f64: read_f64,
    String: read_string,
}

macro_rules! field_tuples {
    ($(($($name:ident),+)),+ $(,)?) => {
        $(impl<$($name: ReadField),+> ReadField for ($($name,)+) {
            fn read_from(reader: &mut PacketReader) -> Option<Self> {
                Some(($($name::read_from(reader)?,)+))
            }
        })+
    };
}

field_tuples!((A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));

/// Capacity a fresh [`PacketWriter`] starts with.
///
/// Packets are built field by field, so a zero-capacity `Vec` reallocates and
/// memcpys its way up the powers of two on every single one — seven times over
/// for a `CharInfo`. Most packets on this protocol fit inside this, and the few
/// that do not should ask for their own size with
/// [`PacketWriter::with_capacity`].
const DEFAULT_PACKET_CAPACITY: usize = 64;

pub struct PacketWriter {
    data: Vec<u8>,
}

impl Default for PacketWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl PacketWriter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            data: Vec::with_capacity(DEFAULT_PACKET_CAPACITY),
        }
    }

    /// A writer sized for a packet known to be large (`CharInfo`, `NpcInfo`,
    /// `UserInfo`), so it never grows mid-build.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
        }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.data.push(v);
    }

    pub fn write_i16(&mut self, v: i16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    /// Java's `writeByte(int)`: the lowest byte, the rest is cut off.
    pub fn write_byte(&mut self, v: i32) {
        self.write_u8(v.to_le_bytes()[0]);
    }

    /// Java's `writeShort(int)`: the lowest two bytes, the rest is cut off.
    pub fn write_short(&mut self, v: i32) {
        let [low, high, ..] = v.to_le_bytes();
        self.write_bytes(&[low, high]);
    }

    pub fn write_i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i64(&mut self, v: i64) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f64(&mut self, v: f64) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_bytes(&mut self, v: &[u8]) {
        self.data.extend_from_slice(v);
    }

    pub fn write_i32s(&mut self, values: &[i32]) {
        for &v in values {
            self.write_i32(v);
        }
    }

    pub fn write_fields(&mut self, fields: &[Field]) {
        for field in fields {
            match *field {
                Field::U8(v) => self.write_u8(v),
                Field::I16(v) => self.write_i16(v),
                Field::Byte(v) => self.write_byte(v),
                Field::Short(v) => self.write_short(v),
                Field::I32(v) => self.write_i32(v),
                Field::I64(v) => self.write_i64(v),
                Field::F64(v) => self.write_f64(v),
                Field::Str(v) => self.write_string(v),
            }
        }
    }

    /// An `i32` count, then the `fields` of each row.
    pub fn write_rows<'a, T, const N: usize>(
        &mut self,
        rows: &'a [T],
        fields: impl Fn(&'a T) -> [Field<'a>; N],
    ) {
        self.write_i32(rows.len().to_i32());
        for row in rows {
            self.write_fields(&fields(row));
        }
    }

    /// Null-terminated UTF-16LE string (`writeString`).
    pub fn write_string(&mut self, s: &str) {
        for unit in s.encode_utf16() {
            self.data.extend_from_slice(&unit.to_le_bytes());
        }
        self.data.extend_from_slice(&0u16.to_le_bytes());
    }

    /// `writeSizedString`: a 2-byte char-count prefix + UTF-16LE, no null
    /// terminator (used in `UserInfo` blocks).
    pub fn write_sized_string(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().collect();
        self.write_i16(units.len().to_i16());
        for unit in units {
            self.data.extend_from_slice(&unit.to_le_bytes());
        }
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

/// One field of a packet; the variant is its type on the wire.
#[derive(Clone, Copy)]
pub enum Field<'a> {
    U8(u8),
    I16(i16),
    I32(i32),
    I64(i64),
    /// The lowest byte of a number, as Java's `writeByte(int)`.
    Byte(i32),
    /// The lowest two bytes, as Java's `writeShort(int)`.
    Short(i32),
    F64(f64),
    /// Null-terminated UTF-16LE.
    Str(&'a str),
}

/// The first bytes of a packet, and the packets that need no more than a list
/// of values behind them.
pub trait Opcode: Sized {
    /// A packet with only its opcode written.
    fn writer(self) -> PacketWriter;

    /// The whole packet: `fields` in order.
    fn packet(self, fields: &[Field]) -> Vec<u8> {
        let mut w = self.writer();
        w.write_fields(fields);
        w.into_bytes()
    }

    /// [`Opcode::packet`] when every field is an `i32`.
    fn ints(self, fields: &[i32]) -> Vec<u8> {
        let mut w = self.writer();
        w.write_i32s(fields);
        w.into_bytes()
    }

    /// The whole packet: one counted list ([`PacketWriter::write_rows`]).
    fn rows<'a, T, const N: usize>(
        self,
        rows: &'a [T],
        fields: impl Fn(&'a T) -> [Field<'a>; N],
    ) -> Vec<u8> {
        let mut w = self.writer();
        w.write_rows(rows, fields);
        w.into_bytes()
    }
}

/// A plain packet: its one byte.
impl Opcode for u8 {
    fn writer(self) -> PacketWriter {
        let mut w = PacketWriter::new();
        w.write_u8(self);
        w
    }
}

/// The sub-opcode of an extended packet, which goes behind `0xFE`.
impl Opcode for i16 {
    fn writer(self) -> PacketWriter {
        let mut w = 0xFE_u8.writer();
        w.write_i16(self);
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two bytes for each UTF-16 unit, and two units for a character outside the
    /// basic plane; then the terminator, or for a sized string the count before.
    #[test]
    fn strings_are_utf16_and_a_cut_one_is_refused() {
        for (text, units) in [("", 0_usize), ("Bartz", 5), ("Барц", 4), ("a\u{1f600}b", 4)] {
            let mut w = PacketWriter::new();
            w.write_string(text);
            w.write_sized_string(text);
            let bytes = w.into_bytes();
            let (plain, sized) = bytes.split_at(2 * units + 2);
            assert_eq!(plain[2 * units..], [0, 0], "{text:?} is terminated");
            assert_eq!(sized[..2], [units.to_u8(), 0], "{text:?} counts units");
            assert_eq!(sized.len(), 2 * units + 2, "{text:?}");

            let mut r = PacketReader::new(&bytes);
            assert_eq!(r.read_string().as_deref(), Some(text));
            assert_eq!(r.read_sized_string().as_deref(), Some(text));
            assert_eq!(r.remaining(), 0);

            for cut in [1, 2] {
                let plain = &plain[..plain.len() - cut];
                assert_eq!(PacketReader::new(plain).read_string(), None, "{text:?}");
                let sized = &sized[..sized.len() - cut];
                assert_eq!(PacketReader::new(sized).read_sized_string(), None);
            }
        }
    }

    /// Every field takes its own width, little-endian, after the opcode.
    #[test]
    fn a_packet_is_its_opcode_and_its_fields() {
        use Field::*;
        let fields = [U8(1), I16(2), I32(3), I64(4), F64(1.0), Str("a")];
        let expected = [
            &[0x31, 1][..],
            &[2, 0],
            &[3, 0, 0, 0],
            &[4, 0, 0, 0, 0, 0, 0, 0],
            &1f64.to_le_bytes(),
            &[b'a', 0, 0, 0],
        ];
        assert_eq!(0x31_u8.packet(&fields), expected.concat());
        assert_eq!(0x31_i16.packet(&[]), [0xFE, 0x31, 0]);
        assert_eq!(0x31_u8.ints(&[-1, 5]), 0x31_u8.packet(&[I32(-1), I32(5)]));

        let rows = 0x31_u8.rows(&[(7, 1), (8, 0)], |&(id, state)| [I32(id), U8(state)]);
        let fields = [I32(2), I32(7), U8(1), I32(8), U8(0)];
        assert_eq!(rows, 0x31_u8.packet(&fields));
    }
}
