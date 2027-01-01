//! DES block encryption, used only for RFB VNC Authentication (security type 2).
//!
//! A small, self-contained implementation of single-block DES-ECB encryption. DES is
//! cryptographically broken as a cipher, but the RFB protocol mandates it for the VNC
//! Authentication challenge-response.

const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6,
    64, 56, 48, 40, 32, 24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, 61,
    53, 45, 37, 29, 21, 13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];

const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30,
    37, 5, 45, 13, 53, 21, 61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27,
    34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];

const PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60,
    52, 44, 36, 63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29,
    21, 13, 5, 28, 20, 12, 4,
];

const PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52,
    31, 37, 47, 55, 30, 40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];

const E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, 16, 17, 18,
    19, 20, 21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];

const P: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19,
    13, 30, 6, 22, 11, 4, 25,
];

const SHIFTS: [u8; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];

const SBOX: [u8; 512] = [
    14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11,
    9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9, 1, 7, 5,
    11, 3, 14, 10, 0, 6, 13, 15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15,
    2, 8, 14, 12, 0, 1, 10, 6, 9, 11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13,
    8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9, 10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11,
    4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11, 15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1,
    2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12, 7, 13, 14, 3, 0, 6,
    9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10, 14, 9, 10, 6,
    9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11, 12, 7,
    2, 14, 2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0,
    15, 10, 3, 9, 8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7, 1, 14,
    2, 13, 6, 15, 0, 9, 10, 4, 5, 3, 12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15,
    4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11, 3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13,
    11, 6, 4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7, 6, 0, 8, 13, 4, 11, 2, 14, 15, 0, 8, 13, 3, 12,
    9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15, 8, 6, 1, 4, 11, 13, 12, 3,
    7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12, 13, 2,
    8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14,
    9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10, 8, 13, 15, 12,
    9, 0, 3, 5, 6, 11,
];

fn byte_bits(block: &[u8; 8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    for b in block {
        for k in 0..8 {
            out.push((b >> (7 - k)) & 1);
        }
    }
    out
}

fn permute(bits: &[u8], table: &[u8], out: &mut Vec<u8>) {
    for t in table {
        out.push(bits[(t - 1) as usize]);
    }
}

fn subkeys(key: &[u8; 8]) -> Vec<u8> {
    let key_bits = byte_bits(key);
    let mut permuted = Vec::with_capacity(56);
    permute(&key_bits, &PC1, &mut permuted);
    let mut c = permuted[..28].to_vec();
    let mut d = permuted[28..].to_vec();
    let mut keys = Vec::with_capacity(16 * 48);
    for shift in SHIFTS {
        let s = shift as usize;
        c = [&c[s..], &c[..s]].concat();
        d = [&d[s..], &d[..s]].concat();
        let mut cd = Vec::with_capacity(56);
        cd.extend_from_slice(&c);
        cd.extend_from_slice(&d);
        permute(&cd, &PC2, &mut keys);
    }
    keys
}

/// Encrypts one 8-byte block with the 8-byte `key` (DES-ECB, no padding).
pub fn encrypt_block(key: &[u8; 8], block: &[u8; 8]) -> [u8; 8] {
    let ks = subkeys(key);
    let plain_bits = byte_bits(block);
    let mut ip = Vec::with_capacity(64);
    permute(&plain_bits, &IP, &mut ip);
    let mut l = ip[..32].to_vec();
    let mut r = ip[32..].to_vec();
    for round in 0..16 {
        let mut expanded = Vec::with_capacity(48);
        permute(&r, &E, &mut expanded);
        let base = round * 48;
        let mixed: Vec<u8> = expanded
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ ks[base + i])
            .collect();
        let mut substituted = Vec::with_capacity(32);
        for bx in 0..8 {
            let o = bx * 6;
            let row = ((mixed[o] as usize) << 1) | mixed[o + 5] as usize;
            let col = ((mixed[o + 1] as usize) << 3)
                | ((mixed[o + 2] as usize) << 2)
                | ((mixed[o + 3] as usize) << 1)
                | mixed[o + 4] as usize;
            let v = SBOX[bx * 64 + row * 16 + col];
            for k in 0..4 {
                substituted.push((v >> (3 - k)) & 1);
            }
        }
        let mut f = Vec::with_capacity(32);
        permute(&substituted, &P, &mut f);
        let nr: Vec<u8> = l.iter().zip(f.iter()).map(|(a, b)| a ^ b).collect();
        l = r;
        r = nr;
    }
    let mut pre = Vec::with_capacity(64);
    pre.extend_from_slice(&r);
    pre.extend_from_slice(&l);
    let mut final_bits = Vec::with_capacity(64);
    permute(&pre, &FP, &mut final_bits);
    let mut out = [0u8; 8];
    for i in 0..8 {
        let mut byte = 0u8;
        for j in 0..8 {
            byte = (byte << 1) | final_bits[i * 8 + j];
        }
        out[i] = byte;
    }
    out
}

/// Reverses the bit order of one byte (RFB sends the VNC Authentication key bit-reversed).
pub fn reverse_bits(b: u8) -> u8 {
    let mut out = 0u8;
    for i in 0..8 {
        out = (out << 1) | ((b >> i) & 1);
    }
    out
}

/// Builds the 8-byte DES key RFB uses for a VNC password: bytes truncated or zero-padded to
/// eight, each with its bits reversed.
pub fn rfb_key(password: &str) -> [u8; 8] {
    let mut key = [0u8; 8];
    for (i, b) in password.as_bytes().iter().take(8).enumerate() {
        key[i] = reverse_bits(*b);
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let b = hex.as_bytes();
        (0..b.len() / 2)
            .map(|i| {
                let hi = (b[i * 2] as char).to_digit(16).unwrap() as u8;
                let lo = (b[i * 2 + 1] as char).to_digit(16).unwrap() as u8;
                (hi << 4) | lo
            })
            .collect()
    }

    fn enc(key: &str, block: &str) -> Vec<u8> {
        let k: [u8; 8] = hex_bytes(key).try_into().unwrap();
        let p: [u8; 8] = hex_bytes(block).try_into().unwrap();
        encrypt_block(&k, &p).to_vec()
    }

    #[test]
    fn des_encrypts_the_fips_46_3_known_answer_vector() {
        assert_eq!(
            enc("133457799BBCDFF1", "0123456789ABCDEF"),
            hex_bytes("85E813540F0AB405")
        );
    }

    #[test]
    fn des_encrypts_repeated_blocks_independently() {
        assert_eq!(
            enc("0123456789ABCDEF", "4141414141414141"),
            hex_bytes("A827DE10956A609D")
        );
        assert_eq!(
            enc("0123456789ABCDEF", "0123456789ABCDEF"),
            hex_bytes("56CC09E7CFDC4CEF")
        );
    }

    #[test]
    fn des_weak_key_vectors_match() {
        assert_eq!(
            enc("0101010101010101", "4141414141414141"),
            hex_bytes("2ACEA8763F88B3CB")
        );
    }

    #[test]
    fn des_reverse_bits_flips_the_bit_order() {
        assert_eq!(reverse_bits(0x01), 0x80);
        assert_eq!(reverse_bits(0x80), 0x01);
        assert_eq!(reverse_bits(0x3A), 0x5C);
        assert_eq!(reverse_bits(0xFF), 0xFF);
    }

    #[test]
    fn des_rfb_key_truncates_and_pads_to_eight_bytes() {
        let short = rfb_key("abc");
        assert_eq!(short[0], reverse_bits(b'a'));
        assert_eq!(short[1], reverse_bits(b'b'));
        assert_eq!(short[2], reverse_bits(b'c'));
        assert_eq!(short[3..], [0u8; 5]);
        let long = rfb_key("0123456789");
        assert_eq!(long[7], reverse_bits(b'7'));
        assert_eq!(rfb_key(""), [0u8; 8]);
    }
}
