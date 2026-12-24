//! The globe's pixels on a page that has no graphics processor.
//!
//! `planetSoftFill` (web/assets/app_setup.js) in vector instructions: four
//! pixels are placed at once, and a pixel's four channels are blended at once.
//! It is no part of the engine. `tools/globe_fill.py` builds it by itself, three
//! kilobytes, and writes it into the script beside the loop it stands in for;
//! `beta/globe_soft_test.py` holds the two to the same picture. What it reads and
//! writes is laid out in its memory by `planetSoftRoom`, and `Frame` is filled in
//! by `planetSoftFillFast`, field for field.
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

/// Four texels, blended by where between them the pixel is (in sixteenths), then
/// laid over a colour. Their own colours are multiplied by how opaque they are.
#[inline(always)]
unsafe fn over(ink: *const u32, line: usize, fa: i32, fb: i32, dim: i32, c: u32) -> u32 {
    // Down and then across: 255 times 16 times 16 is the most a lane has to hold.
    let near = u16x8_load_extend_u8x8(ink as *const u8);
    let far = u16x8_load_extend_u8x8(ink.add(line) as *const u8);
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
    let alpha = u16x8_extract_lane::<3>(ink) as i32;
    let rest = 256 - alpha - (alpha >> 7);
    let under = u16x8_extend_low_u8x16(i32x4_splat(c as i32));
    let sum = i16x8_add(
        u16x8_shr(i16x8_mul(under, i16x8_splat(rest as i16)), 8),
        ink,
    );
    i32x4_extract_lane::<0>(u8x16_narrow_i16x8(sum, sum)) as u32 | 0xff00_0000
}

/// A tile's mark, and the tint a lens lays over it.
#[inline(always)]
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
            c = over(ink, wide, fa as i32, fb as i32, dim, c);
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
                c = over(ink, wide, p & 15, q & 15, 256, c);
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
