// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What it takes to paint a panel for the first time, and once more: only this thread by itself, and no window anywhere.
//! `cargo test -p smooth-shell --profile fast what_a_page_costs -- --ignored --nocapture`.
use super::*;
use crate::surface::{strip, tile};
use crate::ui::{Ctx, Out, Ui};
use crate::views;
use smooth_compose::Gfx;
use smooth_core::rect;

/// Milliseconds of this thread, and by the clock.
fn time<T>(f: impl FnOnce() -> T) -> (T, f64, f64) {
    let (was, since) = (fluid::own(), Instant::now());
    let out = f();
    (out, fluid::own() - was, since.elapsed().as_secs_f64() * 1000.0)
}

#[test]
#[ignore = "measures, and paints everything there is"]
fn what_a_page_costs() {
    let _queue = crate::bench::stage();
    let gfx = Gfx::new().unwrap();
    let k = std::env::var("SMOOTH_SCALE").ok().and_then(|k| k.parse().ok()).unwrap_or(1.0f32);
    let ctx = Ctx { docked: false, apps: 9, monitor: 1, w: 2560.0 / k, h: 1380.0 / k, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    println!(
        "milliseconds of this thread, first and again; the last number is by the clock\n{:<18}| {:^13} | {:^13} | {:^13} | {:^13} | {:^20} | texts",
        "", "size", "written down", "the page", "list written", "strips"
    );
    let mut sums = [0.0; 10];
    let only = std::env::var("SMOOTH_ONLY").ok();
    let pages = crate::state::Page::ALL.iter().map(|p| (format!("{p:?}"), Some(What::Settings(*p))));
    let panels = PLACES.iter().filter(|p| !["themes", "arranging", "screens", "covers", "typing", "menu", "about"].contains(p) && !p.starts_with("settings"));
    for (name, page) in panels.map(|p| (p.to_string(), None)).chain(pages).filter(|p| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == p.0))) {
        let mut st = crate::render::demo(true, None, None);
        crate::render::desk(&mut st);
        let Some(what) = page.or_else(|| crate::render::pick(&mut st, &name)?.into_iter().next()) else { continue };
        let mut row = vec![];
        let (mut n, mut texts) = (0, vec![]);
        for _ in 0..2 {
            let was = smooth_compose::tally::sums()[smooth_compose::tally::What::Text as usize];
            let ((w, h), size, _) = time(|| views::size(&st, &gfx.shared, ctx, &what));
            let all = rect(0.0, 0.0, w, h);
            let (_, dry, _) = time(|| {
                gfx.rehearse(w, h, k, all, |p| {
                    let mut ui = Ui::staged(p, &st, ctx);
                    views::draw(&mut ui, &what);
                    ui.done();
                })
            });
            let mut out = Out::default();
            let page = gfx.layer().unwrap();
            let (_, paint, mut clock) = time(|| {
                page.paint(w, h, k, |p| {
                    let mut ui = Ui::staged(p, &st, ctx);
                    views::draw(&mut ui, &what);
                    out = ui.done();
                })
            });
            let (mut list, mut strips) = (0.0, 0.0);
            if let Some((r, total)) = out.body {
                let t = tile(k);
                let to = (((r.h + t * 0.5).min(total - 1.0)) / t) as i32;
                list = time(|| {
                    gfx.rehearse(r.w, total, k, rect(0.0, 0.0, r.w, (to + 1) as f32 * t), |p| {
                        let mut ui = Ui::staged(p, &st, ctx);
                        views::body(&mut ui, &what);
                        ui.done();
                    })
                })
                .1;
                n = to + 1;
                for i in 0..=to {
                    let (y, high) = strip(i, total, k);
                    let l = gfx.layer().unwrap();
                    let (_, a, b) = time(|| {
                        l.paint(r.w, high, k, |p| {
                            p.inner(rect(0.0, -y, r.w, total), |p| {
                                let mut ui = Ui::staged(p, &st, ctx);
                                views::body(&mut ui, &what);
                                ui.done();
                            })
                        })
                    });
                    (strips, clock) = (strips + a, clock + b);
                }
            }
            texts.push(smooth_compose::tally::sums()[smooth_compose::tally::What::Text as usize] - was);
            row.push([size, dry, paint, list, strips, clock]);
        }
        let of = |i: usize| format!("{:>6.2} {:>6.2}", row[0][i], row[1][i]);
        println!("{name:<18}| {} | {} | {} | {} | {n:>2} {} | {:>4} {:>3} | {}", of(0), of(1), of(2), of(3), of(4), texts[0], texts[1], of(5));
        for i in 0..5 {
            (sums[i], sums[i + 5]) = (sums[i] + row[0][i], sums[i + 5] + row[1][i]);
        }
    }
    println!("all: {}", (0..5).map(|i| format!("{:.1} {:.1}", sums[i], sums[i + 5])).collect::<Vec<_>>().join(" | "));
}
