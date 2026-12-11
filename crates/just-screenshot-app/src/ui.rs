//! UI 主题与纯矢量图标。
//!
//! 视觉基准取自微信 4.x 截图（公开复刻项目 Wcapture 的取样参数）：
//! 选区 2px 实心绿 `#00C375`、9×9 实心绿控制点、标注红 `#FA5151`、
//! 白底 `#FAFAFA` 圆角 10 / 48px 高 / 带投影的工具栏、悬停浅灰、选中变绿、
//! 选区外约 48% 黑遮罩。所有图标用 egui `Painter` 几何绘制，不依赖图片资源。
//!
//! > 版本提示：egui 0.35 使用 `CornerRadius`（u8）；若锁定更早版本，
//! >   把 `cr()` 改成 `|px| egui::Rounding::same(px as f32)` 即可。

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect as ERect, Stroke, StrokeKind, Vec2,
};

use crate::config::Config;
use just_screenshot_core::Rgba;

pub fn cr(px: u8) -> CornerRadius {
    CornerRadius::same(px)
}

pub fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

pub fn color32_from_hex(hex: &str) -> Color32 {
    c32(Rgba::from_hex(hex).unwrap_or(Rgba::WECHAT_RED))
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub accent: Color32,
    pub accent_soft: Color32,
    #[allow(dead_code)] // 预留给标注面板的独立配色
    pub annotation: Color32,
    pub toolbar_bg: Color32,
    pub toolbar_hover: Color32,
    pub toolbar_border: Color32,
    pub icon: Color32,
    pub disabled: Color32,
    pub panel_bg: Color32,
    pub panel_text: Color32,
    pub panel_text_dim: Color32,
    pub dim_alpha: u8,
    pub radius: u8,
    pub toolbar_h: f32,
    pub palette: Vec<Color32>,
}

impl Theme {
    pub fn from_config(cfg: &Config) -> Self {
        let dark = cfg.theme.eq_ignore_ascii_case("dark");
        let accent = Color32::from_rgb(0, 195, 117);
        let palette = vec![
            color32_from_hex("#FA5151"),
            color32_from_hex("#F5A623"),
            color32_from_hex("#F2C94C"),
            color32_from_hex("#07C160"),
            color32_from_hex("#00C375"),
            color32_from_hex("#10AEFF"),
            color32_from_hex("#2B6BFF"),
            color32_from_hex("#8B5CF6"),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(26, 26, 28),
        ];
        if dark {
            Self {
                accent,
                accent_soft: Color32::from_rgba_unmultiplied(0, 195, 117, 46),
                annotation: color32_from_hex(&cfg.color_hex),
                toolbar_bg: Color32::from_rgb(43, 43, 46),
                toolbar_hover: Color32::from_rgb(64, 64, 68),
                toolbar_border: Color32::from_rgb(78, 78, 82),
                icon: Color32::from_rgb(232, 232, 235),
                disabled: Color32::from_rgb(110, 110, 115),
                panel_bg: Color32::from_rgba_unmultiplied(22, 22, 25, 238),
                panel_text: Color32::from_rgb(240, 240, 242),
                panel_text_dim: Color32::from_rgb(160, 160, 166),
                dim_alpha: cfg.dim_alpha,
                radius: 10,
                toolbar_h: 48.0,
                palette,
            }
        } else {
            Self {
                accent,
                accent_soft: Color32::from_rgba_unmultiplied(0, 195, 117, 36),
                annotation: color32_from_hex(&cfg.color_hex),
                toolbar_bg: Color32::from_rgb(250, 250, 250),
                toolbar_hover: Color32::from_rgb(235, 235, 235),
                toolbar_border: Color32::from_rgb(224, 224, 224),
                icon: Color32::from_rgb(58, 58, 60),
                disabled: Color32::from_rgb(190, 190, 192),
                panel_bg: Color32::from_rgba_unmultiplied(24, 24, 27, 232),
                panel_text: Color32::from_rgb(250, 250, 252),
                panel_text_dim: Color32::from_rgb(178, 178, 184),
                dim_alpha: cfg.dim_alpha,
                radius: 10,
                toolbar_h: 48.0,
                palette,
            }
        }
    }

    pub fn corner(&self) -> CornerRadius {
        cr(self.radius)
    }
}

/// 多层半透明圆角矩形模拟 CSS box-shadow，避免依赖 Shadow API 的版本差异。
pub fn shadow(p: &Painter, rect: ERect, radius: u8) {
    for i in (1..=4).rev() {
        let spread = i as f32 * 2.0;
        p.rect_filled(
            rect.expand(spread)
                .translate(Vec2::new(0.0, i as f32 * 0.8)),
            cr(radius + i as u8),
            Color32::from_black_alpha(9),
        );
    }
}

pub fn panel(p: &Painter, rect: ERect, t: &Theme) {
    shadow(p, rect, t.radius);
    p.rect_filled(rect, t.corner(), t.toolbar_bg);
    p.rect_stroke(
        rect,
        t.corner(),
        Stroke::new(1.0, t.toolbar_border),
        StrokeKind::Middle,
    );
}

pub fn capsule(p: &Painter, rect: ERect, bg: Color32) {
    p.rect_filled(rect, cr((rect.height() / 2.0) as u8), bg);
}

// ---------------------------------------------------------------------------
// 矢量图标
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(dead_code)] // 预留 Settings/About/Window/Fullscreen/Wheel 等图标供后续扩展
pub enum Icon {
    Select,
    Rectangle,
    Ellipse,
    Arrow,
    Freehand,
    Mosaic,
    Text,
    Eraser,
    Line,
    Number,
    Highlight,
    Blur,
    Undo,
    Redo,
    Clear,
    Color,
    Brush,
    Copy,
    Save,
    Pin,
    Close,
    Done,
    Settings,
    About,
    ArrowStyle,
    MosaicLevel,
    Window,
    Fullscreen,
    Wheel,
}

/// 24×24 设计网格，按目标 rect 等比缩放。
struct C<'a> {
    p: &'a Painter,
    r: ERect,
    s: f32,
    color: Color32,
}

impl<'a> C<'a> {
    fn new(p: &'a Painter, r: ERect, color: Color32) -> Self {
        Self {
            p,
            r,
            s: r.width().min(r.height()) / 24.0,
            color,
        }
    }

    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.r.min + Vec2::new(x * self.s, y * self.s)
    }

    fn w(&self, v: f32) -> f32 {
        (v * self.s).max(1.0)
    }

    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32) {
        self.p.line_segment(
            [self.pt(x1, y1), self.pt(x2, y2)],
            Stroke::new(self.w(width), self.color),
        );
    }

    fn poly(&self, pts: &[(f32, f32)], width: f32, closed: bool) {
        let mut v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        if closed {
            if let Some(&first) = v.first() {
                v.push(first);
            }
        }
        for pair in v.windows(2) {
            self.p
                .line_segment([pair[0], pair[1]], Stroke::new(self.w(width), self.color));
        }
    }

    fn rect(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32) {
        let r = ERect::from_min_max(self.pt(x1, y1), self.pt(x2, y2));
        self.p.rect_stroke(
            r,
            cr(1),
            Stroke::new(self.w(width), self.color),
            StrokeKind::Middle,
        );
    }

    fn fill_rect(&self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.p.rect_filled(
            ERect::from_min_max(self.pt(x1, y1), self.pt(x2, y2)),
            cr(1),
            self.color,
        );
    }

    fn circle(&self, cx: f32, cy: f32, rad: f32, width: f32) {
        self.p.circle_stroke(
            self.pt(cx, cy),
            rad * self.s,
            Stroke::new(self.w(width), self.color),
        );
    }

    fn dot(&self, cx: f32, cy: f32, rad: f32) {
        self.p
            .circle_filled(self.pt(cx, cy), rad * self.s, self.color);
    }

    fn text(&self, x: f32, y: f32, s: &str, size: f32) {
        self.p.text(
            self.pt(x, y),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional((size * self.s).max(7.0)),
            self.color,
        );
    }
}

pub fn draw_icon(p: &Painter, rect: ERect, icon: Icon, color: Color32) {
    let c = C::new(p, rect, color);
    match icon {
        Icon::Select => {
            c.rect(3.0, 4.0, 20.0, 19.0, 1.6);
            c.line(11.5, 2.0, 11.5, 6.0, 1.6);
            c.line(11.5, 17.0, 11.5, 21.0, 1.6);
            c.line(2.0, 11.5, 6.0, 11.5, 1.6);
            c.line(17.0, 11.5, 21.0, 11.5, 1.6);
        }
        Icon::Rectangle => c.rect(3.5, 5.5, 20.5, 18.5, 1.8),
        Icon::Ellipse => c.circle(12.0, 12.0, 8.5, 1.8),
        Icon::Arrow => {
            c.line(3.5, 19.0, 19.5, 5.0, 2.0);
            c.poly(&[(19.5, 5.0), (12.0, 5.0), (15.0, 8.5)], 2.0, false);
            c.line(19.5, 5.0, 19.5, 12.5, 2.0);
        }
        Icon::Freehand => c.poly(
            &[
                (3.0, 17.0),
                (7.0, 8.0),
                (11.0, 16.0),
                (15.0, 6.0),
                (21.0, 14.0),
            ],
            2.0,
            false,
        ),
        Icon::Mosaic => {
            for i in 0..3 {
                for j in 0..3 {
                    let x = 3.5 + i as f32 * 6.0;
                    let y = 3.5 + j as f32 * 6.0;
                    c.rect(x, y, x + 5.0, y + 5.0, 1.0);
                }
            }
        }
        Icon::Text => {
            c.line(4.0, 5.0, 20.0, 5.0, 2.0);
            c.line(12.0, 5.0, 12.0, 19.0, 2.2);
            c.line(9.0, 19.0, 15.0, 19.0, 1.6);
        }
        Icon::Eraser => {
            c.poly(
                &[
                    (4.0, 15.0),
                    (12.0, 5.0),
                    (20.0, 13.0),
                    (12.0, 21.0),
                    (4.0, 15.0),
                ],
                1.8,
                true,
            );
            c.line(3.0, 21.0, 21.0, 21.0, 1.4);
        }
        Icon::Line => {
            c.line(4.0, 19.0, 20.0, 5.0, 1.8);
            c.dot(4.0, 19.0, 1.8);
            c.dot(20.0, 5.0, 1.8);
        }
        Icon::Number => {
            c.circle(12.0, 12.0, 8.5, 1.8);
            c.text(12.0, 12.2, "1", 11.0);
        }
        Icon::Highlight => {
            c.line(3.0, 14.0, 21.0, 14.0, 4.5);
            c.line(3.0, 18.5, 14.0, 18.5, 1.5);
        }
        Icon::Blur => {
            c.circle(9.0, 12.0, 5.0, 1.0);
            c.circle(15.0, 12.0, 5.0, 1.0);
            c.circle(12.0, 9.0, 5.0, 1.0);
        }
        Icon::Undo => {
            c.poly(&[(9.0, 6.0), (4.0, 11.0), (9.0, 16.0)], 2.0, false);
            c.line(4.0, 11.0, 17.0, 11.0, 2.0);
            c.line(17.0, 11.0, 17.0, 18.0, 1.8);
        }
        Icon::Redo => {
            c.poly(&[(15.0, 6.0), (20.0, 11.0), (15.0, 16.0)], 2.0, false);
            c.line(20.0, 11.0, 7.0, 11.0, 2.0);
            c.line(7.0, 11.0, 7.0, 18.0, 1.8);
        }
        Icon::Clear => {
            c.line(5.0, 5.0, 19.0, 19.0, 2.0);
            c.line(19.0, 5.0, 5.0, 19.0, 2.0);
        }
        Icon::Color => {
            c.circle(12.0, 12.0, 8.5, 1.6);
            c.dot(8.0, 9.0, 1.6);
            c.dot(14.0, 8.0, 1.6);
            c.dot(16.0, 14.0, 1.6);
            c.dot(9.0, 16.0, 1.6);
        }
        Icon::Brush => {
            c.line(3.0, 6.0, 21.0, 6.0, 1.2);
            c.line(3.0, 12.0, 21.0, 12.0, 2.6);
            c.line(3.0, 18.0, 21.0, 18.0, 4.0);
        }
        Icon::Copy => {
            c.rect(4.0, 4.0, 16.0, 16.0, 1.7);
            c.rect(8.0, 8.0, 20.0, 20.0, 1.7);
        }
        Icon::Save => {
            c.rect(3.5, 4.0, 20.5, 20.0, 1.7);
            c.fill_rect(7.0, 4.0, 15.0, 9.0);
            c.rect(7.0, 13.0, 17.0, 20.0, 1.2);
        }
        Icon::Pin => {
            c.poly(
                &[
                    (8.0, 3.0),
                    (16.0, 3.0),
                    (17.0, 9.0),
                    (12.0, 13.0),
                    (7.0, 9.0),
                ],
                1.8,
                true,
            );
            c.line(12.0, 13.0, 12.0, 21.0, 2.0);
        }
        Icon::Close => {
            c.line(6.0, 6.0, 18.0, 18.0, 2.0);
            c.line(18.0, 6.0, 6.0, 18.0, 2.0);
        }
        Icon::Done => c.poly(&[(4.0, 12.5), (9.5, 18.0), (20.0, 6.0)], 2.4, false),
        Icon::Settings => {
            c.circle(12.0, 12.0, 4.0, 1.8);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (a.cos(), a.sin());
                c.line(
                    12.0 + dx * 6.5,
                    12.0 + dy * 6.5,
                    12.0 + dx * 9.5,
                    12.0 + dy * 9.5,
                    1.6,
                );
            }
        }
        Icon::About => {
            c.circle(12.0, 12.0, 8.5, 1.7);
            c.text(12.0, 11.5, "i", 11.0);
            c.line(9.0, 16.5, 15.0, 16.5, 1.4);
        }
        Icon::ArrowStyle => {
            c.line(3.0, 8.0, 20.0, 8.0, 1.6);
            c.poly(&[(20.0, 8.0), (15.0, 5.0), (15.0, 11.0)], 1.4, false);
            c.line(3.0, 17.0, 20.0, 17.0, 1.6);
            c.line(20.0, 17.0, 16.0, 14.0, 1.4);
        }
        Icon::MosaicLevel => {
            c.fill_rect(3.0, 9.0, 8.0, 18.0);
            c.fill_rect(9.5, 6.0, 15.5, 18.0);
            c.fill_rect(17.0, 3.0, 21.0, 18.0);
        }
        Icon::Window => {
            c.rect(3.0, 4.0, 21.0, 20.0, 1.6);
            c.line(3.0, 8.0, 21.0, 8.0, 1.4);
            c.dot(5.5, 6.0, 0.9);
            c.dot(8.5, 6.0, 0.9);
        }
        Icon::Fullscreen => {
            for (x, y, sx, sy) in [
                (3.0, 3.0, 1.0, 1.0),
                (21.0, 3.0, -1.0, 1.0),
                (3.0, 21.0, 1.0, -1.0),
                (21.0, 21.0, -1.0, -1.0),
            ] {
                c.line(x, y, x + 5.0 * sx, y, 1.8);
                c.line(x, y, x, y + 5.0 * sy, 1.8);
            }
        }
        Icon::Wheel => {
            c.circle(12.0, 12.0, 8.0, 1.5);
            c.line(12.0, 5.0, 12.0, 10.0, 1.5);
            c.dot(12.0, 4.0, 1.4);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
pub struct ButtonResult {
    pub clicked: bool,
    pub secondary: bool,
}

/// 自绘图标按钮：悬停浅灰、选中变绿、禁用置灰，带 tooltip。
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tip: &str,
    selected: bool,
    enabled: bool,
    t: &Theme,
) -> ButtonResult {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
    let hovered = resp.hovered() && enabled;
    let bg = if !enabled {
        Color32::TRANSPARENT
    } else if selected {
        t.accent_soft
    } else if hovered {
        t.toolbar_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, cr(6), bg);
    }
    if selected && enabled {
        ui.painter().rect_filled(
            ERect::from_min_max(
                Pos2::new(rect.left() + 3.0, rect.bottom() - 3.0),
                Pos2::new(rect.right() - 3.0, rect.bottom() - 1.5),
            ),
            cr(1),
            t.accent,
        );
    }
    let fg = if !enabled {
        t.disabled
    } else if selected {
        t.accent
    } else {
        t.icon
    };
    draw_icon(ui.painter(), rect.shrink(7.0), icon, fg);
    let resp = resp.on_hover_text(tip);
    ButtonResult {
        clicked: enabled && resp.clicked(),
        secondary: enabled && resp.secondary_clicked(),
    }
}

pub fn divider(ui: &mut egui::Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 34.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.center().x, rect.top() + 7.0),
            Pos2::new(rect.center().x, rect.bottom() - 7.0),
        ],
        Stroke::new(1.0, t.toolbar_border),
    );
}
