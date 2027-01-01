//! The globe's pixels without a graphics processor, and the minimap on every page.
//!
//! `planetSoftFill` (web/assets/app_setup.js) in vector instructions: four
//! pixels are placed at once, a pixel's four channels are blended at once, and
//! four pixels that one face of the ground has are written at once (`together`).
//! It is no part of the engine. `tools/globe_fill.py` builds it by itself, eight
//! kilobytes, and writes it into the script beside the loop it stands in for;
//! `beta/globe_soft_test.py` holds the two to the same picture. What it reads and
//! writes is laid out in its memory by `planetSoftRoom`, and `Frame` is filled in
//! by `planetSoftFillFast`, field for field. The minimap projects two
//! directions at a time (`mini`, tested in `beta/minimap_look_test.py`).
#![no_std]
use core::arch::wasm32::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unreachable()
}

/// What one picture is made of. A face that is not on the stage has no `ids`.
#[repr(C)]
pub struct Frame {
    out: *mut u32,
    toward: *const f32,
    spread: *const f32,
    ocean: *const u32,
    from: *const i32,
    to: *const i32,
    /// Zero for unseen ground. Otherwise RGB with the mark and tint flags
    /// cleared in the high byte. Restore opaque alpha before painting.
    colour: *const u32,
    tint: *const u32,
    tinted: *const i32,
    mark_x: *const f32,
    mark_y: *const f32,
    mark_step: *const f32,
    slot_x: *const i32,
    slot_y: *const i32,
    ids: [*const u16; 6],
    inks: [[*const u32; 6]; 3],
    sheet: [*const u32; 3],
    column: *const u16,
    width: i32,
    top: i32,
    rows: i32,
    left: i32,
    oceans: i32,
    size: i32,
    slot: i32,
    sheet_wide: i32,
    steps: f32,
    r: f32,
    x: f32,
    y: f32,
    outward: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
}

/// No tile: `PLANET_SOFT_NOBODY`.
const NOBODY: usize = 65535;

/// How much of the left texel and of the right one, by the sixteenth between them.
#[repr(align(16))]
struct Across([[u16; 8]; 16]);
static ACROSS: Across = {
    let mut parts = [[0u16; 8]; 16];
    let mut i = 0;
    while i < 16 {
        let mut k = 0;
        while k < 4 {
            parts[i][k] = 16 - i as u16;
            parts[i][k + 4] = i as u16;
            k += 1;
        }
        i += 1;
    }
    Across(parts)
};

/// The texels a pixel lies between: two, and the two below them.
#[inline(always)]
unsafe fn four(ink: *const u32, line: usize) -> v128 {
    v128_load64_lane::<1>(
        v128_load64_zero(ink as *const u64),
        ink.add(line) as *const u64,
    )
}

/// The left and right contributions to a pixel, one RGBA in each half.
#[inline(always)]
unsafe fn weighted(texels: v128, fa: i32, fb: i32) -> v128 {
    // Down and then across: 255 times 16 times 16 is the most a lane has to hold.
    let near = u16x8_extend_low_u8x16(texels);
    let far = u16x8_extend_high_u8x16(texels);
    let down = i16x8_add(
        i16x8_shl(near, 4),
        i16x8_mul(i16x8_sub(far, near), i16x8_splat(fb as i16)),
    );
    i16x8_mul(
        down,
        v128_load(ACROSS.0.as_ptr().add(fa as usize) as *const v128),
    )
}

/// Lay two premultiplied colours over their backgrounds. Each half has
/// its own opacity. Clamp before another layer or with the final
/// saturating store. The sum of two bytes fits a signed lane.
#[inline(always)]
unsafe fn blend(ink: v128, c: v128) -> v128 {
    let alpha = i16x8_shuffle::<3, 3, 3, 3, 7, 7, 7, 7>(ink, ink);
    let rest = i16x8_sub(i16x8_sub(i16x8_splat(256), alpha), u16x8_shr(alpha, 7));
    i16x8_add(u16x8_shr(i16x8_mul(c, rest), 8), ink)
}

/// For a single mark or edge pixel only the lower half is used.
#[inline(always)]
unsafe fn laid(texels: v128, fa: i32, fb: i32, dim: i32, c: v128) -> v128 {
    let across = weighted(texels, fa, fb);
    let mut ink = u16x8_shr(i16x8_add(across, i64x2_shuffle::<1, 1>(across, across)), 8);
    if dim != 256 {
        ink = u16x8_shr(i16x8_mul(ink, i16x8_splat(dim as i16)), 8);
    }
    blend(ink, c)
}

/// The same for one pixel by itself.
#[inline(always)]
unsafe fn over(texels: v128, fa: i32, fb: i32, dim: i32, c: u32) -> u32 {
    let sum = laid(
        texels,
        fa,
        fb,
        dim,
        u16x8_extend_low_u8x16(i32x4_splat(c as i32)),
    );
    i32x4_extract_lane::<0>(u8x16_narrow_i16x8(sum, sum)) as u32 | 0xff00_0000
}

/// A tile's mark, and the tint a lens lays over it, for one pixel. Rarely called
/// since `together`, so it is kept once: inlined it was 2.4 kilobytes of a script
/// every visitor loads.
#[inline(never)]
unsafe fn marked(f: &Frame, mut c: u32, cell: usize, x: i32, y: i32, what: u8) -> u32 {
    if what & 1 != 0 {
        let step = *f.mark_step.add(cell);
        let level = usize::from(step >= 1.8) + usize::from(step >= 3.6);
        let small = 1.0 / (1 << level) as f32;
        let most = ((f.slot >> level) - 2) as f32;
        let u = (x as f32 * step + *f.mark_x.add(cell) + 0.5) * small - 0.5;
        let v = (y as f32 * step + *f.mark_y.add(cell) + 0.5) * small - 0.5;
        if u >= 0.5 && v >= 0.5 && u <= most && v <= most {
            let wide = (f.sheet_wide >> level) as usize;
            let (iu, iv) = (u as i32, v as i32);
            let row = ((*f.slot_y.add(cell) >> level) + iv) as usize;
            let column = ((*f.slot_x.add(cell) >> level) + iu) as usize;
            let ink = (*f.sheet.get_unchecked(level)).add(row * wide + column);
            let (fa, fb) = ((u - iu as f32) * 16.0, (v - iv as f32) * 16.0);
            let dim = if what & 4 != 0 { 133 } else { 256 }; // .52: out of sight
            let texels = four(ink, wide);
            if v128_any_true(texels) {
                c = over(texels, fa as i32, fb as i32, dim, c);
            }
        }
    }
    if what & 2 != 0 {
        let more = *f.tinted.add(cell);
        let tint = *f.tint.add(cell);
        let under = u16x8_extend_low_u8x16(i32x4_splat(c as i32));
        let above = u16x8_extend_low_u8x16(i32x4_splat(tint as i32));
        let sum = i16x8_add(
            i16x8_mul(under, i16x8_splat((256 - more) as i16)),
            i16x8_mul(above, i16x8_splat(more as i16)),
        );
        let sum = u16x8_shr(sum, 8);
        c = i32x4_extract_lane::<0>(u8x16_narrow_i16x8(sum, sum)) as u32 | 0xff00_0000;
    }
    c
}

/// Four pixels at once, where one face has them all and they look at texels of one
/// size, or false. Each is given what it would have been given by itself. Three
/// groups in four are of one tile, two in three have no line on them, and a colour
/// that stays in a vector from its tile to the picture is not handed to and fro
/// between the processor's two sets of registers.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn together(
    f: &Frame,
    line: *mut u32,
    sea: *const u32,
    x: i32,
    y: i32,
    z: v128,
    faces: &[i32; 4],
    across: &[i32; 4],
    down: &[i32; 4],
) -> bool {
    let face = faces[0];
    if face != faces[1] || face != faces[2] || face != faces[3] {
        return false;
    }
    let (face, size) = (face as usize, f.size as usize);
    let ids = *f.ids.get_unchecked(face);
    let to = line.add(x as usize);
    let ocean = || {
        for i in 0..4 {
            *to.add(i) = *sea.add(((x + i as i32 - f.left) >> 2) as usize);
        }
        true
    };
    if ids.is_null() {
        return ocean();
    }
    let place = |by: &[i32; 4], i: usize| *f.column.add(*by.get_unchecked(i) as usize) as i32;
    let a = [
        place(across, 0),
        place(across, 1),
        place(across, 2),
        place(across, 3),
    ];
    let b = [
        place(down, 0),
        place(down, 1),
        place(down, 2),
        place(down, 3),
    ];
    let tile = |i: usize| {
        *ids.add(((b[i] + 8) >> 4) as usize * size + ((a[i] + 8) >> 4) as usize) as usize
    };
    let cells = [tile(0), tile(1), tile(2), tile(3)];
    // A missing tile has no colour to read. At an edge the pixels
    // take the single-pixel path below.
    if cells[0] == NOBODY || cells[1] == NOBODY || cells[2] == NOBODY || cells[3] == NOBODY {
        return false;
    }
    let colour = |i: usize| *f.colour.add(cells[i]);
    let colours = u32x4(colour(0), colour(1), colour(2), colour(3));
    if !i32x4_all_true(colours) {
        return !v128_any_true(colours) && ocean();
    }
    let mut level = 0;
    if f.spread.is_null() {
        let near = i32x4_bitmask(f32x4_ge(z, f32x4_splat(0.55)));
        if near != 15 {
            let far = i32x4_bitmask(f32x4_lt(z, f32x4_splat(0.27)));
            if near != 0 || (far != 0 && far != 15) {
                return false;
            }
            level = if far == 15 { 2 } else { 1 };
        }
    }
    let (mut p, mut q, wide) = (a, b, size >> level);
    if level != 0 {
        let last = ((wide as i32) << 4) - 17;
        for i in 0..4 {
            p[i] = (((a[i] + 8) >> level) - 8).clamp(0, last);
            q[i] = (((b[i] + 8) >> level) - 8).clamp(0, last);
        }
    }
    let inks = *f.inks.get_unchecked(level).get_unchecked(face);
    let look = |i: usize| {
        four(
            inks.add((q[i] >> 4) as usize * wide + (p[i] >> 4) as usize),
            wide,
        )
    };
    let texels = [look(0), look(1), look(2), look(3)];

    let inked = v128_any_true(v128_or(
        v128_or(texels[0], texels[1]),
        v128_or(texels[2], texels[3]),
    ));
    // The four colours also tell whether any pixel needs a mark
    // or a tint. Only those groups need to compare tile numbers.
    let bits = u32x4_shr(v128_not(colours), 24);
    let flagged = v128_any_true(bits);
    let bare = v128_or(colours, i32x4_splat(0xff00_0000u32 as i32));
    if !inked && !flagged {
        v128_store(to as *mut v128, bare);
        return true;
    }
    let (mut low, mut high) = (u16x8_extend_low_u8x16(bare), u16x8_extend_high_u8x16(bare));
    // Finish the horizontal interpolation for two pixels together.
    let pair = |a: v128, b: v128| {
        let left = i64x2_shuffle::<0, 2>(a, b);
        let right = i64x2_shuffle::<1, 3>(a, b);
        u16x8_shr(i16x8_add(left, right), 8)
    };
    if inked {
        // A mark may still go over these lines.
        let sample = |i: usize| weighted(texels[i], p[i] & 15, q[i] & 15);
        low = i16x8_min(blend(pair(sample(0), sample(1)), low), i16x8_splat(255));
        high = i16x8_min(blend(pair(sample(2), sample(3)), high), i16x8_splat(255));
    }
    let store = |low, high| {
        let pixels = u8x16_narrow_i16x8(low, high);
        v128_store(
            to as *mut v128,
            v128_or(pixels, i32x4_splat(0xff00_0000u32 as i32)),
        );
    };
    if !flagged {
        store(low, high);
        return true;
    }
    let one = cells[0] == cells[1] && cells[0] == cells[2] && cells[0] == cells[3];
    let first = i32x4_extract_lane::<0>(bits) as u8;
    let single = one && first & 2 == 0;
    if single {
        // One tile's mark, and one row of it.
        let cell = cells[0];
        let step = *f.mark_step.add(cell);
        let level = usize::from(step >= 1.8) + usize::from(step >= 3.6);
        let small = 1.0 / (1 << level) as f32;
        let most = ((f.slot >> level) - 2) as f32;
        let v = (y as f32 * step + *f.mark_y.add(cell) + 0.5) * small - 0.5;
        if v >= 0.5 && v <= most {
            let pixels = f32x4_convert_i32x4(i32x4_add(i32x4_splat(x), i32x4(0, 1, 2, 3)));
            let u = f32x4_sub(
                f32x4_mul(
                    f32x4_add(
                        f32x4_add(
                            f32x4_mul(pixels, f32x4_splat(step)),
                            f32x4_splat(*f.mark_x.add(cell)),
                        ),
                        f32x4_splat(0.5),
                    ),
                    f32x4_splat(small),
                ),
                f32x4_splat(0.5),
            );
            let on = i32x4_bitmask(v128_and(
                f32x4_ge(u, f32x4_splat(0.5)),
                f32x4_le(u, f32x4_splat(most)),
            ));
            if on != 0 {
                // A point on the sheet is positive and bounded by the slot.
                // Scaling by 16 is exact. The low four bits give the fraction.
                let scaled = i32x4_trunc_sat_f32x4(f32x4_mul(u, f32x4_splat(16.0)));
                let mut texel = [0i32; 4];
                v128_store(texel.as_mut_ptr() as *mut v128, scaled);
                let iv = v as i32;
                let fb = ((v - iv as f32) * 16.0) as i32;
                let wide = (f.sheet_wide >> level) as usize;
                let row = ((*f.slot_y.add(cell) >> level) + iv) as usize;
                let column = *f.slot_x.add(cell) >> level;
                let from = (*f.sheet.get_unchecked(level)).add(row * wide);
                let dim = if first & 4 != 0 { 133 } else { 256 };
                // A pixel off the mark is transparent. Never read outside
                // the slot. Its four fraction bits still give a valid weight.
                let sample = |i: usize| {
                    if on & (1 << i) == 0 {
                        i32x4_splat(0)
                    } else {
                        four(from.add((column + (texel[i] >> 4)) as usize), wide)
                    }
                };
                let touched = [sample(0), sample(1), sample(2), sample(3)];
                if v128_any_true(v128_or(
                    v128_or(touched[0], touched[1]),
                    v128_or(touched[2], touched[3]),
                )) {
                    let apply = |i: usize, c: v128| {
                        let mut ink = pair(
                            weighted(touched[i], texel[i] & 15, fb),
                            weighted(touched[i + 1], texel[i + 1] & 15, fb),
                        );
                        if dim != 256 {
                            ink = u16x8_shr(i16x8_mul(ink, i16x8_splat(dim as i16)), 8);
                        }
                        blend(ink, c)
                    };
                    low = apply(0, low);
                    high = apply(2, high);
                }
            }
        }
    }
    store(low, high);
    if !single {
        let whats = [
            first,
            i32x4_extract_lane::<1>(bits) as u8,
            i32x4_extract_lane::<2>(bits) as u8,
            i32x4_extract_lane::<3>(bits) as u8,
        ];
        for i in 0..4 {
            if whats[i] != 0 {
                *to.add(i) = marked(f, *to.add(i), cells[i], x + i as i32, y, whats[i]);
            }
        }
    }
    true
}

/// Cube face, distance along its axis and coordinates on it
/// (`planetGpuMapFaceCoords`). Adjacent pixels usually share an axis.
#[inline(always)]
unsafe fn face_coords(dx: v128, dy: v128, dz: v128) -> (v128, v128, v128, v128) {
    let (ax, ay, az) = (f32x4_abs(dx), f32x4_abs(dy), f32x4_abs(dz));
    let on_x = v128_and(f32x4_ge(ax, ay), f32x4_ge(ax, az));
    let on_y = v128_andnot(f32x4_ge(ay, az), on_x);
    let positive = |v| f32x4_gt(v, f32x4_splat(0.0));
    let turned = |by, pos| v128_bitselect(by, f32x4_neg(by), pos);
    // Faces are +X, -X, +Y, -Y, +Z, -Z. A true lane adds -1.
    let face = |odd, pos| i32x4_add(i32x4_splat(odd), pos);
    if i32x4_all_true(on_x) {
        let pos = positive(dx);
        (face(1, pos), ax, turned(f32x4_neg(dz), pos), f32x4_neg(dy))
    } else if i32x4_all_true(on_y) {
        let pos = positive(dy);
        (face(3, pos), ay, dx, turned(dz, pos))
    } else if !v128_any_true(v128_or(on_x, on_y)) {
        let pos = positive(dz);
        (face(5, pos), az, turned(dx, pos), f32x4_neg(dy))
    } else {
        // At a seam select independently, with X then Y winning ties.
        let pick = |x, y, z| v128_bitselect(x, v128_bitselect(y, z, on_y), on_x);
        let axis = pick(dx, dy, dz);
        let pos = positive(axis);
        let odd = pick(i32x4_splat(1), i32x4_splat(3), i32x4_splat(5));
        let s = v128_bitselect(
            dx,
            turned(v128_bitselect(f32x4_neg(dz), dx, on_x), pos),
            on_y,
        );
        let t = v128_bitselect(turned(dz, pos), f32x4_neg(dy), on_y);
        (i32x4_add(odd, pos), f32x4_abs(axis), s, t)
    }
}

/// # Safety
/// Every pointer of `f` is into this module's memory, to as much as its field is
/// read for, and 16 bytes more are there to read behind `toward` and `spread`.
#[no_mangle]
pub unsafe extern "C" fn fill(f: &Frame) {
    let size = f.size as usize;
    let steps = f32x4_splat(f.steps);
    let (mut faces, mut across, mut down) = ([0i32; 4], [0i32; 4], [0i32; 4]);
    let mut at = 0usize;
    for row in 0..f.rows {
        let y = f.top + row;
        let v = (f.y - y as f32 - 0.5) / f.r;
        let (mut x, end) = (*f.from.add(row as usize), *f.to.add(row as usize));
        let sea = f.ocean.add(((row >> 2) * f.oceans) as usize);
        let line = f.out.add((y * f.width) as usize);
        while x < end {
            // Where on the ball four pixels look.
            let count = (end - x).min(4);
            let z = v128_load(f.toward.add(at) as *const v128);
            let pixels = f32x4_convert_i32x4(i32x4_add(i32x4_splat(x), i32x4(0, 1, 2, 3)));
            let mut h = f32x4_mul(
                f32x4_sub(pixels, f32x4_splat(f.x - 0.5)),
                f32x4_splat(1.0 / f.r),
            );
            let mut w = f32x4_splat(v);
            if !f.spread.is_null() {
                let k = v128_load(f.spread.add(at) as *const v128);
                h = f32x4_mul(h, k);
                w = f32x4_mul(w, k);
            }
            let along = |i: usize| {
                f32x4_add(
                    f32x4_add(
                        f32x4_mul(f32x4_splat(f.outward[i]), z),
                        f32x4_mul(f32x4_splat(f.right[i]), h),
                    ),
                    f32x4_mul(f32x4_splat(f.up[i]), w),
                )
            };
            let (which, major, s, t) = face_coords(along(0), along(1), along(2));
            let scale = f32x4_div(steps, major);
            let place = |by: v128| i32x4_trunc_sat_f32x4(f32x4_add(f32x4_mul(by, scale), steps));
            v128_store(faces.as_mut_ptr() as *mut v128, which);
            v128_store(across.as_mut_ptr() as *mut v128, place(s));
            v128_store(down.as_mut_ptr() as *mut v128, place(t));
            if count == 4 && together(f, line, sea, x, y, z, &faces, &across, &down) {
                x += 4;
                at += 4;
                continue;
            }
            // Where two faces meet, or some of the four are ground nobody has seen.
            for i in 0..count as usize {
                let pixel = x + i as i32;
                let face = *faces.get_unchecked(i) as usize;
                let a = *f.column.add(*across.get_unchecked(i) as usize) as i32;
                let b = *f.column.add(*down.get_unchecked(i) as usize) as i32;
                let ids = *f.ids.get_unchecked(face);
                let cell = if ids.is_null() {
                    NOBODY
                } else {
                    *ids.add(((b + 8) >> 4) as usize * size + ((a + 8) >> 4) as usize) as usize
                };
                let mut c = if cell == NOBODY {
                    0
                } else {
                    *f.colour.add(cell)
                };
                if c == 0 {
                    *line.add(pixel as usize) = *sea.add(((pixel - f.left) >> 2) as usize);
                    continue;
                }
                let what = (!c >> 24) as u8;
                c |= 0xff00_0000;
                // Toward the edge a pixel covers several texels: there it looks
                // at fewer, larger ones.
                let (mut level, mut wide, mut p, mut q) = (0usize, size, a, b);
                let toward = *f.toward.add(at + i);
                if f.spread.is_null() && toward < 0.55 {
                    level = if toward < 0.27 { 2 } else { 1 };
                    wide = size >> level;
                    let last = ((wide as i32) << 4) - 17;
                    p = (((a + 8) >> level) - 8).clamp(0, last);
                    q = (((b + 8) >> level) - 8).clamp(0, last);
                }
                let inks = *f.inks.get_unchecked(level).get_unchecked(face);
                let ink = inks.add((q >> 4) as usize * wide + (p >> 4) as usize);
                let texels = four(ink, wide);
                if v128_any_true(texels) {
                    c = over(texels, p & 15, q & 15, 256, c);
                }
                if what != 0 {
                    c = marked(f, c, cell, pixel, y, what);
                }
                *line.add(pixel as usize) = c;
            }
            x += count;
            at += count as usize;
        }
    }
}

/// The minimap. `ways` holds a direction at the middle of each pixel and
/// one extra row and column for the four looks around an edge.
///
/// # Safety
/// The page lays out disjoint buffers before calling. `spans` contains
/// start and end offsets for every row. The directions are triples
/// of floats on a (width+1) by (height+1) grid. Both colour buffers have
/// width*height words. Map and shade contain side*side and colors entries
/// respectively, with positive dimensions. The two output buffers must
/// be initialized, including pixels outside each row's span.
#[no_mangle]
pub unsafe extern "C" fn mini(
    ways: *const f32,
    spans: *const u32,
    middles: *mut u32,
    out: *mut u32,
    map: *const u16,
    shade: *const u32,
    colors: usize,
    width: usize,
    height: usize,
    side: usize,
    ox: f64,
    oy: f64,
    oz: f64,
    rx: f64,
    ry: f64,
    rz: f64,
    ux: f64,
    uy: f64,
    uz: f64,
) {
    let palette = core::slice::from_raw_parts(shade, colors);
    let half = f64x2_splat((side / 2) as f64);
    // The two lanes are two adjacent pixels or two samples at a colour
    // boundary. A change in precision or in the order of operations can
    // round a direction into a different cell than the script would.
    let stride = 3 * (width + 1);
    let look = |d: v128, h: v128, v: v128| -> [u32; 2] {
        let axis = |o: f64, r: f64, u: f64| {
            f64x2_add(
                f64x2_add(f64x2_mul(f64x2_splat(o), d), f64x2_mul(f64x2_splat(r), h)),
                f64x2_mul(f64x2_splat(u), v),
            )
        };
        let (x, y, z) = (axis(ox, rx, ux), axis(oy, ry, uy), axis(oz, rz, uz));
        let k = f64x2_div(
            half,
            f64x2_add(f64x2_add(f64x2_abs(x), f64x2_abs(y)), f64x2_abs(z)),
        );
        let neg = |n: v128| f64x2_lt(n, f64x2_splat(0.0));
        let back = neg(z);
        let (a, b) = (f64x2_mul(x, k), f64x2_mul(y, k));
        // The back of the globe folds over the four corners of the
        // square map, as in planetMiniLookPixels.
        let point = |p: v128, q: v128| {
            let folded = f64x2_sub(half, f64x2_abs(q));
            let signed = v128_bitselect(f64x2_neg(folded), folded, neg(p));
            let pos = v128_bitselect(signed, p, back);
            u32x4_min(
                u32x4_trunc_sat_f64x2_zero(f64x2_add(pos, half)),
                u32x4_splat((side - 1) as u32),
            )
        };
        let cell = i32x4_add(
            point(a, b),
            i32x4_mul(point(b, a), u32x4_splat(side as u32)),
        );
        let ink = |i: u32| {
            palette
                .get(*map.add(i as usize) as usize)
                .copied()
                .unwrap_or(0)
        };
        [
            ink(u32x4_extract_lane::<0>(cell)),
            ink(u32x4_extract_lane::<1>(cell)),
        ]
    };
    let at = |i: usize| f64::from(*ways.add(i));
    let row = |y: usize| *spans.add(2 * y) as usize..*spans.add(2 * y + 1) as usize;
    for y in 0..height {
        let pixels = row(y);
        let mut pixel = pixels.start;
        while pixel < pixels.end {
            let i = 3 * (pixel + y);
            // A direction is three adjacent floats. Read exactly two,
            // including the extra column if the last pixel is unpaired.
            let a = v128_load(ways.add(i).cast());
            let b = v128_load64_zero(ways.add(i + 4).cast());
            let [one, two] = look(
                f64x2_promote_low_f32x4(i32x4_shuffle::<0, 3, 0, 0>(a, a)),
                f64x2_promote_low_f32x4(i32x4_shuffle::<1, 4, 0, 0>(a, b)),
                f64x2_promote_low_f32x4(i32x4_shuffle::<2, 5, 0, 0>(a, b)),
            );
            *middles.add(pixel) = one;
            if pixel + 1 < pixels.end {
                *middles.add(pixel + 1) = two;
            }
            pixel += 2;
        }
    }
    for y in 0..height {
        let pixels = row(y);
        for pixel in pixels.clone() {
            let own = *middles.add(pixel);
            if (pixel == pixels.start || own == *middles.add(pixel - 1))
                && (pixel + 1 == pixels.end || own == *middles.add(pixel + 1))
                && (y == 0 || own == *middles.add(pixel - width))
                && (y + 1 == height || own == *middles.add(pixel + width))
            {
                *out.add(pixel) = own;
                continue;
            }
            let i = 3 * (pixel + y);
            // At a colour change, take the same four looks an eighth
            // of a pixel one way and three the other, turning a quarter
            // turn each time. Average the packed channels as on the page.
            let sample = |j: usize, across: v128, down: v128| {
                let a = at(j);
                let az = f64x2_splat((at(j + 3) - a) / 8.0);
                let dz = f64x2_splat((at(j + stride) - a) / 8.0);
                f64x2_add(
                    f64x2_add(f64x2_splat(a), f64x2_mul(across, az)),
                    f64x2_mul(down, dz),
                )
            };
            let (mut odd, mut even) = (0x20002, 2u32);
            let pair =
                |a: v128, d: v128| look(sample(i, a, d), sample(i + 1, a, d), sample(i + 2, a, d));
            let a = f64x2(-1., 3.);
            let d = f64x2(-3., -1.);
            for [one, two] in [pair(a, d), pair(f64x2_neg(a), f64x2_neg(d))] {
                odd += (one & 0xff00ff) + (two & 0xff00ff);
                even += ((one >> 8) & 255) + ((two >> 8) & 255);
            }
            *out.add(pixel) = 0xff000000 | ((odd >> 2) & 0xff00ff) | ((even >> 2) << 8);
        }
    }
}
