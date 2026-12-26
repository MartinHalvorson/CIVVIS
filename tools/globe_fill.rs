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
    colour: *const u32,
    kind: *const u8,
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

/// Four texels, blended by where between them the pixel is (in sixteenths), then
/// laid over a colour. Their own colours are multiplied by how opaque they are.
/// The colour's four channels are in the lower four lanes, and stay there; the lane
/// of its opacity is nobody's until the pixel is written.
#[inline(always)]
unsafe fn laid(texels: v128, fa: i32, fb: i32, dim: i32, c: v128) -> v128 {
    // Down and then across: 255 times 16 times 16 is the most a lane has to hold.
    let near = u16x8_extend_low_u8x16(texels);
    let far = u16x8_extend_high_u8x16(texels);
    let down = i16x8_add(
        i16x8_shl(near, 4),
        i16x8_mul(i16x8_sub(far, near), i16x8_splat(fb as i16)),
    );
    let across = i16x8_mul(
        down,
        v128_load(ACROSS.0.as_ptr().add(fa as usize) as *const v128),
    );
    let mut ink = u16x8_shr(i16x8_add(across, i64x2_shuffle::<1, 1>(across, across)), 8);
    if dim != 256 {
        ink = u16x8_shr(i16x8_mul(ink, i16x8_splat(dim as i16)), 8);
    }
    let alpha = i16x8_shuffle::<3, 3, 3, 3, 3, 3, 3, 3>(ink, ink);
    let rest = i16x8_sub(i16x8_sub(i16x8_splat(256), alpha), u16x8_shr(alpha, 7));
    let sum = i16x8_add(u16x8_shr(i16x8_mul(c, rest), 8), ink);
    i16x8_min(sum, i16x8_splat(255))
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
    let mut cells = [NOBODY; 4];
    let mut colours = [0; 4];
    let mut one = true;
    if !ids.is_null() {
        let tile = |i: usize| {
            *ids.add(((b[i] + 8) >> 4) as usize * size + ((a[i] + 8) >> 4) as usize) as usize
        };
        cells = [tile(0), tile(1), tile(2), tile(3)];
        one = cells[0] == cells[1] && cells[0] == cells[2] && cells[0] == cells[3];
        let colour = |cell: usize| {
            if cell == NOBODY {
                0
            } else {
                *f.colour.add(cell)
            }
        };
        colours = if one {
            [colour(cells[0]); 4]
        } else {
            [
                colour(cells[0]),
                colour(cells[1]),
                colour(cells[2]),
                colour(cells[3]),
            ]
        };
    }
    let to = line.add(x as usize);
    if colours[0] == 0 || colours[1] == 0 || colours[2] == 0 || colours[3] == 0 {
        if colours[0] | colours[1] | colours[2] | colours[3] != 0 {
            return false;
        }
        for i in 0..4 {
            *to.add(i) = *sea.add(((x + i as i32 - f.left) >> 2) as usize);
        }
        return true;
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
    let bare = v128_load(colours.as_ptr() as *const v128);
    let inked = v128_any_true(v128_or(
        v128_or(texels[0], texels[1]),
        v128_or(texels[2], texels[3]),
    ));
    let whats = if one {
        [*f.kind.add(cells[0]); 4]
    } else {
        [
            *f.kind.add(cells[0]),
            *f.kind.add(cells[1]),
            *f.kind.add(cells[2]),
            *f.kind.add(cells[3]),
        ]
    };
    let kinds = whats[0] | whats[1] | whats[2] | whats[3];
    if !inked && kinds == 0 {
        v128_store(to as *mut v128, bare);
        return true;
    }
    let (low, high) = (u16x8_extend_low_u8x16(bare), u16x8_extend_high_u8x16(bare));
    let mut c = [
        low,
        i64x2_shuffle::<1, 1>(low, low),
        high,
        i64x2_shuffle::<1, 1>(high, high),
    ];
    if inked {
        for i in 0..4 {
            c[i] = laid(texels[i], p[i] & 15, q[i] & 15, 256, c[i]);
        }
    }
    let single = one && kinds & 2 == 0;
    if single && kinds != 0 {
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
                let whole = i32x4_trunc_sat_f32x4(u);
                let part = i32x4_trunc_sat_f32x4(f32x4_mul(
                    f32x4_sub(u, f32x4_convert_i32x4(whole)),
                    f32x4_splat(16.0),
                ));
                let (mut iu, mut fa) = ([0i32; 4], [0i32; 4]);
                v128_store(iu.as_mut_ptr() as *mut v128, whole);
                v128_store(fa.as_mut_ptr() as *mut v128, part);
                let iv = v as i32;
                let fb = ((v - iv as f32) * 16.0) as i32;
                let wide = (f.sheet_wide >> level) as usize;
                let row = ((*f.slot_y.add(cell) >> level) + iv) as usize;
                let column = *f.slot_x.add(cell) >> level;
                let from = (*f.sheet.get_unchecked(level)).add(row * wide);
                let dim = if kinds & 4 != 0 { 133 } else { 256 }; // .52: out of sight
                for i in 0..4 {
                    if on & (1 << i) != 0 {
                        let texels = four(from.add((column + iu[i]) as usize), wide);
                        if v128_any_true(texels) {
                            c[i] = laid(texels, fa[i], fb, dim, c[i]);
                        }
                    }
                }
            }
        }
    }
    let two = |a: v128, b: v128| i64x2_shuffle::<0, 2>(a, b);
    let done = u8x16_narrow_i16x8(two(c[0], c[1]), two(c[2], c[3]));
    v128_store(
        to as *mut v128,
        v128_or(done, i32x4_splat(0xff00_0000u32 as i32)),
    );
    if !single && kinds != 0 {
        for i in 0..4 {
            if whats[i] != 0 {
                *to.add(i) = marked(f, *to.add(i), cells[i], x + i as i32, y, whats[i]);
            }
        }
    }
    true
}

/// # Safety
/// Every pointer of `f` is into this module's memory, to as much as its field is
/// read for, and 16 bytes more are there to read behind `toward` and `spread`.
#[no_mangle]
pub unsafe extern "C" fn fill(f: &Frame) {
    let size = f.size as usize;
    let steps = f32x4_splat(f.steps);
    let zero = f32x4_splat(0.0);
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
            // The face each looks at, and where on it (`planetGpuMapFaceCoords`).
            let (dx, dy, dz) = (along(0), along(1), along(2));
            let (ax, ay, az) = (f32x4_abs(dx), f32x4_abs(dy), f32x4_abs(dz));
            let on_x = v128_and(f32x4_ge(ax, ay), f32x4_ge(ax, az));
            let on_y = v128_andnot(f32x4_ge(ay, az), on_x);
            let (px, py, pz) = (f32x4_gt(dx, zero), f32x4_gt(dy, zero), f32x4_gt(dz, zero));
            let pick =
                |a: v128, b: v128, c: v128| v128_bitselect(a, v128_bitselect(b, c, on_y), on_x);
            let turned = |by: v128, positive: v128| v128_bitselect(by, f32x4_neg(by), positive);
            let major = pick(ax, ay, az);
            let s = pick(turned(f32x4_neg(dz), px), dx, turned(dx, pz));
            let t = pick(f32x4_neg(dy), turned(dz, py), f32x4_neg(dy));
            let face = |first: i32, positive: v128| {
                v128_bitselect(i32x4_splat(first), i32x4_splat(first + 1), positive)
            };
            let scale = f32x4_div(steps, major);
            let place = |by: v128| i32x4_trunc_sat_f32x4(f32x4_add(f32x4_mul(by, scale), steps));
            v128_store(
                faces.as_mut_ptr() as *mut v128,
                pick(face(0, px), face(2, py), face(4, pz)),
            );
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
                let what = *f.kind.add(cell);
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
/// start and end offsets for every row; the exposed directions are triples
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
    // boundary. Keep JavaScript's double precision and order of operations:
    // rounding a direction the other way can put a pixel in a different cell.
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
