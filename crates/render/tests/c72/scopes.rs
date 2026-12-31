//! M7 C7.2a: the final renderer's offscreen scopes (design note `reviews/M7-design-render-pipeline.md` §4; ruling
//! G-10). Builder-owned.

use std::sync::Arc;

use tt_render::paint::{Texels, TooManyTexels, transform_items};
use tt_render::scope::{
    ColourTransform, Kernel, MAX_KERNEL_RADIUS, MAX_NESTING, MAX_OFFSCREEN_BYTES, Node, Refused, Scope, ScopeKind,
    check_offscreen, fit, work,
};
use tt_render::{El, Item, Options, Paint, RenderError, Rgba, Rule, render_nodes};

const CLEAR: Rgba = [0; 4];
const WHITE: Rgba = [255; 4];
/// The frame the boxes are in; it bounds the layers of batches alone.
const FRAME: (u32, u32) = (4096, 4096);

fn go(_: usize) -> Result<(), String> {
    Ok(())
}

fn held(max_offscreen: u64) -> Options {
    Options { max_offscreen, ..Options::default() }
}

fn draw(size: (u32, u32), background: Rgba, nodes: &[Node]) -> Vec<u8> {
    render_nodes(size, background, nodes, Options::default(), &mut go).unwrap()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<El> {
    vec![El::MoveTo(x0, y0), El::LineTo(x1, y0), El::LineTo(x1, y1), El::LineTo(x0, y1), El::Close]
}

fn fill(path: Vec<El>, paint: Paint) -> Item {
    Item::Fill { path, rule: Rule::NonZero, paint }
}

fn solid(x0: f64, y0: f64, x1: f64, y1: f64, c: Rgba) -> Item {
    fill(rect(x0, y0, x1, y1), Paint::Solid(c))
}

fn scope(kind: ScopeKind, bounds: [i32; 4], nodes: Vec<Node>) -> Node {
    Node::Scope(Scope { kind, bounds, nodes, tag: 7 })
}

/// One item of each paint and shape: a curved fill, a wide stroke, a linear and a radial gradient, a tiled and a placed
/// texture, and a mosaic; none on whole pixels.
fn paints() -> Vec<(&'static str, Item)> {
    let blob = vec![
        El::MoveTo(12.3, 30.7),
        El::CubicTo(10.1, 4.2, 55.6, 2.9, 58.4, 28.3),
        El::CubicTo(61.0, 60.2, 14.9, 63.1, 12.3, 30.7),
        El::Close,
    ];
    let turned = [40.3, 17.1, -13.6, 37.7, 14.2, 8.9];
    let stops = vec![(0.0, [250, 20, 30, 255]), (0.4, [20, 240, 40, 128]), (1.0, [10, 30, 250, 255])];
    let texels: Vec<u8> = (0..8 * 8_u32)
        .flat_map(|i| [(i * 37 % 256) as u8, (i * 91 % 256) as u8, (i * 13 % 256) as u8, 255 - (i * 5 % 200) as u8])
        .collect();
    let image =
        |repeat| Paint::Image { rgba: Arc::new(texels.clone()), width: 8, height: 8, unit_to_pixel: turned, repeat };
    vec![
        ("a translucent fill", fill(blob.clone(), Paint::Solid([200, 90, 30, 170]))),
        ("a stroke", Item::Stroke { path: blob.clone(), width: 5.3, paint: Paint::Solid([20, 60, 200, 230]) }),
        ("a linear gradient", fill(blob.clone(), Paint::Linear { stops: stops.clone(), unit_to_pixel: turned })),
        ("a radial gradient", fill(blob.clone(), Paint::Radial { stops: stops.clone(), unit_to_pixel: turned })),
        ("a tiled texture", fill(blob.clone(), image(true))),
        ("a placed texture", fill(blob.clone(), image(false))),
        (
            "a mosaic",
            Item::Mosaic {
                clip: blob,
                tiles: vec![
                    fill(rect(0.0, 0.0, 34.6, 70.0), Paint::Solid([240, 10, 60, 200])),
                    fill(rect(33.9, 0.0, 70.0, 70.0), Paint::Linear { stops, unit_to_pixel: turned }),
                ],
            },
        ),
    ]
}

fn moved(item: &Item, dx: f64, dy: f64) -> Item {
    Item::Layer { transform: [1.0, 0.0, 0.0, 1.0, dx, dy], items: vec![item.clone()] }
}

/// The largest difference of two pictures and how many pixels differ.
fn difference(a: &[u8], b: &[u8]) -> (u8, usize) {
    assert_eq!(a.len(), b.len());
    let most = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    let pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(x, y)| x != y).count();
    (most, pixels)
}

/// Ruling G-10 condition 3: content drawn in a scope's image, whose origin is at an integer offset, has the pixels of
/// the same content drawn in place. Prints each paint's result (`--nocapture`).
#[test]
fn an_integer_offset_draws_the_same_pixels() {
    let mut worst = 0;
    for (name, item) in paints() {
        let here = draw((72, 72), CLEAR, &[Node::Items(vec![item.clone()])]);
        assert!(here.iter().any(|v| *v != 0), "{name} draws something");
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (-37, 53), (4_095, -2_048)] {
            // The same item, moved by (dx, dy), in an image whose origin is moved too; then the image put back at 0.
            let image = scope(
                ScopeKind::Flatten(ColourTransform::IDENTITY),
                [dx, dy, dx + 72, dy + 72],
                vec![Node::Items(vec![moved(&item, f64::from(dx), f64::from(dy))])],
            );
            let Node::Scope(inner) = &image else { unreachable!() };
            let there = tt_render::scope_image(inner).unwrap();
            let (most, pixels) = difference(&here, &there);
            println!("{name} at ({dx}, {dy}): {pixels} pixels differ, by at most {most}");
            worst = worst.max(most);
        }
    }
    assert_eq!(worst, 0, "every paint is the same at every offset");
}

#[test]
fn a_clip_keeps_the_picture_in_proportion_to_the_mask() {
    let content = || vec![Node::Items(vec![solid(0.0, 0.0, 4.0, 1.0, [200, 100, 50, 255])])];
    // Nothing, half covered by area, half by paint, all.
    let mask = || {
        vec![Node::Items(vec![
            solid(1.5, 0.0, 2.0, 1.0, WHITE),
            solid(2.0, 0.0, 3.0, 1.0, [9, 9, 9, 128]),
            solid(3.0, 0.0, 4.0, 1.0, [9, 9, 9, 255]),
        ])]
    };
    let clipped =
        |inverted| draw((4, 1), CLEAR, &[scope(ScopeKind::Clip { mask: mask(), inverted }, [0, 0, 4, 1], content())]);
    let a = |v: &[u8]| v.as_chunks::<4>().0.iter().map(|p| p[3]).collect::<Vec<_>>();
    assert_eq!(a(&clipped(false)), [0, 128, 128, 255]);
    assert_eq!(a(&clipped(true)), [255, 127, 127, 0]);
    assert_eq!(clipped(false)[4..8], [100, 50, 25, 128], "every channel by the mask's alpha");
    // An empty mask hides everything; inverted, nothing (06 §3.3).
    for (inverted, want) in [(false, [0; 4]), (true, [255; 4])] {
        let nodes = [scope(ScopeKind::Clip { mask: vec![], inverted }, [0, 0, 4, 1], content())];
        assert_eq!(a(&draw((4, 1), CLEAR, &nodes)), want);
    }
}

#[test]
fn a_flatten_transforms_the_composite_and_the_identity_changes_no_pixel() {
    // Two overlapping translucent squares as one picture at half alpha: the overlap is not doubled.
    let half = ColourTransform { mult: [1.0, 1.0, 1.0, 0.5], add: [0.0; 4] };
    let squares = vec![Node::Items(vec![
        solid(0.0, 0.0, 2.0, 1.0, [255, 0, 0, 255]),
        solid(1.0, 0.0, 3.0, 1.0, [0, 0, 255, 255]),
    ])];
    let got = draw((3, 1), CLEAR, &[scope(ScopeKind::Flatten(half), [0, 0, 3, 1], squares)]);
    assert_eq!(got, [128, 0, 0, 128, 0, 0, 128, 128, 0, 0, 128, 128]);
    // Hand-worked: straight (200, 100, 0, 128) through x(0.5, 2, 1, 1) + (10, 100, -5, 0).
    let t = ColourTransform { mult: [0.5, 2.0, 1.0, 1.0], add: [10.0, 100.0, -5.0, 0.0] };
    assert_eq!(t.apply([200, 100, 0, 128]), [110, 255, 0, 128]);
    assert_eq!(t.apply([200, 100, 7, 0]), [200, 100, 7, 0], "alpha 0 is unchanged");
    // 06 §3.2: nesting composes with no clamp between.
    let twice = t.after(&ColourTransform { mult: [2.0; 4], add: [-300.0; 4] });
    assert_eq!((twice.mult[0], twice.add[0]), (1.0, 10.0 + 0.5 * -300.0));
    for (name, item) in paints() {
        let direct = draw((72, 72), CLEAR, &[Node::Items(vec![item.clone()])]);
        let kind = ScopeKind::Flatten(ColourTransform::IDENTITY);
        let through = draw((72, 72), CLEAR, &[scope(kind, [0, 0, 72, 72], vec![Node::Items(vec![item])])]);
        assert_eq!(difference(&direct, &through), (0, 0), "{name}");
    }
}

#[test]
fn a_silhouette_is_one_colour_in_the_pictures_shape() {
    let kind = ScopeKind::Silhouette { colour: [100, 0, 255], opacity: 50 };
    let nodes = vec![Node::Items(vec![
        solid(0.0, 0.0, 2.0, 1.0, [9, 200, 3, 255]),
        solid(1.0, 0.0, 2.0, 1.0, [255, 255, 255, 255]),
        solid(2.0, 0.0, 3.0, 1.0, [7, 7, 7, 128]),
    ])];
    let got = draw((4, 1), CLEAR, &[scope(kind, [0, 0, 4, 1], nodes)]);
    assert_eq!(got, [50, 0, 128, 128, 50, 0, 128, 128, 25, 0, 64, 64, 0, 0, 0, 0]);
}

/// The blur by its definition, pixel by pixel, rounding once a pass as the renderer does.
fn slow_blur(image: &[u8], w: usize, kernel: &Kernel) -> Vec<u8> {
    let h = image.len() / 4 / w;
    let pass = |src: &[u8], taps: &[(i32, i32, u32)]| -> Vec<u8> {
        let total: u32 = taps.iter().map(|t| t.2).sum();
        let mut out = vec![0; src.len()];
        for y in 0..h {
            for x in 0..w {
                for c in 0..4 {
                    let sum: u32 = taps
                        .iter()
                        .filter_map(|(dx, dy, k)| {
                            let (sx, sy) = (x.checked_add_signed(*dx as isize)?, y.checked_add_signed(*dy as isize)?);
                            (sx < w && sy < h).then(|| u32::from(src[(sy * w + sx) * 4 + c]) * k)
                        })
                        .sum();
                    out[(y * w + x) * 4 + c] = ((sum + total / 2) / total) as u8;
                }
            }
        }
        out
    };
    match kernel {
        Kernel::None => image.to_vec(),
        Kernel::Line { taps, .. } => pass(image, taps),
        Kernel::Boxes { core, end } => {
            let core = *core as i32;
            let taps = |along: fn(i32) -> (i32, i32)| -> Vec<(i32, i32, u32)> {
                (-core - 1..=core + 1)
                    .map(|i| (along(i).0, along(i).1, if i.abs() > core { *end } else { 256 }))
                    .collect()
            };
            let mut v = image.to_vec();
            for _ in 0..3 {
                v = pass(&v, &taps(|i| (i, 0)));
            }
            for _ in 0..3 {
                v = pass(&v, &taps(|i| (0, i)));
            }
            v
        }
    }
}

#[test]
fn a_blur_is_its_kernel_applied_to_every_pixel() {
    // A coloured picture that reaches its box's edges, so the edges are tested too.
    let (w, h) = (47_u32, 31_u32);
    let nodes = || vec![Node::Items(paints().into_iter().take(3).map(|(_, i)| i).collect())];
    let plain = draw((w, h), CLEAR, &nodes());
    for radius in [0.0, 0.4, 1.0, 4.5, 9.0, 33.3, 100.0] {
        for angle in [None, Some(0.0), Some(30.0), Some(90.0), Some(217.0)] {
            let kernel = Kernel::new(radius, angle);
            let kind = ScopeKind::Blur { radius, angle };
            let got = draw((w, h), CLEAR, &[scope(kind, [0, 0, w as i32, h as i32], nodes())]);
            assert_eq!(got, slow_blur(&plain, w as usize, &kernel), "radius {radius}, angle {angle:?}");
            for px in got.as_chunks::<4>().0 {
                assert!(px[..3].iter().all(|c| *c <= px[3]), "premultiplied: {px:?}");
            }
        }
    }
    assert_eq!(Kernel::new(0.0, None), Kernel::None);
    assert_eq!(Kernel::new(0.0, Some(30.0)), Kernel::None);
}

/// Radius 3 worked out by hand from the written rule (design note §4.4; ruling G-35), with none of the product's weights.
///
/// In all directions: a Gaussian of standard deviation 3 / 3 = 1 made of three equal box passes, so each pass has a
/// variance of 1 / 3. A box of one whole tap and two ends of weight f has the variance 2 f / (1 + 2 f), so f = 1 / 4 and
/// a pass is (1, 4, 1) / 6. Three of them are (1, 12, 51, 88, 51, 12, 1) / 216. Along a line: the mean of the three
/// pixels in a row.
#[test]
fn a_blur_of_radius_three_is_the_one_worked_out_by_hand() {
    let (w, h) = (24_i32, 20_i32);
    let colour: Rgba = [200, 100, 40, 255];
    // An opaque block of 5 by 4 pixels from (9, 8).
    let inside = |x: i32, y: i32| (9..14).contains(&x) && (8..12).contains(&y);
    let block = || vec![Node::Items(vec![solid(9.0, 8.0, 14.0, 12.0, colour)])];
    let radial = [1.0, 12.0, 51.0, 88.0, 51.0, 12.0, 1.0].map(|v: f64| v / 216.0);
    for (angle, taps) in [(None, &radial[..]), (Some(0.0), &[1.0 / 3.0; 3][..])] {
        let got =
            draw((w as u32, h as u32), CLEAR, &[scope(ScopeKind::Blur { radius: 3.0, angle }, [0, 0, w, h], block())]);
        let half = taps.len() as i32 / 2;
        let mut seen = 0;
        for y in 0..h {
            for x in 0..w {
                let mut cover = 0.0;
                for (i, a) in (-half..).zip(taps) {
                    if angle.is_some() {
                        cover += a * f64::from(u8::from(inside(x + i, y)));
                        continue;
                    }
                    for (j, b) in (-half..).zip(taps) {
                        cover += a * b * f64::from(u8::from(inside(x + i, y + j)));
                    }
                }
                for (c, v) in colour.iter().enumerate() {
                    let got = f64::from(got[((y * w + x) * 4) as usize + c]);
                    let want = cover * f64::from(*v);
                    // One rounding a pass: six at most, each of half a level.
                    assert!((got - want).abs() <= 2.0, "{angle:?} at ({x}, {y}), channel {c}: {got} against {want}");
                }
                seen += u32::from(cover > 0.0);
            }
        }
        assert_eq!(seen, if angle.is_some() { 7 * 4 } else { 11 * 10 }, "{angle:?}: how far it reaches");
    }
}

/// The kernel along x as exact weights by offset, the three passes combined.
fn weights_along_x(kernel: &Kernel) -> std::collections::BTreeMap<i32, f64> {
    let Kernel::Boxes { core, end } = kernel else { panic!("{kernel:?}") };
    let core = *core as i32;
    let total = f64::from((2 * core + 1) * 256) + 2.0 * f64::from(*end);
    let mut out = std::collections::BTreeMap::from([(0, 1.0)]);
    for _ in 0..3 {
        let mut next = std::collections::BTreeMap::new();
        for (at, v) in &out {
            for i in -core - 1..=core + 1 {
                let w = if i.abs() > core { f64::from(*end) } else { 256.0 };
                if w > 0.0 {
                    *next.entry(at + i).or_insert(0.0) += v * w / total;
                }
            }
        }
        out = next;
    }
    out
}

#[test]
fn a_radial_kernel_spreads_as_a_gaussian_of_a_third_of_its_radius() {
    for radius in [1.0, 2.0, 4.5, 10.0, 33.3, 100.0] {
        let w = weights_along_x(&Kernel::new(radius, None));
        let sum: f64 = w.values().sum();
        let variance: f64 = w.iter().map(|(x, v)| f64::from(x * x) * v).sum();
        assert!((sum - 1.0).abs() < 1e-9);
        let sigma = variance.sqrt();
        assert!((sigma - radius / 3.0).abs() < 0.01 * radius / 3.0 + 0.002, "radius {radius}: sigma {sigma}");
    }
    // An animated radius changes the kernel smoothly: no step of the spread larger than the radius's own.
    let spread = |r: f64| {
        let w = weights_along_x(&Kernel::new(r, None));
        w.iter().map(|(x, v)| f64::from(x * x) * v).sum::<f64>().sqrt()
    };
    for i in 10..400 {
        let r = f64::from(i) / 10.0;
        let step = spread(r + 0.1) - spread(r);
        assert!((0.0..0.07).contains(&step), "radius {r}: {step}");
    }
}

/// Ruling G-10 condition 1: the box grows by exactly how far the kernel carries a pixel. Nothing is cut: a box grown
/// further gives the same picture, and beyond the reach every pixel is clear. The radius itself is not that distance.
#[test]
fn a_blurs_reach_is_its_kernels() {
    let mut past_the_radius = 0;
    for radius in [1.5, 2.0, 4.5, 10.0, 33.3, 100.0] {
        let kernel = Kernel::new(radius, None);
        let w = weights_along_x(&kernel);
        let furthest = w.keys().copied().max().unwrap();
        assert_eq!(kernel.reach(), (furthest, furthest), "radius {radius}");
        past_the_radius += usize::from(f64::from(furthest) > radius.ceil());
    }
    assert!(past_the_radius > 0, "the control: for some radius, a box grown by the radius alone would cut the kernel");
    for radius in [4.5, 100.0] {
        for angle in [None, Some(0.0), Some(30.0), Some(90.0)] {
            let (rx, ry) = Kernel::new(radius, angle).reach();
            let at = 150;
            let square = || vec![Node::Items(vec![solid(150.0, 150.0, 170.0, 170.0, [255, 80, 0, 255])])];
            let blurred = |more: i32| {
                let b = [at - rx - more, at - ry - more, at + 20 + rx + more, at + 20 + ry + more];
                draw((320, 320), CLEAR, &[scope(ScopeKind::Blur { radius, angle }, b, square())])
            };
            let exact = blurred(0);
            assert_eq!(exact, blurred(7), "radius {radius}, angle {angle:?}");
            for (i, px) in exact.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = ((i % 320) as i32, (i / 320) as i32);
                let inside = (at - rx..at + 20 + rx).contains(&x) && (at - ry..at + 20 + ry).contains(&y);
                assert!(inside || px[3] == 0, "({x}, {y}) is past the reach");
            }
        }
    }
    let turned = |a| Kernel::new(100.0, Some(a)).reach();
    assert_eq!(turned(0.0).1, 0, "a blur to the east goes neither up nor down");
    assert_eq!(turned(90.0).0, 0);
    assert_eq!(turned(0.0).0, 50, "half the length each way");
}

#[test]
fn content_outside_the_frame_bleeds_in_and_an_empty_scope_draws_nothing() {
    // A square just left of the frame, blurred.
    let square = || vec![Node::Items(vec![solid(-20.0, 0.0, -1.0, 20.0, [255, 0, 0, 255])])];
    let (r, _) = Kernel::new(12.0, None).reach();
    let kind = || ScopeKind::Blur { radius: 12.0, angle: None };
    let got = draw((20, 20), CLEAR, &[scope(kind(), [-20 - r, -r, -1 + r, 20 + r], square())]);
    assert!(got[10 * 20 * 4 + 3] > 40, "the blur comes into the frame: {}", got[10 * 20 * 4 + 3]);
    let beside = Node::Items(vec![solid(2.0, 2.0, 9.0, 9.0, [1, 2, 3, 200])]);
    let alone = draw((20, 20), WHITE, std::slice::from_ref(&beside));
    for empty in [[5, 5, 5, 9], [5, 5, 9, 5], [9, 5, 5, 9]] {
        let nodes = [scope(kind(), empty, square()), beside.clone()];
        assert_eq!(draw((20, 20), WHITE, &nodes), alone, "{empty:?}");
    }
}

/// `depth` scopes one in another over the whole frame, the innermost a clip when `clip`.
fn nested(depth: usize, side: u32, clip: bool) -> Vec<Node> {
    let b = [0, 0, side as i32, side as i32];
    let mark = || vec![Node::Items(vec![solid(1.0, 1.0, 3.0, 3.0, [10, 200, 30, 255])])];
    let mut nodes = mark();
    for i in 0..depth {
        let kind = if clip && i == 0 {
            ScopeKind::Clip { mask: mark(), inverted: false }
        } else {
            ScopeKind::Flatten(ColourTransform::IDENTITY)
        };
        nodes = vec![Node::Scope(Scope { kind, bounds: b, nodes, tag: depth - i })];
    }
    nodes
}

#[test]
fn nesting_is_bounded_at_the_bound_and_one_past() {
    let got = draw((4, 4), CLEAR, &nested(MAX_NESTING, 4, false));
    assert_eq!(got[(4 + 1) * 4..][..4], [10, 200, 30, 255]);
    let e = render_nodes((4, 4), CLEAR, &nested(MAX_NESTING + 1, 4, false), Options::default(), &mut go).unwrap_err();
    assert_eq!(e, RenderError::Scopes(Refused::Nesting { tag: MAX_NESTING + 1, depth: MAX_NESTING + 1 }));
}

/// Ruling G-29 item 1: a blur past the kernel's bound is refused by name; none is drawn with less.
#[test]
fn a_blur_is_bounded_at_the_bound_and_one_past() {
    let square = || vec![Node::Items(vec![solid(1.0, 1.0, 3.0, 3.0, [10, 200, 30, 255])])];
    for angle in [None, Some(20.0)] {
        let wide = |radius| [scope(ScopeKind::Blur { radius, angle }, [0, 0, 4, 4], square())];
        assert!(check_offscreen(&wide(MAX_KERNEL_RADIUS), FRAME, u64::MAX).is_ok());
        let past = wide(MAX_KERNEL_RADIUS + 1.0);
        let e = render_nodes((4, 4), CLEAR, &past, Options::default(), &mut go).unwrap_err();
        assert_eq!(e, RenderError::Scopes(Refused::Radius { tag: 7, pixels: 51_201 }));
        // The kernel keeps growing to the bound, not to the parameter's 100.
        assert!(Kernel::new(200.0, angle).reach().0 > Kernel::new(100.0, angle).reach().0 * 3 / 2);
    }
}

/// The effects' work counts every pass at the picture's scale: a blur along a line pays for its samples.
#[test]
fn the_work_of_scopes_counts_their_passes() {
    let of = |kind| work(&[scope(kind, [0, 0, 10, 4], vec![])]);
    assert_eq!(work(&[Node::Items(vec![solid(0.0, 0.0, 9.0, 9.0, WHITE)])]), 0);
    assert_eq!(of(ScopeKind::Flatten(ColourTransform::IDENTITY)), 80);
    assert_eq!(of(ScopeKind::Blur { radius: 0.0, angle: None }), 40);
    assert_eq!(of(ScopeKind::Blur { radius: 30.0, angle: None }), 280);
    assert_eq!(of(ScopeKind::Blur { radius: 60.0, angle: None }), 280, "three boxes whatever the radius");
    let (short, long) = (Some(0.0), Some(0.0));
    let (short, long) =
        (of(ScopeKind::Blur { radius: 101.0, angle: short }), of(ScopeKind::Blur { radius: 801.0, angle: long }));
    assert_eq!((short, long), (40 * 102, 40 * 802), "one for each sample");
    let held = scope(ScopeKind::Flatten(ColourTransform::IDENTITY), [0, 0, 10, 4], vec![]);
    let clip = ScopeKind::Clip { mask: vec![held.clone()], inverted: false };
    assert_eq!(work(&[scope(clip, [0, 0, 10, 4], vec![held])]), 40 * 3 + 80 + 80, "what it holds and its mask too");
}

#[test]
fn offscreen_bytes_are_bounded_at_the_bound_and_one_past() {
    // Two images of 4 x 4: 64 bytes each. A clip's mask holds 16 beside its content.
    let pair = nested(2, 4, false);
    assert_eq!(check_offscreen(&pair, FRAME, u64::MAX), Ok(128));
    assert!(render_nodes((4, 4), CLEAR, &pair, held(128), &mut go).is_ok());
    let e = render_nodes((4, 4), CLEAR, &pair, held(127), &mut go).unwrap_err();
    assert_eq!(e, RenderError::Scopes(Refused::Offscreen { tag: 2, held: 64, next: 64, max: 127 }));
    assert_eq!(check_offscreen(&nested(2, 4, true), FRAME, u64::MAX), Ok(144));
    // One after another, each is freed before the next.
    let beside: Vec<Node> = (0..5).flat_map(|_| nested(1, 4, false)).collect();
    assert_eq!(check_offscreen(&beside, FRAME, u64::MAX), Ok(64));
    // A blur along a line reads one image while it writes another.
    let line = ScopeKind::Blur { radius: 4.0, angle: Some(0.0) };
    assert_eq!(check_offscreen(&[scope(line, [0, 0, 4, 4], vec![])], FRAME, u64::MAX), Ok(128));
}

#[test]
fn a_stop_inside_a_scope_stops_the_render() {
    let mut asked = 0;
    let mut stop = |_: usize| {
        asked += 1;
        if asked > 6 { Err("cancelled".to_owned()) } else { Ok(()) }
    };
    let kind = ScopeKind::Blur { radius: 50.0, angle: None };
    let nodes = [scope(kind, [0, 0, 8, 2_000], vec![Node::Items(vec![solid(0.0, 0.0, 8.0, 2_000.0, WHITE)])])];
    let e = render_nodes((8, 8), CLEAR, &nodes, Options::default(), &mut stop).unwrap_err();
    assert_eq!(e, RenderError::Stopped("cancelled".into()));
}

/// Ruling G-10 condition 2, on this file's paints and the box's edge cases: a scope whose box is fitted to its content
/// draws what the content draws in place. (The M3 to M6 golden scenes are wrapped in `c72_compositor`.)
#[test]
fn a_fitted_box_holds_every_pixel_its_content_touches() {
    let frame = [0, 0, 72, 72];
    // A wide stroke whose corners and ends reach past its path, through a skewed layer; content partly outside the frame.
    let mitre = vec![El::MoveTo(20.2, 50.1), El::LineTo(30.7, 14.4), El::LineTo(33.1, 50.8)];
    let wide = Item::Stroke { path: mitre, width: 11.3, paint: Paint::Solid([10, 90, 200, 180]) };
    let skewed = Item::Layer { transform: [1.1, 0.4, -0.7, 0.6, 25.3, 4.1], items: vec![wide.clone()] };
    let mut cases = paints();
    cases.push(("a wide stroke", wide));
    cases.push(("a wide stroke, skewed", skewed));
    for (dx, dy) in [(-30.4, 0.0), (0.0, 44.7), (49.9, -33.3)] {
        cases.extend(paints().into_iter().map(|(name, item)| (name, moved(&item, dx, dy))));
    }
    let mut smaller = 0;
    for (name, item) in cases {
        let direct = draw((72, 72), WHITE, &[Node::Items(vec![item.clone()])]);
        let mask = vec![Node::Items(vec![solid(0.0, 0.0, 72.0, 72.0, WHITE)])];
        for kind in [ScopeKind::Flatten(ColourTransform::IDENTITY), ScopeKind::Clip { mask, inverted: false }] {
            let mut nodes = [scope(kind, [0; 4], vec![Node::Items(vec![item.clone()])])];
            let b = fit(&mut nodes, frame);
            let (most, pixels) = difference(&direct, &draw((72, 72), WHITE, &nodes));
            assert!(most <= 1, "{name}: {pixels} pixels differ by at most {most}");
            smaller += usize::from(b != frame);
        }
        // The control: the box of the path alone, two pixels in, cuts the picture.
        let mut nodes = [scope(ScopeKind::Flatten(ColourTransform::IDENTITY), [0; 4], vec![Node::Items(vec![item])])];
        let b = fit(&mut nodes, frame);
        let Node::Scope(s) = &mut nodes[0] else { unreachable!() };
        s.bounds = [b[0] + 4, b[1] + 4, b[2] - 4, b[3] - 4];
        assert!(difference(&direct, &draw((72, 72), WHITE, &nodes)).0 > 1, "{name}: a box too small shows");
    }
    assert!(smaller > 20, "the boxes are fitted, not the whole frame: {smaller}");
}

#[test]
fn a_fitted_box_follows_what_each_scope_can_show() {
    let frame = [0, 0, 100, 100];
    let square = |x: f64, y: f64| vec![Node::Items(vec![solid(x, y, x + 10.0, y + 10.0, WHITE)])];
    let bounds = |kind, nodes| {
        let mut n = [scope(kind, [9; 4], nodes)];
        fit(&mut n, frame);
        let [Node::Scope(s)] = &n else { unreachable!() };
        s.bounds
    };
    let same = || ScopeKind::Flatten(ColourTransform::IDENTITY);
    assert_eq!(bounds(same(), square(20.0, 30.0)), [19, 29, 31, 41]);
    assert_eq!(bounds(same(), square(-5.0, 95.0)), [0, 94, 6, 100], "only what the frame shows");
    assert_eq!(bounds(same(), square(200.0, 0.0)), [0; 4]);
    assert_eq!(bounds(same(), vec![]), [0; 4]);
    // A blur keeps its reach on every side, and content outside the frame that bleeds in.
    let blur = || ScopeKind::Blur { radius: 12.0, angle: None };
    let (r, _) = Kernel::new(12.0, None).reach();
    assert_eq!(bounds(blur(), square(40.0, 40.0)), [39 - r, 39 - r, 51 + r, 51 + r]);
    assert_eq!(bounds(blur(), square(-14.0, 40.0)), [-r, 39 - r, -3 + r, 51 + r]);
    assert_eq!(bounds(blur(), square(-30.0 - f64::from(r), 40.0)), [0; 4], "too far to be seen");
    // A mask bounds what it clips, unless it is inverted; a clip of nothing is empty.
    let clip = |inverted, mask| ScopeKind::Clip { mask, inverted };
    let big = || vec![Node::Items(vec![solid(0.0, 0.0, 100.0, 100.0, WHITE)])];
    assert_eq!(bounds(clip(false, square(20.0, 30.0)), big()), [19, 29, 31, 41]);
    assert_eq!(bounds(clip(true, square(20.0, 30.0)), big()), frame);
    assert_eq!(bounds(clip(false, vec![]), big()), [0; 4]);
    assert_eq!(bounds(clip(true, big()), square(20.0, 30.0)), [19, 29, 31, 41]);
}

/// Ruling G-10 condition 4: how deep scopes over the whole frame can stand in one another at the product's bound, at
/// three frame sizes, plain and with the innermost a clip; one more is refused, naming the scope.
#[test]
fn the_deepest_full_frame_nesting_fits_and_one_more_is_refused() {
    for (w, h, plain, clipped) in [(1_920, 1_080, 32, 32), (3_840, 2_160, 24, 24), (8_192, 8_192, 3, 2)] {
        for (clip, deepest) in [(false, plain), (true, clipped)] {
            let side = [0, 0, w, h];
            let frame = |depth| {
                let mut nodes = nested(depth, 4, clip);
                fn widen(nodes: &mut [Node], b: [i32; 4]) {
                    for n in nodes {
                        if let Node::Scope(s) = n {
                            s.bounds = b;
                            widen(&mut s.nodes, b);
                        }
                    }
                }
                widen(&mut nodes, side);
                nodes
            };
            let held = check_offscreen(&frame(deepest), FRAME, MAX_OFFSCREEN_BYTES).unwrap();
            println!("{w} x {h}, the innermost a clip: {clip}: {deepest} deep, {held} bytes");
            let size = (w as u32, h as u32);
            let e = render_nodes(size, CLEAR, &frame(deepest + 1), Options::default(), &mut go).unwrap_err();
            match e {
                RenderError::Scopes(Refused::Nesting { tag, .. }) => assert_eq!((deepest, tag), (32, 33)),
                RenderError::Scopes(Refused::Offscreen { tag, max, .. }) => {
                    assert_eq!((tag, max), (deepest + 1, MAX_OFFSCREEN_BYTES));
                }
                e => panic!("{e:?}"),
            }
        }
    }
    // Three full frames at the largest size, drawn.
    let mut nodes = nested(3, 8_192, false);
    let Node::Scope(s) = &mut nodes[0] else { unreachable!() };
    assert_eq!(s.size(), Some((8_192, 8_192)));
    let got = draw((8_192, 8_192), CLEAR, &nodes);
    assert_eq!(got[(8_192 + 1) * 4..][..4], [10, 200, 30, 255]);
}

/// A straight colour through a transform by its formula (06 §3.2), premultiplied on the 0-255 scale, not rounded.
fn by_formula(t: &ColourTransform, premultiplied: [f64; 4]) -> [f64; 4] {
    let a = premultiplied[3];
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = |i: usize, v: f64| (v * t.mult[i] + t.add[i]).clamp(0.0, 255.0);
    let alpha = c(3, a);
    let p = |i: usize| c(i, premultiplied[i] * 255.0 / a) * alpha / 255.0;
    [p(0), p(1), p(2), alpha]
}

fn transforms() -> Vec<ColourTransform> {
    let t = |mult, add| ColourTransform { mult, add };
    vec![
        t([0.5, 0.25, 1.0, 1.0], [0.0; 4]),
        t([1.0, 1.0, 1.0, 0.4], [90.0, -120.0, 0.0, 0.0]),
        t([1.0, 0.3, 1.0, 1.0], [-200.0, 200.0, 40.0, -60.0]),
        t([0.8, 1.0, 0.2, 0.7], [30.0, 0.0, 100.0, 90.0]),
        t([1.0, 1.0, 1.0, 0.0], [0.0, 0.0, 0.0, 140.0]),
        t([0.0; 4], [255.0, 0.0, 128.0, 255.0]),
    ]
}

/// 06 §3.2 and §6.5: a gradient's transformed stops give each fragment its own transform, clamps, changing alpha and
/// clear ends included.
#[test]
fn a_gradients_transformed_stops_transform_every_fragment() {
    let ramps: Vec<Vec<(f32, Rgba)>> = vec![
        vec![(0.0, [250, 20, 30, 255]), (0.4, [20, 240, 40, 255]), (1.0, [10, 30, 250, 255])],
        vec![(0.0, [250, 20, 30, 255]), (0.4, [20, 240, 40, 60]), (1.0, [10, 30, 250, 200])],
        vec![(0.0, [250, 20, 30, 0]), (0.5, [20, 240, 40, 255]), (1.0, [10, 30, 250, 0])],
        vec![(0.2, [9, 9, 9, 0]), (0.5, [9, 9, 9, 0]), (0.5, [200, 100, 0, 90]), (0.9, [0, 100, 200, 255])],
    ];
    let w = 512;
    let mut worst = 0.0_f64;
    for stops in &ramps {
        for t in transforms() {
            let paint = Paint::Linear { stops: stops.clone(), unit_to_pixel: [f64::from(w), 0.0, 0.0, 1.0, 0.0, 0.0] };
            let mut items = vec![fill(rect(0.0, 0.0, f64::from(w), 1.0), paint)];
            transform_items(&mut items, &t, &mut Texels::default(), 0).unwrap();
            let got = draw((w, 1), CLEAR, &[Node::Items(items)]);
            for (x, px) in got.as_chunks::<4>().0.iter().enumerate() {
                let at = (x as f64 + 0.5) / f64::from(w);
                // The untransformed fragment: premultiplied colour, linear between the stops (the first and last held).
                let next = stops.iter().position(|(o, _)| f64::from(*o) > at);
                let pre = |c: &Rgba, i: usize| {
                    if i == 3 { f64::from(c[3]) } else { f64::from(c[i]) * f64::from(c[3]) / 255.0 }
                };
                let here: [f64; 4] = std::array::from_fn(|i| match next {
                    Some(0) => pre(&stops[0].1, i),
                    None => pre(&stops[stops.len() - 1].1, i),
                    Some(n) => {
                        let ((o0, c0), (o1, c1)) = (&stops[n - 1], &stops[n]);
                        let f = (at - f64::from(*o0)) / (f64::from(*o1) - f64::from(*o0));
                        pre(c0, i) * (1.0 - f) + pre(c1, i) * f
                    }
                });
                let want = by_formula(&t, here);
                for (g, w) in px.iter().zip(want) {
                    let off = (f64::from(*g) - w).abs();
                    assert!(off <= 2.0, "{stops:?} under {t:?} at {x}: {px:?}, {want:?}");
                    worst = worst.max(off);
                }
            }
        }
    }
    println!("the largest difference from the formula: {worst:.2} levels");
}

/// One drawable transformed in place is the same drawable flattened (06 §3.2: they differ only where drawables
/// overlap): each kind of paint, at its inner pixels. An edge pixel differs by rule, for an added alpha or a clamp sees
/// the coverage in a flatten.
#[test]
fn one_drawable_transformed_in_place_agrees_with_its_flatten() {
    for (n, t) in transforms().into_iter().enumerate() {
        for (name, item) in paints() {
            let whole = match item.clone() {
                Item::Fill { paint, rule, .. } => Item::Fill { path: rect(0.0, 0.0, 72.0, 72.0), rule, paint },
                _ => continue,
            };
            let mut inside = vec![whole.clone()];
            transform_items(&mut inside, &t, &mut Texels::default(), u64::MAX).unwrap();
            let here = draw((72, 72), CLEAR, &[Node::Items(inside)]);
            let flat =
                draw((72, 72), CLEAR, &[scope(ScopeKind::Flatten(t), [0, 0, 72, 72], vec![Node::Items(vec![whole])])]);
            let (most, pixels) = difference(&here, &flat);
            println!("{name} under {t:?}: {pixels} pixels differ, by at most {most}");
            // A texel is transformed before it is sampled: where a clamp falls between two texels the two orders differ
            // (SI-260), as does the edge of a placed image. Without a clamp every paint agrees.
            if n == 0 || !name.contains("texture") {
                assert!(most <= 2, "{name} under {t:?}: {most}");
            }
        }
    }
}

/// Ruling G-10 condition 6: the transformed texels of an animated transform are one frame's only. A hundred frames over
/// one texture, drawn twice in each, hold one copy a frame and give the pixels of a store without a bound; at the bound
/// a second image is refused, and nothing is held for it.
#[test]
fn an_animated_transform_keeps_the_texel_cache_within_its_bound() {
    let (_, tiled) = paints().swap_remove(4);
    let one = 8 * 8 * 4;
    let at =
        |f: u32| ColourTransform { mult: [f64::from(f) / 100.0, 1.0, 1.0, 1.0], add: [0.0, f64::from(f), 0.0, 0.0] };
    let mut seen = std::collections::BTreeSet::new();
    for f in 0..100 {
        let frame = |max| {
            let mut items = vec![tiled.clone(), moved(&tiled, 20.0, 0.0)];
            let mut texels = Texels::default();
            transform_items(&mut items, &at(f), &mut texels, max).unwrap();
            (draw((72, 72), CLEAR, &[Node::Items(items)]), texels.held())
        };
        let (bounded, held) = frame(one);
        assert_eq!(held, one, "one copy, used twice");
        assert_eq!((bounded.clone(), held), frame(u64::MAX));
        seen.insert(bounded);
    }
    assert!(seen.len() > 90, "the transform is seen: {}", seen.len());
    let mut texels = Texels::default();
    let max = 2 * one - 1;
    transform_items(&mut [tiled.clone()], &at(1), &mut texels, max).unwrap();
    let e = transform_items(&mut [tiled.clone()], &at(2), &mut texels, max).unwrap_err();
    assert_eq!((e, texels.held()), (TooManyTexels { held: one, next: one }, one));
    transform_items(&mut [tiled], &ColourTransform::IDENTITY, &mut texels, max).unwrap();
    assert_eq!(texels.held(), one, "the identity makes no copy");
}

/// Ruling G-10 condition 5: the largest loss of 8-bit images. Alpha times 4, and the largest added alpha (what the
/// parameters allow), over an antialiased edge and a soft gradient, against the formula on unrounded colour. A colour
/// held at alpha `a` of 255 is known to half a level in `a`, so an added alpha that makes it opaque shows it up to
/// `127.5 / a` levels off: steps at the clear end of a soft gradient.
#[test]
fn the_eight_bit_worst_case_is_within_its_stated_step() {
    let side = 256_u32;
    let soft = Paint::Linear {
        stops: vec![(0.0, [200, 120, 40, 0]), (1.0, [200, 120, 40, 255])],
        unit_to_pixel: [256.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let edge = vec![El::MoveTo(0.0, 40.0), El::LineTo(256.0, 57.3), El::LineTo(256.0, 256.0), El::LineTo(0.0, 256.0)];
    let added = |a: f64| ColourTransform { mult: [1.0; 4], add: [0.0, 0.0, 0.0, a] };
    for (name, t) in [
        ("alpha x 4", ColourTransform { mult: [1.0, 1.0, 1.0, 4.0], add: [0.0; 4] }),
        ("alpha + 64", added(64.0)),
        ("alpha + 255", added(255.0)),
    ] {
        // The source's rounding (one level, its own half and the rasteriser's) as the alpha's change shows it.
        let bound = |a: f64| 4.0_f64.max(1.0 + 255.0 / a.max(0.5) * t.add[3] / 255.0);
        let flat = |item: Item| {
            let b = [0, 0, side as i32, side as i32];
            draw((side, side), CLEAR, &[scope(ScopeKind::Flatten(t), b, vec![Node::Items(vec![item])])])
        };
        let ramp = flat(fill(rect(0.0, 0.0, 256.0, 1.0), soft.clone()));
        let (mut off, mut step, mut seen) = (0.0_f64, 0, 0);
        let row = ramp[..side as usize * 4].as_chunks::<4>().0;
        for (x, px) in row.iter().enumerate() {
            let a = (x as f64 + 0.5) / 256.0;
            let want = by_formula(&t, [200.0 * a, 120.0 * a, 40.0 * a, 255.0 * a]);
            let here = px.iter().zip(want).fold(0.0_f64, |m, (g, w)| m.max((f64::from(*g) - w).abs()));
            assert!(here <= bound(255.0 * a), "{name} at {x}: {here} past {}", bound(255.0 * a));
            off = off.max(here);
            seen += usize::from(here > 4.0);
            if x > 0 {
                step = px.iter().zip(&row[x - 1]).fold(step, |m, (a, b)| m.max(a.abs_diff(*b)));
            }
        }
        println!(
            "{name}: the gradient is at most {off:.2} levels from the formula, its largest step {step}; {seen} of 256 \
             pixels are more than 4 levels off"
        );
        // The edge: full colour, its alpha by coverage; every pixel keeps the colour's proportions to a level of alpha.
        let cut = flat(fill(edge.clone(), Paint::Solid([200, 120, 40, 255])));
        let plain =
            draw((side, side), CLEAR, &[Node::Items(vec![fill(edge.clone(), Paint::Solid([200, 120, 40, 255]))])]);
        let mut off = 0.0_f64;
        for (px, was) in cut.as_chunks::<4>().0.iter().zip(plain.as_chunks::<4>().0) {
            let a = f64::from(was[3]);
            let want = by_formula(&t, [200.0 * a / 255.0, 120.0 * a / 255.0, 40.0 * a / 255.0, a]);
            let here = px.iter().zip(want).fold(0.0_f64, |m, (g, w)| m.max((f64::from(*g) - w).abs()));
            assert!(here <= bound(a), "{name} at alpha {a}: {here}");
            off = off.max(here);
        }
        println!("{name}: the edge is at most {off:.2} levels from the formula");
    }
}

/// 06 §6.9's final high-quality textures: filtered sampling blends neighbouring pixels of an image drawn larger; without
/// it every output pixel is one of the image's own. A scope above the image samples it alike.
#[test]
fn an_image_is_sampled_filtered_or_by_its_nearest_pixel() {
    let image = Paint::Image {
        rgba: Arc::new([[0u8, 0, 0, 255], [255, 255, 255, 255]].concat()),
        width: 2,
        height: 1,
        unit_to_pixel: [16.0, 0.0, 0.0, 4.0, 0.0, 0.0],
        repeat: false,
    };
    let plain = vec![Node::Items(vec![fill(rect(0.0, 0.0, 16.0, 4.0), image)])];
    let mut flat = vec![Node::Scope(Scope {
        tag: 0,
        kind: ScopeKind::Flatten(ColourTransform::IDENTITY),
        bounds: [0, 0, 16, 4],
        nodes: plain.clone(),
    })];
    fit(&mut flat, [0, 0, 16, 4]);
    let greys = |nodes: &[Node], smooth: bool| {
        let options = Options { smooth, ..Options::default() };
        let px = render_nodes((16, 4), CLEAR, nodes, options, &mut go).unwrap();
        px.as_chunks::<4>().0.iter().filter(|p| p[0] != 0 && p[0] != 255).count()
    };
    for nodes in [&plain, &flat] {
        assert!(greys(nodes, true) > 0, "filtered sampling blends");
        assert_eq!(greys(nodes, false), 0, "the nearest pixel is one of the image's");
    }
}

/// Every paint under every scope: the hashes of `tests/golden/c72_scopes.json`, the same on every operating system, in
/// debug and in release (06 §6.7; `raster determinism` runs it in release on three). `TT_UPDATE_GOLDEN=1` records them.
#[test]
fn every_scope_draws_the_same_bytes_on_every_system() {
    use sha2::Digest;
    // Each paint in a cell of its own, 72 pixels wide, over a translucent band.
    let content = || -> Vec<Node> {
        let mut items = vec![solid(0.0, 40.5, 504.0, 60.25, [90, 200, 120, 90])];
        items.extend(paints().iter().enumerate().map(|(i, (_, item))| moved(item, 72.0 * i as f64, 0.0)));
        vec![Node::Items(items)]
    };
    let all = [0, 0, 504, 72];
    let one = |kind| vec![scope(kind, all, content())];
    let mask = || {
        let stops = vec![(0.0, [0, 0, 0, 255]), (1.0, [0, 0, 0, 0])];
        let across = Paint::Linear { stops, unit_to_pixel: [504.0, 0.0, 0.0, 504.0, 0.0, 0.0] };
        vec![Node::Items(vec![fill(rect(3.3, 9.1, 498.7, 63.9), across)])]
    };
    let tint = ColourTransform { mult: [0.5, 1.0, 0.25, 0.8], add: [40.0, -30.0, 0.0, 20.0] };
    let blur = |radius, angle| ScopeKind::Blur { radius, angle };
    let shade = || ScopeKind::Silhouette { colour: [30, 60, 90], opacity: 60 };
    let nested = {
        let inner = scope(blur(6.5, None), all, vec![scope(ScopeKind::Flatten(tint), all, content())]);
        vec![
            scope(shade(), all, vec![inner.clone()]),
            scope(ScopeKind::Clip { mask: mask(), inverted: false }, all, vec![inner]),
        ]
    };
    let cases = [
        ("none", content()),
        ("clip", one(ScopeKind::Clip { mask: mask(), inverted: false })),
        ("clip inverted", one(ScopeKind::Clip { mask: mask(), inverted: true })),
        ("flatten", one(ScopeKind::Flatten(tint))),
        ("silhouette", one(shade())),
        ("blur 4.5", one(blur(4.5, None))),
        ("blur 100", one(blur(100.0, None))),
        ("blur 4.5 along 30", one(blur(4.5, Some(30.0)))),
        ("blur 100 along 200", one(blur(100.0, Some(200.0)))),
        ("nested", nested),
    ];
    let got: std::collections::BTreeMap<&str, String> = cases
        .into_iter()
        .map(|(name, nodes)| {
            let hash = sha2::Sha256::digest(draw((504, 72), CLEAR, &nodes));
            (name, hash.iter().map(|b| format!("{b:02x}")).collect())
        })
        .collect();
    let distinct: std::collections::BTreeSet<&String> = got.values().collect();
    assert_eq!(distinct.len(), got.len(), "two scopes draw alike: {got:?}");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/c72_scopes.json");
    let text = serde_json::to_string_pretty(&got).unwrap() + "\n";
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden")).unwrap();
        std::fs::write(path, &text).unwrap();
    }
    let want = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert_eq!(text, want);
}
