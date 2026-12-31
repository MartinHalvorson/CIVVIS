//! Comparing memory a word at a time.
//!
//! Every comparison of two texts ends in the C library's `memcmp`. A native build
//! has a vector routine for it; for WebAssembly Rust's own library compares one
//! byte after another.

/// The C library's `memcmp`: the difference of the first two bytes that differ, or 0.
///
/// # Safety
///
/// `a` and `b` must each point to `n` readable bytes.
#[inline(always)]
pub unsafe fn compare_memory(a: *const u8, b: *const u8, n: usize) -> i32 {
    let word = |from: *const u8, at: usize| {
        // SAFETY: each caller below stays 8 bytes short of `n`.
        u64::from_le_bytes(unsafe { from.add(at).cast::<[u8; 8]>().read() })
    };
    let half = |from: *const u8, at: usize| {
        // SAFETY: each caller below stays 4 bytes short of `n`.
        u64::from(u32::from_le_bytes(unsafe {
            from.add(at).cast::<[u8; 4]>().read()
        }))
    };
    if n == 0 {
        return 0;
    }
    // Two different names mostly differ at once.
    // SAFETY: there is at least one byte.
    let (x, y) = unsafe { (*a, *b) };
    if x != y {
        return i32::from(x) - i32::from(y);
    }
    if n >= 8 {
        let last = n - 8;
        let mut at = 0;
        while at < last {
            let (x, y) = (word(a, at), word(b, at));
            if x != y {
                return first_difference(x, y);
            }
            at += 8;
        }
        // It may reach back over bytes already found equal.
        return first_difference(word(a, last), word(b, last));
    }
    if n >= 4 {
        let both = |from| half(from, 0) | half(from, n - 4) << 32;
        return first_difference(both(a), both(b));
    }
    for at in 1..n {
        // SAFETY: `at` is less than `n`.
        let (x, y) = unsafe { (*a.add(at), *b.add(at)) };
        if x != y {
            return i32::from(x) - i32::from(y);
        }
    }
    0
}

/// The difference of the first two bytes that differ, the lowest being the first.
#[inline(always)]
fn first_difference(x: u64, y: u64) -> i32 {
    if x == y {
        return 0;
    }
    let from = (x ^ y).trailing_zeros() & !7;
    let byte = |word: u64| (word >> from & 0xff) as i32;
    byte(x) - byte(y)
}

#[cfg(test)]
mod tests {
    use super::compare_memory;

    fn by_the_byte(a: &[u8], b: &[u8]) -> i32 {
        let mut pairs = a.iter().zip(b);
        pairs
            .find(|(x, y)| x != y)
            .map_or(0, |(x, y)| i32::from(*x) - i32::from(*y))
    }

    fn check(a: &[u8], b: &[u8]) {
        assert_eq!(a.len(), b.len());
        // SAFETY: both are as long as it is told.
        let found = unsafe { compare_memory(a.as_ptr(), b.as_ptr(), a.len()) };
        assert_eq!(found, by_the_byte(a, b), "{a:?} {b:?}");
        assert_eq!(found.cmp(&0), a.cmp(b));
    }

    #[test]
    fn it_finds_the_first_difference_wherever_the_two_lie() {
        let text: Vec<u8> = (0..64).map(|at| b'a' + at % 26).collect();
        for length in 0..=40 {
            for (left, right) in [(0, 0), (1, 0), (0, 3), (5, 2)] {
                let a = &[&vec![0; left][..], &text[..length], b"left"].concat();
                let same = &[&vec![9; right][..], &text[..length], b"right"].concat();
                let a = &a[left..left + length];
                check(a, &same[right..right + length]);
                for first in 0..length {
                    for byte in [0, b'a', 0x7f, 0x80, 0xff] {
                        let mut b = same.clone();
                        b[right + first] = byte;
                        // What follows the first difference says the opposite.
                        for later in first + 1..length {
                            b[right + later] = if byte < a[first] { 0xff } else { 0 };
                        }
                        check(a, &b[right..right + length]);
                        check(&b[right..right + length], a);
                    }
                }
            }
        }
    }
}
