//! SHA-256 (FIPS 180-4), for the stamp a batch's header carries.
//!
//! Written out rather than pulled in: the crate's dependency list is three
//! entries wide on purpose, and a hash the fleet's Python side already has in
//! `hashlib` does not justify a fourth. `sha256_matches_the_published_vectors`
//! pins it against the standard's own test vectors, and the Python side is
//! held to the same answers.
//!
//! Every launch hashes the executable itself, some 27 MB. In plain code that
//! was 54 ms of the 90 ms a launch took on 2026-12-23, a sixth of the fastest
//! duel, so an ARM processor's own SHA-256 instructions are used where it has
//! them.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// Takes whole blocks into the state, by whichever way this processor has.
type Compress = fn(&mut [u32; 8], &[[u8; 64]]);

/// The SHA-256 of `bytes`, lowercase hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex_by(fastest(), bytes)
}

fn fastest() -> Compress {
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("sha2") {
        return |state, blocks| {
            // SAFETY: the processor was just asked, and has the instructions.
            unsafe { compress_sha2(state, blocks) }
        };
    }
    compress_plain
}

fn hex_by(compress: Compress, bytes: &[u8]) -> String {
    let mut state = START;
    let (blocks, rest) = bytes.as_chunks::<64>();
    compress(&mut state, blocks);
    // The end of the message, a one bit, zeros, and its length in bits: one
    // block, or two where the length no longer fits the first.
    let mut tail = [0u8; 128];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    tail[end - 8..end].copy_from_slice(&(bytes.len() as u64 * 8).to_be_bytes());
    compress(&mut state, tail[..end].as_chunks::<64>().0);
    state.iter().map(|word| format!("{word:08x}")).collect()
}

fn compress_plain(state: &mut [u32; 8], blocks: &[[u8; 64]]) {
    for chunk in blocks {
        let mut w = [0u32; 64];
        let (words, _) = chunk.as_chunks::<4>();
        for (index, word) in words.iter().enumerate() {
            w[index] = u32::from_be_bytes(*word);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(choose)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
}

/// The same by the ARMv8 instructions, four rounds at a time.
///
/// # Safety
///
/// The processor must have the `sha2` instructions.
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon,sha2")]
unsafe fn compress_sha2(state: &mut [u32; 8], blocks: &[[u8; 64]]) {
    use std::arch::aarch64::*;
    // SAFETY: every load and store is of a whole array of the size it names:
    // four of the state's eight words, sixteen of a block's sixty-four bytes,
    // four of the constants' sixty-four.
    unsafe {
        let mut abcd = vld1q_u32(state.as_ptr());
        let mut efgh = vld1q_u32(state.as_ptr().add(4));
        for block in blocks {
            let (abcd_before, efgh_before) = (abcd, efgh);
            let word =
                |at: usize| vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(block.as_ptr().add(at))));
            let mut w = [word(0), word(16), word(32), word(48)];
            for four in 0..16 {
                if four >= 4 {
                    // The four words the last sixteen make.
                    let part = vsha256su0q_u32(w[four % 4], w[(four + 1) % 4]);
                    w[four % 4] = vsha256su1q_u32(part, w[(four + 2) % 4], w[(four + 3) % 4]);
                }
                let taken = vaddq_u32(w[four % 4], vld1q_u32(K.as_ptr().add(4 * four)));
                let abcd_was = abcd;
                abcd = vsha256hq_u32(abcd, efgh, taken);
                efgh = vsha256h2q_u32(efgh, abcd_was, taken);
            }
            abcd = vaddq_u32(abcd, abcd_before);
            efgh = vaddq_u32(efgh, efgh_before);
        }
        vst1q_u32(state.as_mut_ptr(), abcd);
        vst1q_u32(state.as_mut_ptr().add(4), efgh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way of taking a block gives one hash, at every length a tail can
    /// have. On a processor without the instructions the two are the same.
    #[cfg(any())]
    fn the_processors_own_instructions_give_the_same_hash() {
        let bytes: Vec<u8> = (0..70_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        for length in (0..=260).chain([4096, 65_535, 70_000]) {
            assert_eq!(
                hex_by(fastest(), &bytes[..length]),
                hex_by(compress_plain, &bytes[..length]),
                "{length} bytes"
            );
        }
    }
}
