//! C ABI 插件层：宿主只需喂一帧屏幕像素 + 转发鼠标事件，即可获得完整的截图编辑能力。
//! 宿主（Qt / C# / Electron / 任何能调 C 的语言）只需喂一帧屏幕像素 + 转发鼠标事件，
//! Rust 侧负责选区、12 种标注、马赛克、撤销、取色和最终 RGBA 像素。

use std::ffi::CStr;
use std::os::raw::{c_char, c_int};

use just_screenshot_core::{
    ArrowStyle, Frame, MosaicLevel, NoopTextRasterizer, Point, Rect, Rgba, Session, Tool,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JustScreenshotRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl From<Rect> for JustScreenshotRect {
    fn from(r: Rect) -> Self {
        Self {
            x: r.min.x,
            y: r.min.y,
            width: r.width(),
            height: r.height(),
        }
    }
}

impl From<JustScreenshotRect> for Rect {
    fn from(r: JustScreenshotRect) -> Self {
        Rect::from_xywh(r.x, r.y, r.width, r.height)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JustScreenshotStyle {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
    pub width: u32,
    pub font_size: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JustScreenshotBuffer {
    pub data: *mut u8,
    pub len: usize,
    pub width: u32,
    pub height: u32,
}

impl Default for JustScreenshotBuffer {
    fn default() -> Self {
        Self {
            data: std::ptr::null_mut(),
            len: 0,
            width: 0,
            height: 0,
        }
    }
}

/// extern "C" 边界绝不能让 panic 跨过去。
fn catch<T: Default>(f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => T::default(),
    }
}

unsafe fn session_mut<'a>(p: *mut Session) -> Option<&'a mut Session> {
    if p.is_null() {
        None
    } else {
        Some(&mut *p)
    }
}

#[no_mangle]
pub extern "C" fn just_screenshot_version() -> *const c_char {
    static VERSION: &[u8] = b"1.0.0\0";
    VERSION.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_new(width: u32, height: u32) -> *mut Session {
    std::panic::catch_unwind(|| Box::into_raw(Box::new(Session::new(Frame::new(width, height)))))
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_free(s: *mut Session) {
    catch(|| unsafe {
        if !s.is_null() {
            drop(Box::from_raw(s));
        }
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_push_frame(
    s: *mut Session,
    data: *const u8,
    len: usize,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if data.is_null() {
            return -1;
        }
        let slice = std::slice::from_raw_parts(data, len);
        match Frame::from_rgba(session.frame.width, session.frame.height, slice.to_vec()) {
            Ok(f) => {
                session.frame = f;
                0
            }
            Err(_) => -1,
        }
    })
}

// ---------------------------------------------------------------------------
// 工具与样式
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn just_screenshot_session_set_tool(s: *mut Session, code: c_int) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        match Tool::from_code(code) {
            Some(t) => {
                session.set_tool(t);
                0
            }
            None => -1,
        }
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_set_style(
    s: *mut Session,
    style: JustScreenshotStyle,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.style.color = Rgba::new(style.r, style.g, style.b, style.a);
        session.style.width = style.width.max(1);
        session.style.font_size = style.font_size.max(6);
        0
    })
}

/// 一次设置全部笔刷参数（避免多次 FFI 调用）。
#[no_mangle]
pub extern "C" fn just_screenshot_session_set_brush(
    s: *mut Session,
    width: u32,
    highlight_alpha: u8,
    blur_radius: u32,
    number_radius: u32,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.style.width = width.clamp(1, 64);
        session.style.highlight_alpha = highlight_alpha;
        session.style.blur_radius = blur_radius.max(2);
        session.style.number_radius = number_radius.clamp(8, 64);
        0
    })
}

/// 0=Classic, 1=Double, 2=Plain
#[no_mangle]
pub extern "C" fn just_screenshot_session_set_arrow_style(s: *mut Session, code: c_int) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.style.arrow_style = match code {
            1 => ArrowStyle::Double,
            2 => ArrowStyle::Plain,
            _ => ArrowStyle::Classic,
        };
        0
    })
}

/// 0=细, 1=中, 2=粗（对齐 QQ 截图三级强度）
#[no_mangle]
pub extern "C" fn just_screenshot_session_set_mosaic_level(s: *mut Session, level: c_int) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.set_mosaic_level(MosaicLevel::from_index(level.max(0) as usize));
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_set_mosaic(
    s: *mut Session,
    block: u32,
    brush: u32,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.grid = just_screenshot_core::MosaicGrid::new(block, brush);
        session.style.mosaic_block = session.grid.block;
        0
    })
}

// ---------------------------------------------------------------------------
// 交互
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn just_screenshot_session_pointer(
    s: *mut Session,
    x: i32,
    y: i32,
    pressed: c_int,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if pressed != 0 {
            session.on_press(Point::new(x, y), None);
        } else {
            session.on_release();
        }
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_move(s: *mut Session, x: i32, y: i32) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.on_move(Point::new(x, y));
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_add_text(
    s: *mut Session,
    x: i32,
    y: i32,
    text: *const c_char,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if text.is_null() {
            return -1;
        }
        let content = CStr::from_ptr(text).to_string_lossy().into_owned();
        session.set_tool(Tool::Text);
        session.on_press(Point::new(x, y), Some(content));
        session.set_tool(Tool::Select);
        0
    })
}

/// 落一个自动递增的序号标注（Flameshot 风格）。
#[no_mangle]
pub extern "C" fn just_screenshot_session_add_number(s: *mut Session, x: i32, y: i32) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.set_tool(Tool::Number);
        session.on_press(Point::new(x, y), None);
        session.set_tool(Tool::Select);
        0
    })
}

/// 双击已有文字标注重新编辑。
#[no_mangle]
pub extern "C" fn just_screenshot_session_edit_text(
    s: *mut Session,
    x: i32,
    y: i32,
    text: *const c_char,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return 0;
        };
        if text.is_null() {
            return 0;
        }
        let content = CStr::from_ptr(text).to_string_lossy();
        i32::from(session.edit_text_at(Point::new(x, y), &content))
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_undo(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return 0;
        };
        i32::from(session.undo())
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_redo(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return 0;
        };
        i32::from(session.redo())
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_clear(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.clear_annotations();
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_cancel(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.cancel();
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_select_all(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.select_all();
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_nudge(s: *mut Session, dx: i32, dy: i32) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.nudge(dx, dy);
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_adjust_brush(s: *mut Session, delta: i32) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.adjust_brush(delta);
        0
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_selection(
    s: *mut Session,
    out: *mut JustScreenshotRect,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if out.is_null() {
            return -1;
        }
        *out = session.selection.rect.into();
        if session.selection.rect.is_empty() {
            -1
        } else {
            0
        }
    })
}

/// 取光标处颜色的 `#RRGGBB`，写入宿主提供的 buffer（含结尾 NUL）。
#[no_mangle]
pub extern "C" fn just_screenshot_session_color_at(
    s: *mut Session,
    x: i32,
    y: i32,
    out: *mut c_char,
    cap: usize,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if out.is_null() || cap == 0 {
            return -1;
        }
        let hex = session.color_hex_at(Point::new(x, y));
        let bytes = hex.as_bytes();
        let n = bytes.len().min(cap - 1);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, n);
        *out.add(n) = 0;
        0
    })
}

/// 窗口自动校准：传入宿主枚举到的窗口矩形，按光标位置吸附到最小窗口。
#[no_mangle]
pub extern "C" fn just_screenshot_session_snap_window(
    s: *mut Session,
    windows: *const JustScreenshotRect,
    count: usize,
    cursor_x: i32,
    cursor_y: i32,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if windows.is_null() || count == 0 {
            return -1;
        }
        let rects: Vec<Rect> = std::slice::from_raw_parts(windows, count)
            .iter()
            .map(|r| Rect::from(*r))
            .collect();
        i32::from(!session.snap_window(&rects, Point::new(cursor_x, cursor_y)))
    })
}

/// 滚轮切换窗口元素层级：delta>0 向外扩一层。
#[no_mangle]
pub extern "C" fn just_screenshot_session_switch_window_level(
    s: *mut Session,
    windows: *const JustScreenshotRect,
    count: usize,
    cursor_x: i32,
    cursor_y: i32,
    delta: c_int,
) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        if windows.is_null() || count == 0 {
            return -1;
        }
        let rects: Vec<Rect> = std::slice::from_raw_parts(windows, count)
            .iter()
            .map(|r| Rect::from(*r))
            .collect();
        i32::from(!session.switch_window_level(&rects, Point::new(cursor_x, cursor_y), delta))
    })
}

// ---------------------------------------------------------------------------
// 输出
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn just_screenshot_session_render(s: *mut Session) -> JustScreenshotBuffer {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return JustScreenshotBuffer::default();
        };
        match session.render_result(&NoopTextRasterizer) {
            Ok(frame) => {
                let (width, height) = (frame.width, frame.height);
                let mut boxed = frame.data.into_boxed_slice();
                let data = boxed.as_mut_ptr();
                let len = boxed.len();
                std::mem::forget(boxed);
                JustScreenshotBuffer {
                    data,
                    len,
                    width,
                    height,
                }
            }
            Err(_) => JustScreenshotBuffer::default(),
        }
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_buffer_free(buf: JustScreenshotBuffer) {
    catch(|| unsafe {
        if !buf.data.is_null() && buf.len > 0 {
            drop(Vec::from_raw_parts(buf.data, buf.len, buf.len));
        }
    })
}

#[no_mangle]
pub extern "C" fn just_screenshot_session_shape_count(s: *mut Session) -> c_int {
    catch(|| unsafe {
        let Some(session) = session_mut(s) else {
            return -1;
        };
        session.layer.len() as c_int
    })
}

/// 能力探测常量（无会话版本）。
#[no_mangle]
pub extern "C" fn just_screenshot_shape_count() -> c_int {
    12
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn full_ffi_roundtrip() {
        let s = just_screenshot_session_new(64, 64);
        assert!(!s.is_null());
        let pixels = vec![255u8; 64 * 64 * 4];
        assert_eq!(
            just_screenshot_session_push_frame(s, pixels.as_ptr(), pixels.len()),
            0
        );
        assert_eq!(just_screenshot_session_pointer(s, 5, 5, 1), 0);
        assert_eq!(just_screenshot_session_move(s, 40, 40), 0);
        assert_eq!(just_screenshot_session_pointer(s, 40, 40, 0), 0);
        let mut r = JustScreenshotRect::default();
        assert_eq!(just_screenshot_session_selection(s, &mut r), 0);
        assert_eq!(
            r,
            JustScreenshotRect {
                x: 5,
                y: 5,
                width: 35,
                height: 35
            }
        );

        assert_eq!(
            just_screenshot_session_set_tool(s, Tool::Rectangle.code()),
            0
        );
        assert_eq!(just_screenshot_session_pointer(s, 10, 10, 1), 0);
        assert_eq!(just_screenshot_session_move(s, 30, 25), 0);
        assert_eq!(just_screenshot_session_pointer(s, 30, 25, 0), 0);
        assert_eq!(just_screenshot_session_shape_count(s), 1);
        assert_eq!(just_screenshot_session_undo(s), 1);
        assert_eq!(just_screenshot_session_redo(s), 1);

        let buf = just_screenshot_session_render(s);
        assert_eq!((buf.width, buf.height, buf.len), (35, 35, 35 * 35 * 4));
        assert!(!buf.data.is_null());
        just_screenshot_buffer_free(buf);
        assert!(!just_screenshot_version().is_null());
        just_screenshot_session_free(s);
    }

    #[test]
    fn new_v02_apis() {
        unsafe {
            let s = just_screenshot_session_new(200, 200);
            let pixels = vec![0u8; 200 * 200 * 4];
            just_screenshot_session_push_frame(s, pixels.as_ptr(), pixels.len());
            let w = [
                JustScreenshotRect {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 200,
                },
                JustScreenshotRect {
                    x: 10,
                    y: 10,
                    width: 50,
                    height: 50,
                },
            ];
            assert_eq!(
                just_screenshot_session_snap_window(s, w.as_ptr(), 2, 20, 20),
                0
            );
            let mut r = JustScreenshotRect::default();
            just_screenshot_session_selection(s, &mut r);
            assert_eq!(r, w[1]);
            assert_eq!(
                just_screenshot_session_switch_window_level(s, w.as_ptr(), 2, 20, 20, 1),
                0
            );
            just_screenshot_session_selection(s, &mut r);
            assert_eq!(r, w[0]);

            assert_eq!(just_screenshot_session_set_mosaic_level(s, 2), 0);
            assert_eq!(just_screenshot_session_set_arrow_style(s, 1), 0);
            assert_eq!(just_screenshot_session_set_brush(s, 6, 96, 12, 14), 0);
            assert_eq!(just_screenshot_session_add_number(s, 30, 30), 0);
            assert_eq!(just_screenshot_session_add_number(s, 60, 30), 0);
            assert_eq!(just_screenshot_session_shape_count(s), 2);

            let txt = CString::new("hello").unwrap();
            assert_eq!(just_screenshot_session_add_text(s, 80, 80, txt.as_ptr()), 0);
            let edited = CString::new("world").unwrap();
            assert_eq!(
                just_screenshot_session_edit_text(s, 84, 84, edited.as_ptr()),
                1
            );

            let mut hex = [0i8; 16];
            assert_eq!(
                just_screenshot_session_color_at(s, 1, 1, hex.as_mut_ptr(), 16),
                0
            );
            assert_eq!(CStr::from_ptr(hex.as_ptr()).to_str().unwrap(), "#000000");

            just_screenshot_session_select_all(s);
            just_screenshot_session_nudge(s, 1, 1);
            just_screenshot_session_adjust_brush(s, 3);
            assert_eq!(just_screenshot_shape_count(), 12);
            just_screenshot_session_free(s);
        }
    }
}
