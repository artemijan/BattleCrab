//! The client's half of the login encryption, written from the client's side:
//! it checks the server's code, so it must not call it for these steps.

use commons::crypt::NewCrypt;
use num_bigint_dig::BigUint;

const STATIC_BLOWFISH_KEY: [u8; 16] = [
    0x6b, 0x60, 0xcb, 0x5b, 0x82, 0xce, 0x90, 0xb1, 0xcc, 0x2b, 0x6c, 0x55, 0x6c, 0x6c, 0x6c, 0x6c,
];

/// Decrypts the first packet of a connection: `Init`, or a refusal.
pub fn open_first_packet(data: &mut [u8]) {
    NewCrypt::new(&STATIC_BLOWFISH_KEY).decrypt(data);
    dec_xor_pass(data);
}

/// The session cipher and the RSA modulus out of an opened `Init`.
pub fn read_init(init: &[u8]) -> (NewCrypt, BigUint) {
    let modulus = unscramble_modulus(&init[9..9 + 128]);
    (NewCrypt::new(&init[9 + 128 + 16..9 + 128 + 32]), modulus)
}

/// The inverse of `NewCrypt.encXORPass`.
fn dec_xor_pass(data: &mut [u8]) {
    let stop = data.len() - 8;
    let read = |d: &[u8], i: usize| i32::from_le_bytes(d[i..i + 4].try_into().unwrap());
    let mut ecx = read(data, stop);
    let mut pos = stop as isize - 4;
    while pos >= 4 {
        let enc = read(data, pos as usize);
        let edx = enc ^ ecx;
        data[pos as usize..pos as usize + 4].copy_from_slice(&edx.to_le_bytes());
        ecx = ecx.wrapping_sub(edx);
        pos -= 4;
    }
}

/// A packet to send: padded, with its checksum, under the session cipher.
pub fn encrypt(crypt: &NewCrypt, body: &[u8]) -> Vec<u8> {
    let mut size = body.len() + 4;
    size += 8 - (size % 8);
    let mut data = body.to_vec();
    data.resize(size, 0);
    NewCrypt::append_checksum(&mut data);
    crypt.crypt(&mut data);
    data
}

/// The inverse of the server's modulus scramble.
fn unscramble_modulus(scrambled: &[u8]) -> BigUint {
    let mut m: Vec<u8> = scrambled.to_vec();
    for i in 0..0x40 {
        m[0x40 + i] ^= m[i];
    }
    for i in 0..4 {
        m[0x0d + i] ^= m[0x34 + i];
    }
    for i in 0..0x40 {
        m[i] ^= m[0x40 + i];
    }
    for i in 0..4 {
        m.swap(i, 0x4d + i);
    }
    BigUint::from_bytes_be(&m)
}

/// Old-method (128-byte) credential block: user at 0x5E, password at 0x6C,
/// raw-RSA encrypted with the server's public key.
pub fn encrypt_credentials(modulus: &BigUint, user: &str, password: &str) -> [u8; 0x80] {
    let mut plain = [0u8; 0x80];
    plain[0x5E..0x5E + user.len()].copy_from_slice(user.as_bytes());
    plain[0x6C..0x6C + password.len()].copy_from_slice(password.as_bytes());
    let c = BigUint::from_bytes_be(&plain).modpow(&BigUint::from(65537u32), modulus);
    let bytes = c.to_bytes_be();
    let mut out = [0u8; 0x80];
    out[0x80 - bytes.len()..].copy_from_slice(&bytes);
    out
}
