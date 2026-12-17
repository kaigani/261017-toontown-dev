//! M7 C7.3a: a batch of small pictures (design note `reviews/M7-design-particles.md` §8; ruling G-31 items 5 and 8).
//! Builder-owned.

use std::sync::Arc;

use tt_render::scope::{
    Batch, ColourTransform, NO_SCOPE, Node, Refused, Scope, ScopeKind, Stamp, Variant, check_offscreen, fit,
};
use tt_render::{El, Item, Options, Paint, RenderError, Rgba, Rule, render_nodes};

const CLEAR: Rgba = [0; 4];
const SKY: Rgba = [40, 90, 160, 255];

fn draw(size: u32, background: Rgba, nodes: &[Node]) -> Vec<u8> {
    render_nodes((size, size), background, nodes, Options::default(), &mut |_| Ok(())).unwrap()
}

fn square(x: f64, y: f64, s: f64, c: Rgba) -> Item {
    let path = vec![El::MoveTo(x, y), El::LineTo(x + s, y), El::LineTo(x + s, y + s), El::LineTo(x, y + s), El::Close];
    Item::Fill { path, rule: Rule::NonZero, paint: Paint::Solid(c) }
}

/// Three fills that overlap, a stroke over them and a small bitmap, about (0, 0).
fn sprite() -> Vec<Item> {
    let image = Paint::Image {
        rgba: Arc::new((0..64_u8).map(|i| if i % 4 == 3 { 200 } else { i * 3 }).collect()),
        width: 4,
        height: 4,
        unit_to_pixel: [8.0, 0.0, 0.0, 8.0, -4.0, -4.0],
        repeat: false,
    };
    let bitmap = vec![El::MoveTo(-4.0, -4.0), El::LineTo(4.0, -4.0), El::LineTo(4.0, 4.0), El::LineTo(-4.0, 4.0)];
    vec![
        square(-10.0, -10.0, 12.0, [250, 30, 30, 255]),
        square(-4.0, -6.0, 13.0, [30, 220, 60, 255]),
        square(-7.0, -1.0, 11.0, [40, 60, 240, 255]),
        Item::Stroke {
            path: vec![El::MoveTo(-12.0, 8.0), El::LineTo(11.0, -9.0)],
            width: 3.0,
            paint: Paint::Solid([255; 4]),
        },
        Item::Fill { path: bitmap, rule: Rule::NonZero, paint: image },
    ]
}

fn at(x: f64, y: f64, turn: f64, size: f64, alpha: f32) -> Stamp {
    let (s, c) = (turn.sin() * size, turn.cos() * size);
    Stamp { transform: [c, s, -s, c, x, y], variant: 0, alpha }
}

fn batch(variants: Vec<Vec<Item>>, places: Vec<Stamp>) -> Node {
    Node::Batch(Batch { variants: variants.into_iter().map(Into::into).collect(), places })
}

/// The same picture as a drawing under a flatten with the alpha, which is how 06 makes one picture fade.
fn faded_drawing(p: Stamp) -> Node {
    let half = ColourTransform { mult: [1.0, 1.0, 1.0, f64::from(p.alpha)], add: [0.0; 4] };
    let nodes = vec![Node::Items(vec![Item::Layer { transform: p.transform, items: sprite() }])];
    Node::Scope(Scope { kind: ScopeKind::Flatten(half), bounds: [0, 0, 96, 96], nodes, tag: 0 })
}

fn most(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

/// G-31 item 5: at half alpha the overlaps do not show through. The control gives each item the alpha.
#[test]
fn a_place_that_fades_is_one_picture() {
    for ground in [CLEAR, SKY] {
        for p in [at(48.0, 48.0, 0.0, 1.0, 0.5), at(40.3, 51.7, 0.6, 2.3, 0.5), at(47.1, 46.2, 2.2, 1.7, 0.21)] {
            let got = draw(96, ground, &[batch(vec![sprite()], vec![p])]);
            let want = draw(96, ground, &[faded_drawing(p)]);
            assert!(got.iter().any(|v| *v != 0));
            assert!(most(&got, &want) <= 1, "{p:?} on {ground:?}: {}", most(&got, &want));
            let each = sprite()
                .into_iter()
                .take(4)
                .map(|mut i| {
                    if let Item::Fill { paint: Paint::Solid(c), .. } | Item::Stroke { paint: Paint::Solid(c), .. } =
                        &mut i
                    {
                        c[3] = (255.0 * p.alpha).round() as u8;
                    }
                    i
                })
                .collect();
            let control = draw(96, ground, &[Node::Items(vec![Item::Layer { transform: p.transform, items: each }])]);
            assert!(most(&control, &want) > 30, "the control differs: {}", most(&control, &want));
        }
    }
}

/// An opaque place is the drawing itself, bit for bit; places stand one over the other in order.
#[test]
fn places_are_drawn_in_order_and_opaque_ones_exactly() {
    let places = vec![at(30.0, 30.0, 0.3, 1.5, 1.0), at(44.0, 40.0, 1.1, 2.0, 1.0), at(60.0, 52.0, 0.0, 1.0, 1.0)];
    let layers = places.iter().map(|p| Item::Layer { transform: p.transform, items: sprite() }).collect();
    let got = draw(96, SKY, &[batch(vec![sprite()], places.clone())]);
    assert_eq!(got, draw(96, SKY, &[Node::Items(layers)]));
    let mut back = places;
    back.reverse();
    assert_ne!(got, draw(96, SKY, &[batch(vec![sprite()], back)]));
    // Clear places, and ones whose picture the batch does not have, draw nothing.
    let none = vec![at(48.0, 48.0, 0.0, 1.0, 0.0), Stamp { variant: 7, ..at(48.0, 48.0, 0.0, 1.0, 1.0) }];
    assert_eq!(draw(96, SKY, &[batch(vec![sprite(), vec![]], none)]), draw(96, SKY, &[]));
}

/// G-31 item 8: the box of a scope around a batch holds every place: the bytes are those of a box as large as any.
#[test]
fn a_scope_around_a_batch_loses_nothing_at_the_edge() {
    let places: Vec<Stamp> = (0..24)
        .map(|i| at(f64::from(i * 37 % 110) - 8.0, f64::from(i * 53 % 108) - 6.0, f64::from(i), 1.4, 0.7))
        .collect();
    let nodes = || vec![batch(vec![sprite()], places.clone())];
    let all = vec![Node::Items(vec![square(-200.0, -200.0, 500.0, [255; 4])])];
    for kind in [
        ScopeKind::Blur { radius: 14.0, angle: None },
        ScopeKind::Blur { radius: 20.0, angle: Some(30.0) },
        ScopeKind::Silhouette { colour: [20, 20, 60], opacity: 80 },
        ScopeKind::Clip { mask: all.clone(), inverted: false },
    ] {
        let mut close = vec![Node::Scope(Scope { kind: kind.clone(), bounds: [0; 4], nodes: nodes(), tag: 0 })];
        fit(&mut close, [0, 0, 96, 96]);
        // The same with an invisible square around everything, whose box is everything the scope can reach.
        let mut wide = nodes();
        wide.push(Node::Items(vec![square(-200.0, -200.0, 500.0, [0; 4])]));
        let mut whole = vec![Node::Scope(Scope { kind: kind.clone(), bounds: [0; 4], nodes: wide, tag: 0 })];
        fit(&mut whole, [0, 0, 96, 96]);
        let got = draw(96, SKY, &close);
        assert_ne!(got, draw(96, SKY, &[]));
        assert_eq!(got, draw(96, SKY, &whole), "{kind:?}");
    }
}

/// A piece of a broken picture is the picture inside its outline, as a clip by the same outline gives it; a fading one
/// is one picture still. The control, the sprite uncut, differs.
#[test]
fn a_cut_place_is_the_picture_inside_its_outline() {
    let outline = vec![El::MoveTo(-9.0, -8.0), El::LineTo(7.5, -5.0), El::LineTo(3.0, 6.5), El::LineTo(-6.0, 4.0)];
    let cut =
        |p: Stamp| Node::Batch(Batch { variants: vec![Variant::piece(&sprite(), outline.clone())], places: vec![p] });
    for p in [at(48.0, 48.0, 0.0, 2.0, 1.0), at(40.3, 51.7, 0.6, 2.3, 1.0), at(47.1, 46.2, 2.2, 1.7, 0.4)] {
        let mask = Item::Fill { path: outline.clone(), rule: Rule::EvenOdd, paint: Paint::Solid([255; 4]) };
        let mask = vec![Node::Items(vec![Item::Layer { transform: p.transform, items: vec![mask] }])];
        let clip = ScopeKind::Clip { mask, inverted: false };
        let clipped = Node::Scope(Scope { kind: clip, bounds: [0, 0, 96, 96], nodes: vec![faded_drawing(p)], tag: 0 });
        for ground in [CLEAR, SKY] {
            let (got, want) = (draw(96, ground, &[cut(p)]), draw(96, ground, std::slice::from_ref(&clipped)));
            assert!(most(&got, &want) <= 2, "{p:?} on {ground:?}: {}", most(&got, &want));
            let uncut = draw(96, ground, &[batch(vec![sprite()], vec![p])]);
            assert!(most(&uncut, &want) > 30, "the control differs: {}", most(&uncut, &want));
        }
    }
    // A piece beside everything the picture has is nothing, and no error.
    let beside = vec![El::MoveTo(50.0, 50.0), El::LineTo(60.0, 50.0), El::LineTo(55.0, 60.0)];
    let none = Batch { variants: vec![Variant::piece(&sprite(), beside)], places: vec![at(20.0, 20.0, 0.0, 1.0, 1.0)] };
    assert_eq!(draw(96, SKY, &[Node::Batch(none)]), draw(96, SKY, &[]));
}

/// What a frame of 3,000 fading drops costs beside 3,000 opaque ones (`--nocapture`); no bound here (D-45).
#[test]
fn three_thousand_places_are_drawn() {
    let drop = vec![square(-1.0, -12.0, 2.0, [200, 220, 255, 255]), square(-1.0, -4.0, 3.0, [240, 250, 255, 255])];
    for alpha in [1.0, 0.5] {
        let places =
            (0..3000).map(|i| at(f64::from(i * 619 % 1920), f64::from(i * 347 % 1080), 0.2, 1.5, alpha)).collect();
        let started = std::time::Instant::now();
        let out = render_nodes(
            (1920, 1080),
            CLEAR,
            &[batch(vec![drop.clone()], places)],
            Options::default(),
            &mut |_| Ok(()),
        )
        .unwrap();
        println!("3,000 places at alpha {alpha}: {:.0} ms", started.elapsed().as_secs_f64() * 1e3);
        assert!(out.iter().any(|v| *v != 0));
    }
}

/// G-56 item 5: a place that fades or is cut is drawn in a layer, and the largest of a batch counts as the images of the
/// scopes do, with those around it.
#[test]
fn the_layers_of_a_batch_count_as_offscreen_images() {
    let block = || vec![square(0.0, 0.0, 6.0, [200, 30, 30, 255])];
    let (full, part) = (|x: f64| at(x, 4.0, 0.0, 1.0, 1.0), |x: f64| at(x, 4.0, 0.0, 1.0, 0.5));
    // 6 pixels and one on each side.
    let layer = 8 * 8 * 4;
    let peak = |nodes: &[Node]| check_offscreen(nodes, (16, 16), u64::MAX).unwrap();
    assert_eq!(peak(&[batch(vec![block()], vec![full(1.0), full(5.0)])]), 0, "opaque and whole: none");
    assert_eq!(peak(&[batch(vec![block()], vec![part(4.0), part(2.0)])]), layer, "one after another");
    let large = Stamp { transform: [1e6, 0.0, 0.0, 1e6, -5e6, -5e6], ..part(0.0) };
    assert_eq!(peak(&[batch(vec![block()], vec![part(4.0), large])]), 16 * 16 * 4, "the part in the frame");
    assert_eq!(peak(&[batch(vec![block()], vec![part(40.0)])]), 0, "outside it");
    assert_eq!(peak(&[batch(vec![block()], vec![Stamp { alpha: 0.0, ..part(4.0) }])]), 0, "clear: not drawn");
    let outline = vec![El::MoveTo(1.0, 1.0), El::LineTo(5.0, 1.0), El::LineTo(5.0, 5.0), El::LineTo(1.0, 5.0)];
    let cut = || Batch { variants: vec![Variant::piece(&block(), outline.clone())], places: vec![full(4.0)] };
    assert_eq!(peak(&[Node::Batch(cut())]), 6 * 6 * 4, "a cut place though opaque");
    // On top of what the scope around it holds, and refused with that scope's name before any pixel.
    let whole = ScopeKind::Flatten(ColourTransform::IDENTITY);
    let faded = || vec![batch(vec![block()], vec![part(4.0)])];
    let nodes = [Node::Scope(Scope { kind: whole, bounds: [0, 0, 16, 16], nodes: faded(), tag: 9 })];
    let image = 16 * 16 * 4;
    assert_eq!(peak(&nodes), image + layer);
    let drawn = |nodes: &[Node], max_offscreen: u64| {
        render_nodes((16, 16), CLEAR, nodes, Options { max_offscreen, ..Options::default() }, &mut |_| Ok(()))
    };
    assert!(drawn(&nodes, image + layer).is_ok());
    let max = image + layer - 1;
    let refused = RenderError::Scopes(Refused::Offscreen { tag: 9, held: image, next: layer, max });
    assert_eq!(drawn(&nodes, max).unwrap_err(), refused);
    let refused = RenderError::Scopes(Refused::Offscreen { tag: NO_SCOPE, held: 0, next: layer, max: 0 });
    assert_eq!(drawn(&faded(), 0).unwrap_err(), refused);
}
