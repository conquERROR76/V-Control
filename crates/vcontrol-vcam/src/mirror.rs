//! Ultra-fast in-place horizontal mirroring for raw video frames (NV12, YUY2, RGB32).
//! Zero heap allocations; operates directly on the locked Media Foundation buffer.

/// Horizontally mirrors an NV12 frame in-place.
/// - Y plane: `height` rows of `width` bytes (1 byte per pixel), stride `stride`.
/// - UV plane (interleaved U, V pairs): `height / 2` rows of `width / 2` pairs (2 bytes per pair), stride `stride`.
pub fn mirror_nv12_inplace(buf: &mut [u8], width: usize, height: usize, stride: usize) {
    if width < 2 || height == 0 || stride < width {
        return;
    }
    let y_bytes = stride.saturating_mul(height);
    if buf.len() < y_bytes {
        return;
    }

    // 1. Mirror Y plane (1 byte/pixel)
    for row in 0..height {
        let off = row * stride;
        buf[off..off + width].reverse();
    }

    // 2. Mirror interleaved UV plane (2 bytes per chroma sample: [U, V])
    let uv_rows = height / 2;
    let uv_pairs = width / 2;
    if uv_pairs < 2 {
        return;
    }
    let uv_need = y_bytes.saturating_add(stride.saturating_mul(uv_rows));
    if buf.len() < uv_need {
        return;
    }
    for row in 0..uv_rows {
        let off = y_bytes + row * stride;
        let line = &mut buf[off..off + uv_pairs * 2];
        let mut l = 0usize;
        let mut r = (uv_pairs - 1) * 2;
        while l < r {
            line.swap(l, r);
            line.swap(l + 1, r + 1);
            l += 2;
            r -= 2;
        }
    }
}

/// Horizontally mirrors a YUY2 (Y0 U Y1 V) frame in-place.
/// Each 4-byte macropixel `[Y0, U, Y1, V]` represents two adjacent pixels;
/// mirroring reverses the macropixel order AND swaps `Y0 <-> Y1` inside each macropixel.
pub fn mirror_yuy2_inplace(buf: &mut [u8], width: usize, height: usize, stride: usize) {
    let row_bytes = width.saturating_mul(2);
    if width < 2 || height == 0 || stride < row_bytes || !width.is_multiple_of(2) {
        return;
    }
    if buf.len() < stride.saturating_mul(height) {
        return;
    }
    let macros = width / 2;
    for row in 0..height {
        let off = row * stride;
        let line = &mut buf[off..off + row_bytes];
        let mut l = 0usize;
        let mut r = macros - 1;
        while l < r {
            let li = l * 4;
            let ri = r * 4;
            let lp = [line[li], line[li + 1], line[li + 2], line[li + 3]];
            let rp = [line[ri], line[ri + 1], line[ri + 2], line[ri + 3]];
            // Swap macropixels and flip Y0 <-> Y1 inside each
            line[li] = rp[2];
            line[li + 1] = rp[1];
            line[li + 2] = rp[0];
            line[li + 3] = rp[3];

            line[ri] = lp[2];
            line[ri + 1] = lp[1];
            line[ri + 2] = lp[0];
            line[ri + 3] = lp[3];
            l += 1;
            r -= 1;
        }
        if l == r {
            let mi = l * 4;
            line.swap(mi, mi + 2);
        }
    }
}

/// Horizontally mirrors a 32-bit RGB32 / ARGB32 frame in-place (4 bytes per pixel).
pub fn mirror_rgb32_inplace(buf: &mut [u8], width: usize, height: usize, stride: usize) {
    let row_bytes = width.saturating_mul(4);
    if width < 2 || height == 0 || stride < row_bytes {
        return;
    }
    if buf.len() < stride.saturating_mul(height) {
        return;
    }
    for row in 0..height {
        let off = row * stride;
        let line = &mut buf[off..off + row_bytes];
        let mut l = 0usize;
        let mut r = (width - 1) * 4;
        while l < r {
            line.swap(l, r);
            line.swap(l + 1, r + 1);
            line.swap(l + 2, r + 2);
            line.swap(l + 3, r + 3);
            l += 4;
            r -= 4;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nv12_mirror_flips_luma_and_chroma_pairs_cleanly() {
        // 4x2 NV12: Y = 8 bytes (2 rows x 4), UV = 4 bytes (1 row x 2 UV pairs)
        let mut buf = vec![
            1, 2, 3, 4, // Y row 0
            5, 6, 7, 8, // Y row 1
            10, 20, 30, 40, // UV row 0: pair0=(10,20), pair1=(30,40)
        ];
        mirror_nv12_inplace(&mut buf, 4, 2, 4);
        assert_eq!(
            buf,
            vec![
                4, 3, 2, 1, // Y row 0 reversed
                8, 7, 6, 5, // Y row 1 reversed
                30, 40, 10, 20, // UV pairs reversed, U/V order preserved
            ]
        );
        // Double mirror is identity
        mirror_nv12_inplace(&mut buf, 4, 2, 4);
        assert_eq!(buf, vec![1, 2, 3, 4, 5, 6, 7, 8, 10, 20, 30, 40]);
    }

    #[test]
    fn yuy2_mirror_reverses_macropixels_and_swaps_y0_y1() {
        // 4x1 YUY2: [Y0,U0,Y1,V0, Y2,U1,Y3,V1]
        let mut buf = vec![1, 10, 2, 20, 3, 30, 4, 40];
        mirror_yuy2_inplace(&mut buf, 4, 1, 8);
        assert_eq!(buf, vec![4, 30, 3, 40, 2, 10, 1, 20]);
        mirror_yuy2_inplace(&mut buf, 4, 1, 8);
        assert_eq!(buf, vec![1, 10, 2, 20, 3, 30, 4, 40]);
    }

    #[test]
    fn rgb32_mirror_reverses_pixels_without_corrupting_channels() {
        let mut buf = vec![
            10, 11, 12, 255, // px 0
            20, 21, 22, 255, // px 1
            30, 31, 32, 255, // px 2
        ];
        mirror_rgb32_inplace(&mut buf, 3, 1, 12);
        assert_eq!(buf, vec![30, 31, 32, 255, 20, 21, 22, 255, 10, 11, 12, 255]);
    }
}
