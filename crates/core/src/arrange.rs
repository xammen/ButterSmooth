// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Arranging the widgets of the bar: which size fits, where a dragged one lands, how gently they move meanwhile.
use crate::config::{Island, Width};

/// How long a press has to rest before the widgets can be arranged, in milliseconds.
pub const HOLD: u32 = 500;
/// Left alone for this long, the bar goes back to normal by itself.
pub const IDLE: u32 = 60_000;

/// A widget and the widths it can have, from the chosen size down to the smallest one.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub kind: Island,
    pub sizes: Vec<(Width, f32)>,
}

/// Gives every widget the largest of its sizes with which `fits` holds for the width of them all, `gap` after each.
/// Wide ones become normal first, then normal ones compact, and only then do some leave. Each time the one furthest
/// from the music goes first and the music last, so that the same bar always comes out the same. What cannot leave stays
/// even when it is too much.
pub fn fit(wants: &[Want], gap: f32, fits: impl Fn(f32) -> bool) -> Vec<(Island, Width, f32)> {
    let mid = wants.iter().position(|w| w.kind == Island::Music).unwrap_or(wants.len() / 2);
    let mut queue: Vec<usize> = (0..wants.len()).collect();
    queue.sort_by_key(|i| (wants[*i].kind == Island::Music, wants[*i].kind == Island::Status, wants[*i].kind == Island::System, std::cmp::Reverse(i.abs_diff(mid))));
    let mut now: Vec<Option<usize>> = wants.iter().map(|w| (!w.sizes.is_empty()).then_some(0)).collect();
    let total = |now: &[Option<usize>]| wants.iter().zip(now).filter_map(|(w, n)| Some(w.sizes[(*n)?].1 + gap)).sum::<f32>();
    'done: {
        for from in [Width::Wide, Width::Normal] {
            for &i in &queue {
                if fits(total(&now)) {
                    break 'done;
                }
                let Some(n) = now[i] else { continue };
                // Not every widget has something to say in less space.
                if wants[i].sizes[n].0 == from && wants[i].sizes.get(n + 1).is_some_and(|s| s.1 < wants[i].sizes[n].1) {
                    now[i] = Some(n + 1);
                }
            }
        }
        for &i in queue.iter().filter(|i| !wants[**i].kind.stays()) {
            if fits(total(&now)) {
                break 'done;
            }
            now[i] = None;
        }
    }
    wants.iter().zip(now).filter_map(|(w, n)| Some((w.kind, w.sizes[n?].0, w.sizes[n?].1))).collect()
}

/// The size whose width is nearest to the one an edge was dragged to.
pub fn snap(sizes: &[(Width, f32)], w: f32) -> Option<Width> {
    sizes.iter().min_by(|a, b| (a.1 - w).abs().total_cmp(&(b.1 - w).abs())).map(|s| s.0)
}

/// The size after this one; after the widest comes the narrowest again.
pub fn next(sizes: &[Width], now: Width) -> Width {
    let at = sizes.iter().position(|w| *w == now).unwrap_or(0);
    sizes.get((at + 1) % sizes.len().max(1)).copied().unwrap_or_default()
}

/// A small sway, by compositor only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sway {
    /// Degrees to each side.
    pub angle: f32,
    /// Seconds there and back.
    pub period: f32,
    /// How far into it this one starts, 0–1.
    pub phase: f32,
}

/// How the `n`th widget sways. Its ends move by less than a pixel up and down whatever its width, so nothing ever leaves
/// the bar, and neighbours are never in step.
pub fn sway(n: usize, w: f32) -> Sway {
    let reach = 0.9;
    Sway { angle: (reach / (w / 2.0).max(20.0)).atan().to_degrees(), period: 0.62 + 0.05 * (n % 3) as f32, phase: (n as f32 * 0.38).fract() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Island::*;
    use Width::*;

    fn want(kind: Island, sizes: &[(Width, f32)]) -> Want {
        Want { kind, sizes: sizes.to_vec() }
    }
    fn bar() -> Vec<Want> {
        vec![
            want(Memory, &[(Wide, 200.0), (Normal, 120.0), (Compact, 40.0)]),
            want(Cpu, &[(Normal, 120.0), (Compact, 40.0)]),
            want(Music, &[(Wide, 400.0), (Normal, 240.0), (Compact, 90.0)]),
            want(Status, &[(Normal, 230.0), (Compact, 70.0)]),
            want(Network, &[(Wide, 260.0), (Normal, 180.0), (Compact, 40.0)]),
        ]
    }
    fn at(room: f32) -> Vec<(Island, Width)> {
        fit(&bar(), 8.0, |w| w <= room).into_iter().map(|x| (x.0, x.1)).collect()
    }
    #[test]
    fn with_room_everyone_has_the_chosen_size() {
        assert_eq!(at(2000.0), [(Memory, Wide), (Cpu, Normal), (Music, Wide), (Status, Normal), (Network, Wide)]);
        assert_eq!(at(1250.0), at(2000.0), "exactly enough is enough");
    }
    #[test]
    fn sizes_step_down_before_anything_leaves() {
        assert_eq!(at(1249.0), [(Memory, Normal), (Cpu, Normal), (Music, Wide), (Status, Normal), (Network, Wide)]);
        assert_eq!(at(1160.0), [(Memory, Normal), (Cpu, Normal), (Music, Wide), (Status, Normal), (Network, Normal)]);
        assert_eq!(at(940.0), [(Memory, Normal), (Cpu, Normal), (Music, Normal), (Status, Normal), (Network, Normal)]);
        assert_eq!(at(860.0), [(Memory, Compact), (Cpu, Normal), (Music, Normal), (Status, Normal), (Network, Normal)]);
        assert_eq!(at(320.0), [(Memory, Compact), (Cpu, Compact), (Music, Compact), (Status, Compact), (Network, Compact)]);
        assert_eq!(at(280.0), [(Cpu, Compact), (Music, Compact), (Status, Compact), (Network, Compact)]);
        assert_eq!(at(0.0), [(Music, Compact), (Status, Compact)], "these never leave");
    }
    #[test]
    fn more_room_never_means_less() {
        let mut last = (0, 0.0);
        for room in 0..1400 {
            let v = fit(&bar(), 8.0, |w| w <= room as f32);
            let now = (v.len(), v.iter().map(|x| x.2).sum::<f32>());
            assert!(now.0 >= last.0, "{room}");
            assert!(now.0 > last.0 || now.1 >= last.1, "{room}");
            assert!(room < 320 || v.iter().map(|x| x.2 + 8.0).sum::<f32>() <= room as f32, "{room}");
            last = now;
        }
    }
    #[test]
    fn a_bar_without_music_or_without_anything_is_no_trouble() {
        assert!(fit(&[], 8.0, |_| false).is_empty());
        let v = fit(&[want(Memory, &[(Normal, 100.0)]), want(Cpu, &[])], 8.0, |w| w < 200.0);
        assert_eq!(v, [(Memory, Normal, 100.0)]);
    }
    #[test]
    fn an_edge_snaps_to_the_nearest_size() {
        let s = [(Compact, 40.0), (Normal, 120.0), (Wide, 200.0)];
        assert_eq!([-50.0, 79.0, 81.0, 159.0, 161.0, 900.0].map(|w| snap(&s, w).unwrap()), [Compact, Compact, Normal, Normal, Wide, Wide]);
        assert_eq!(snap(&[], 10.0), None);
    }
    #[test]
    fn sizes_go_round() {
        assert_eq!([Compact, Normal, Wide].map(|w| next(Music.widths(), w)), [Normal, Wide, Compact]);
        assert_eq!(next(Wallpaper.widths(), Normal), Compact);
        assert_eq!(next(Apps.widths(), Normal), Normal);
    }
    #[test]
    fn swaying_stays_within_a_pixel_and_out_of_step() {
        for w in [40.0, 90.0, 230.0, 900.0] {
            for n in 0..12 {
                let s = sway(n, w);
                assert!(s.angle > 0.0 && s.angle.to_radians().sin() * w / 2.0 < 1.0);
                assert!((s.phase - sway(n + 1, w).phase).abs() > 0.1 && (0.0..1.0).contains(&s.phase));
            }
        }
    }
}
