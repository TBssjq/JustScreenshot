//! 不依赖任何 GUI 的核心逻辑演示：
//! `cargo run -p just-screenshot-core --example editing`
//!
//! 构造测试图 -> 框选 -> 矩形/箭头/马赛克/序号/荧光笔/模糊 -> 撤销重做
//! -> 取色 HEX -> 窗口校准 -> 多屏混合 DPI 布局 -> 渲染导出 RGBA。

use just_screenshot_core::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut base = Frame::new(160, 120);
    for y in 0..120 {
        for x in 0..160 {
            base.set_pixel(
                x,
                y,
                Rgba::rgb((x as u8).wrapping_mul(2), (y as u8).wrapping_mul(2), 90),
            );
        }
    }

    let mut s = Session::new(base);
    s.selection.set_rect(Rect::from_xywh(20, 20, 120, 80));

    // 1) 矩形（矩形）
    s.set_tool(Tool::Rectangle);
    s.on_press(Point::new(30, 30), None);
    s.on_move(Point::new(90, 70));
    s.on_release();

    // 2) 箭头（箭头）
    s.set_tool(Tool::Arrow);
    s.on_press(Point::new(40, 80), None);
    s.on_move(Point::new(110, 40));
    s.on_release();

    // 3) 马赛克：三级强度 + 快速拖拽插值 + 去重
    s.set_mosaic_level(MosaicLevel::Coarse);
    s.set_tool(Tool::Mosaic);
    s.on_press(Point::new(50, 50), None);
    s.on_move(Point::new(110, 50));
    s.on_release();

    // 4) 序号标注（自动递增）
    s.set_tool(Tool::Number);
    s.on_press(Point::new(35, 35), None);
    s.on_press(Point::new(60, 35), None);

    // 5) 荧光笔 + 区域模糊
    s.set_tool(Tool::Highlight);
    s.on_press(Point::new(45, 90), None);
    s.on_move(Point::new(100, 90));
    s.on_release();
    s.set_tool(Tool::Blur);
    s.on_press(Point::new(70, 55), None);
    s.on_move(Point::new(95, 75));
    s.on_release();

    // 6) 文字与双击编辑
    s.set_tool(Tool::Text);
    s.on_press(Point::new(25, 25), Some("旧文字".into()));
    println!(
        "text before edit: {:?}",
        s.existing_text_at(Point::new(29, 29))
    );
    s.edit_text_at(Point::new(29, 29), "新文字");

    println!(
        "shapes = {}, next number = {}",
        s.layer.len(),
        s.next_number
    );
    println!("undo stack = {}", s.history.undo_len());
    assert!(s.undo());
    println!("after undo = {}", s.layer.len());
    assert!(s.redo());
    println!("after redo = {}", s.layer.len());

    // 7) 放大器取色（122×90 / 30×22 / RGB 文本 + HEX）
    let amp = sample_amplifier(
        &s.frame,
        Point::new(60, 60),
        Some(s.selection.rect),
        &AmplifierConfig::default(),
    );
    println!(
        "{} | {} | {} | {}",
        amp.rgb_text, amp.hex_text, amp.size_text, amp.coord_text
    );

    // 8) 窗口自动校准 + 滚轮切层级
    let windows = [
        Rect::from_xywh(0, 0, 160, 120),
        Rect::from_xywh(20, 20, 120, 80),
        Rect::from_xywh(40, 40, 40, 30),
    ];
    println!(
        "smallest window = {:?}",
        smallest_window_at(&windows, Point::new(50, 50))
    );
    println!(
        "level candidates = {:?}",
        candidates_at(&windows, Point::new(50, 50)).len()
    );

    // 9) 混合 DPI 多屏布局：1x 副屏 + 2x 主屏，画布无透明缝
    let displays = vec![
        DisplayInfo {
            name: "side".into(),
            origin: Point::new(-1920, 0),
            size: (1920, 1080),
            scale: ScaleFactor::new(1.0),
        },
        DisplayInfo {
            name: "main".into(),
            origin: Point::new(0, 0),
            size: (1920, 1080),
            scale: ScaleFactor::new(2.0),
        },
    ];
    let layout = ScreenLayout::new(&displays, &[(1920, 1080), (3840, 2160)]);
    println!(
        "virtual desktop = {}x{} @{}x, tiles = {}, need resample = {}",
        layout.width,
        layout.height,
        layout.canvas_scale.0,
        layout.tiles.len(),
        layout.needs_resampling()
    );

    // 10) 预览与导出共用同一条渲染管线
    let out = s.render_result(&NoopTextRasterizer)?;
    println!(
        "export = {}x{} RGBA ({} bytes), top-left = {:?}",
        out.width,
        out.height,
        out.len(),
        out.pixel(0, 0)
    );
    println!("version = {VERSION}, tools = 12");
    Ok(())
}
