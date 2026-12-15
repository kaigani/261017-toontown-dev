//! A texture's pixels for the interactive canvas (M7 C7.1b, ruling G-28 item 3; `docs/canvas-format.md` §23): TTIM, the
//! image's premultiplied RGBA8 rows, reduced to the side the canvas asks for.

/// The four magic bytes.
pub const MAGIC: [u8; 4] = *b"TTIM";
/// The version.
pub const VERSION: u16 = 1;
/// The header's length.
pub const HEADER_LEN: usize = 16;

/// The size an image of `width` × `height` is sent at for a canvas that takes at most `max_side` pixels a side: its own
/// when it fits, else both sides reduced by one factor, at least one pixel each.
#[must_use]
pub fn sent_size(width: u16, height: u16, max_side: u32) -> (u16, u16) {
    let (w, h, max) = (u32::from(width), u32::from(height), max_side.max(1));
    let side = w.max(h);
    if side <= max {
        return (width, height);
    }
    let of = |n: u32| u16::try_from(((n * 2 * max + side) / (2 * side)).max(1)).unwrap_or(u16::MAX);
    (of(w), of(h))
}

/// The TTIM payload of straight-alpha RGBA8 rows, top first. Each pixel sent is the mean, premultiplied, of the image's
/// pixels it covers. `None` when `rgba` is not `width` × `height` pixels or the image is empty.
#[must_use]
pub fn encode_image(width: u16, height: u16, rgba: &[u8], max_side: u32) -> Option<Vec<u8>> {
    let (w, h) = (usize::from(width), usize::from(height));
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return None;
    }
    let (sw, sh) = sent_size(width, height, max_side);
    let (tw, th) = (usize::from(sw), usize::from(sh));
    let mut out = Vec::with_capacity(HEADER_LEN + tw * th * 4);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&u32::from(sw).to_le_bytes());
    out.extend_from_slice(&u32::from(sh).to_le_bytes());
    // The pixels `[from, to)` of the image under pixel `i` of `n`.
    let under = |i: usize, n: usize, of: usize| (i * of / n, ((i + 1) * of).div_ceil(n));
    for y in 0..th {
        let (y0, y1) = under(y, th, h);
        for x in 0..tw {
            let (x0, x1) = under(x, tw, w);
            let mut sum = [0u64; 4];
            for row in y0..y1 {
                for px in rgba[(row * w + x0) * 4..(row * w + x1) * 4].as_chunks::<4>().0 {
                    let a = u64::from(px[3]);
                    for (s, c) in sum.iter_mut().zip(&px[..3]) {
                        *s += u64::from(*c) * a;
                    }
                    sum[3] += a;
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            let byte = |s: u64, over: u64| u8::try_from((s + over / 2) / over).unwrap_or(u8::MAX);
            out.extend_from_slice(&[
                byte(sum[0], 255 * n),
                byte(sum[1], 255 * n),
                byte(sum[2], 255 * n),
                byte(sum[3], n),
            ]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(b: &[u8]) -> &[[u8; 4]] {
        b[HEADER_LEN..].as_chunks::<4>().0
    }

    #[test]
    fn an_image_that_fits_is_sent_whole_and_premultiplied() {
        let rgba = [255, 0, 0, 255, 200, 100, 50, 128, 10, 20, 30, 0, 0, 255, 0, 255];
        let b = encode_image(2, 2, &rgba, 2).unwrap();
        assert_eq!(&b[..4], b"TTIM");
        assert_eq!((b[8], b[12]), (2, 2));
        assert_eq!(pixels(&b), [[255, 0, 0, 255], [100, 50, 25, 128], [0, 0, 0, 0], [0, 255, 0, 255]]);
    }

    #[test]
    fn a_larger_one_is_reduced_by_one_factor_to_the_means() {
        // Four columns: red, blue, red, transparent green. Two pixels a side: red with blue, red with nothing.
        let row = [[255, 0, 0, 255], [0, 0, 255, 255], [255, 0, 0, 255], [0, 255, 0, 0]].concat();
        let b = encode_image(4, 2, &row.repeat(2), 2).unwrap();
        assert_eq!((b[8], b[12]), (2, 1));
        // The transparent pixel's green does not bleed in.
        assert_eq!(pixels(&b), [[128, 0, 128, 255], [128, 0, 0, 128]]);
    }

    #[test]
    fn the_size_sent_is_within_the_bound_and_never_zero() {
        assert_eq!(sent_size(4096, 1, 256), (256, 1));
        assert_eq!(sent_size(65535, 65535, 1), (1, 1));
        assert_eq!(sent_size(300, 200, 300), (300, 200));
        assert_eq!(sent_size(301, 200, 300), (300, 199));
        assert_eq!(sent_size(8, 8, 0), (1, 1));
    }

    #[test]
    fn a_wrong_length_or_an_empty_image_is_none() {
        assert!(encode_image(2, 2, &[0; 15], 2).is_none());
        assert!(encode_image(0, 2, &[], 2).is_none());
    }
}
