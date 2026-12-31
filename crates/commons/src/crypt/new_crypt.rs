//! Blowfish ECB with 32-bit words packed little-endian.

use blowfish::Blowfish;
use blowfish::cipher::KeyInit;
use cipher::{Block, BlockCipherDecrypt, BlockCipherEncrypt};

type BlowfishLe = Blowfish<byteorder::LE>;

pub struct NewCrypt {
    cipher: BlowfishLe,
}

impl NewCrypt {
    /// # Panics
    ///
    /// When Blowfish cannot take a key of this length.
    #[must_use]
    pub fn new(key: &[u8]) -> Self {
        Self::try_new(key).expect("invalid blowfish key length")
    }

    #[must_use]
    pub fn try_new(key: &[u8]) -> Option<Self> {
        let cipher = BlowfishLe::new_from_slice(key).ok()?;
        Some(Self { cipher })
    }

    pub fn crypt(&self, data: &mut [u8]) {
        self.cipher.encrypt_blocks(blocks(data));
    }

    pub fn decrypt(&self, data: &mut [u8]) {
        self.cipher.decrypt_blocks(blocks(data));
    }

    #[must_use]
    pub fn verify_checksum(data: &[u8]) -> bool {
        let size = data.len();
        if (size & 3) != 0 || size <= 4 {
            return false;
        }
        read_i32_le(data, size - 4) == checksum(data)
    }

    pub fn append_checksum(data: &mut [u8]) {
        write_i32_le(data, data.len() - 4, checksum(data));
    }
}

fn blocks(data: &mut [u8]) -> &mut [Block<BlowfishLe>] {
    let (blocks, rest) = Block::<BlowfishLe>::slice_as_chunks_mut(data);
    assert!(rest.is_empty(), "Data length must be a multiple of 8 bytes");
    blocks
}

fn checksum(data: &[u8]) -> i32 {
    (0..data.len() - 4)
        .step_by(4)
        .fold(0, |sum, at| sum ^ read_i32_le(data, at))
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
