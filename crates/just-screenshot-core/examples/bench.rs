//! 轻量性能基准：`cargo run --release -p just-screenshot-core --example bench`
//!
//! 不引入 criterion，避免为一次对比拉入额外依赖；数字用于同一台机器前后对比。

use std::time::Instant;

use just_screenshot_core::{
    render_into, Cell, Frame, MosaicGrid, NoopTextRasterizer, Point, Rect, Rgba, Shape,
};

fn bench(name: &str, iters: u32, mut f: impl FnMut()) {
    for _ in 0..2 {
        f();
    }
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(iters);
    println!("{name:<28} {ms:8.2} ms/iter");
}

fn main() {
    let base = Frame::filled(3840, 2160, Rgba::rgb(30, 40, 50));
    let full = Rect::from_xywh(0, 0, 3840, 2160);
    let mut crop_out = Frame::new(0, 0);

    bench("crop 4K (alloc)", 50, || {
        let out = base.crop(full);
        std::hint::black_box(out);
    });
    bench("crop 4K (reuse)", 50, || {
        base.crop_into(full, &mut crop_out);
    });

    bench("resample 1080p -> 4K", 10, || {
        let out = base.resample_nearest(3840, 2160);
        std::hint::black_box(out);
    });

    let mut shapes = Vec::new();
    for i in 0..50 {
        let x = 40 + (i % 10) * 360;
        let y = 40 + (i / 10) * 400;
        shapes.push(Shape::Rectangle {
            rect: Rect::from_xywh(x, y, 280, 300),
            color: Rgba::WECHAT_RED,
            width: 3,
        });
    }
    let grid = MosaicGrid::new(20, 18);
    let cells: Vec<Cell> = (0..1000)
        .map(|i| Cell {
            col: i % 100,
            row: i / 100,
        })
        .collect();
    shapes.push(Shape::Mosaic { cells, grid });
    shapes.push(Shape::Blur {
        rect: Rect::from_xywh(1200, 700, 800, 600),
        radius: 12,
    });

    let mut render_out = Frame::new(0, 0);
    bench("render 4K (alloc)", 10, || {
        let out = just_screenshot_core::render(&base, full, &shapes, &NoopTextRasterizer);
        std::hint::black_box(out);
    });
    bench("render 4K (reuse)", 10, || {
        render_into(&mut render_out, &base, full, &shapes, &NoopTextRasterizer);
    });
    bench("  rects only", 20, || {
        render_into(
            &mut render_out,
            &base,
            full,
            &shapes[..50],
            &NoopTextRasterizer,
        );
    });
    bench("  mosaic only", 10, || {
        render_into(
            &mut render_out,
            &base,
            full,
            &shapes[50..51],
            &NoopTextRasterizer,
        );
    });
    bench("  blur only", 10, || {
        render_into(
            &mut render_out,
            &base,
            full,
            &shapes[51..52],
            &NoopTextRasterizer,
        );
    });

    bench("mosaic stroke long drag", 20, || {
        let cells = grid.cells_for_stroke(&[Point::new(100, 100), Point::new(3700, 2000)]);
        std::hint::black_box(cells.len());
    });
}
