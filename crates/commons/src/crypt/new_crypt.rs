//! Port of `loginserver/crypt/NewCrypt.java` (+ `BlowfishEngine.java`).
//!
//! The Java engine is standard Blowfish ECB except 32-bit words are packed
//! little-endian (`bits32ToBytes` writes LSB first, buffers are LE), which is
//! exactly `blowfish::Blowfish<byteorder::LE>`. All offsets/sizes below
//! operate on a slice starting at the packet payload (every Java call site
//! passes offset 0).

use blowfish::Blowfish;
use blowfish::cipher::KeyInit;
use cipher::{Block, BlockCipherDecrypt, BlockCipherEncrypt};

type BlowfishLe = Blowfish<byteorder::LE>;

pub struct NewCrypt {
    cipher: BlowfishLe,
}

impl NewCrypt {
    /// For the server's own keys; panics on a length Blowfish cannot take. A
    /// key from the other side of a connection goes through
    /// [`try_new`](Self::try_new).
    ///
    /// # Panics
    ///
    /// When Blowfish cannot take a key of this length.
    #[must_use]
    pub fn new(key: &[u8]) -> Self {
        Self::try_new(key).expect("invalid blowfish key length")
    }

    /// `None` for a key outside Blowfish's 4 to 56 bytes.
    #[must_use]
    pub fn try_new(key: &[u8]) -> Option<Self> {
        let cipher = BlowfishLe::new_from_slice(key).ok()?;
        Some(Self { cipher })
    }

    /// Encrypts `data` in place, block by block (ECB).
    pub fn crypt(&self, data: &mut [u8]) {
        self.cipher.encrypt_blocks(blocks(data));
    }

    /// Decrypts `data` in place, block by block (ECB).
    pub fn decrypt(&self, data: &mut [u8]) {
        self.cipher.decrypt_blocks(blocks(data));
    }

    /// `NewCrypt.verifyChecksum` — XOR of all LE i32 words except the last,
    /// compared against the last word.
    #[must_use]
    pub fn verify_checksum(data: &[u8]) -> bool {
        let size = data.len();
        if (size & 3) != 0 || size <= 4 {
            return false;
        }
        let mut checksum: i32 = 0;
        let count = size - 4;
        let mut i = 0;
        while i < count {
            checksum ^= read_i32_le(data, i);
            i += 4;
        }
        read_i32_le(data, i) == checksum
    }

    /// `NewCrypt.appendChecksum` — writes the XOR checksum into the last word.
    pub fn append_checksum(data: &mut [u8]) {
        let size = data.len();
        let mut checksum: i32 = 0;
        let count = size - 4;
        let mut i = 0;
        while i < count {
            checksum ^= read_i32_le(data, i);
            i += 4;
        }
        write_i32_le(data, i, checksum);
    }
}

/// `data` as the cipher's 8-byte blocks; panics on a length that is not a
/// multiple of 8.
fn blocks(data: &mut [u8]) -> &mut [Block<BlowfishLe>] {
    let (blocks, rest) = Block::<BlowfishLe>::slice_as_chunks_mut(data);
    assert!(rest.is_empty(), "Data length must be a multiple of 8 bytes");
    blocks
}

fn read_i32_le(data: &[u8], index: usize) -> i32 {
    i32::from_le_bytes(data[index..index + 4].try_into().unwrap())
}

fn write_i32_le(data: &mut [u8], index: usize, value: i32) {
    data[index..index + 4].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_of_a_bad_length_is_refused() {
        for (len, ok) in [(0, false), (3, false), (4, true), (56, true), (57, false)] {
            let key = vec![1; len];
            assert_eq!(NewCrypt::try_new(&key).is_some(), ok, "{len} bytes");
        }
    }
}
