/*
 * just_screenshot.h — JustScreenshot 的 C ABI 头文件 (v1.0.0)
 *
 * 生成物：cargo build -p just-screenshot-ffi --release
 *   Windows : just_screenshot_ffi.dll + just_screenshot_ffi.dll.lib
 *   Linux   : libjust_screenshot_ffi.so
 *   macOS   : libjust_screenshot_ffi.dylib
 *
 * 用法：宿主负责抓屏与鼠标事件转发，Rust 侧负责选区 / 12 种标注 / 马赛克 /
 *       撤销 / 取色 / 最终 RGBA 像素。宿主自行编码 PNG 或把像素贴到自己的 UI 上。
 *
 * 线程安全：单个 JustScreenshotSession 不保证跨线程并发访问；多线程请各自持有会话。
 * 所有权：just_screenshot_session_new/free 配对；just_screenshot_session_render 返回的缓冲必须用
 *         just_screenshot_buffer_free 释放，且只能释放一次。
 *
 * 协议：Apache-2.0。见随附的 NOTICE 文件。
 */

#ifndef JUST_SCREENSHOT_H
#define JUST_SCREENSHOT_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define JUST_SCREENSHOT_OK 0
#define JUST_SCREENSHOT_ERR -1

/* 工具码（与 just_screenshot_core::Tool::code() 一致） */
#define JUST_SCREENSHOT_TOOL_SELECT     0
#define JUST_SCREENSHOT_TOOL_RECTANGLE  1
#define JUST_SCREENSHOT_TOOL_ELLIPSE    2
#define JUST_SCREENSHOT_TOOL_ARROW      3
#define JUST_SCREENSHOT_TOOL_FREEHAND   4
#define JUST_SCREENSHOT_TOOL_MOSAIC     5
#define JUST_SCREENSHOT_TOOL_TEXT       6
#define JUST_SCREENSHOT_TOOL_ERASER     7
#define JUST_SCREENSHOT_TOOL_LINE       8
#define JUST_SCREENSHOT_TOOL_NUMBER     9
#define JUST_SCREENSHOT_TOOL_HIGHLIGHT 10
#define JUST_SCREENSHOT_TOOL_BLUR      11
#define JUST_SCREENSHOT_TOOL_COUNT     12

/* 箭头样式 */
#define JUST_SCREENSHOT_ARROW_CLASSIC 0
#define JUST_SCREENSHOT_ARROW_DOUBLE  1
#define JUST_SCREENSHOT_ARROW_PLAIN   2

/* 马赛克三级强度 */
#define JUST_SCREENSHOT_MOSAIC_FINE   0
#define JUST_SCREENSHOT_MOSAIC_MEDIUM 1
#define JUST_SCREENSHOT_MOSAIC_COARSE 2

typedef struct JustScreenshotRect {
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t height;
} JustScreenshotRect;

typedef struct JustScreenshotStyle {
    uint8_t r;
    uint8_t g;
    uint8_t b;
    uint8_t a;
    uint32_t width;
    uint32_t font_size;
} JustScreenshotStyle;

typedef struct JustScreenshotBuffer {
    uint8_t *data;   /* RGBA8，行优先；无数据时为 NULL */
    size_t   len;    /* 恒等于 width * height * 4 */
    uint32_t width;
    uint32_t height;
} JustScreenshotBuffer;

typedef struct JustScreenshotSession JustScreenshotSession;

const char *just_screenshot_version(void);
int         just_screenshot_shape_count(void);   /* 能力探测：返回 JUST_SCREENSHOT_TOOL_COUNT */

JustScreenshotSession *just_screenshot_session_new(uint32_t width, uint32_t height);
void        just_screenshot_session_free(JustScreenshotSession *session);
int         just_screenshot_session_push_frame(JustScreenshotSession *session, const uint8_t *data, size_t len);

/* ---- 工具与样式 ---- */
int just_screenshot_session_set_tool(JustScreenshotSession *session, int tool_code);
int just_screenshot_session_set_style(JustScreenshotSession *session, JustScreenshotStyle style);
int just_screenshot_session_set_brush(JustScreenshotSession *session, uint32_t width, uint8_t highlight_alpha,
                          uint32_t blur_radius, uint32_t number_radius);
int just_screenshot_session_set_arrow_style(JustScreenshotSession *session, int arrow_style);
int just_screenshot_session_set_mosaic_level(JustScreenshotSession *session, int level);
int just_screenshot_session_set_mosaic(JustScreenshotSession *session, uint32_t block, uint32_t brush);

/* ---- 交互（坐标均为画布物理像素） ---- */
int just_screenshot_session_pointer(JustScreenshotSession *session, int32_t x, int32_t y, int pressed);
int just_screenshot_session_move(JustScreenshotSession *session, int32_t x, int32_t y);
int just_screenshot_session_add_text(JustScreenshotSession *session, int32_t x, int32_t y, const char *text);
int just_screenshot_session_add_number(JustScreenshotSession *session, int32_t x, int32_t y);
int just_screenshot_session_edit_text(JustScreenshotSession *session, int32_t x, int32_t y, const char *text);
int just_screenshot_session_undo(JustScreenshotSession *session);
int just_screenshot_session_redo(JustScreenshotSession *session);
int just_screenshot_session_clear(JustScreenshotSession *session);
int just_screenshot_session_cancel(JustScreenshotSession *session);
int just_screenshot_session_select_all(JustScreenshotSession *session);
int just_screenshot_session_nudge(JustScreenshotSession *session, int32_t dx, int32_t dy);
int just_screenshot_session_adjust_brush(JustScreenshotSession *session, int32_t delta);
int just_screenshot_session_selection(JustScreenshotSession *session, JustScreenshotRect *out);

/* 取光标处颜色的 "#RRGGBB"，写入 out（含结尾 NUL）。成功返回 0。 */
int just_screenshot_session_color_at(JustScreenshotSession *session, int32_t x, int32_t y, char *out, size_t cap);

/* 窗口自动校准 / 滚轮切层级：返回 0 表示成功 */
int just_screenshot_session_snap_window(JustScreenshotSession *session, const JustScreenshotRect *windows, size_t count,
                            int32_t cursor_x, int32_t cursor_y);
int just_screenshot_session_switch_window_level(JustScreenshotSession *session, const JustScreenshotRect *windows, size_t count,
                                    int32_t cursor_x, int32_t cursor_y, int delta);

/* ---- 输出 ---- */
JustScreenshotBuffer just_screenshot_session_render(JustScreenshotSession *session);
void      just_screenshot_buffer_free(JustScreenshotBuffer buffer);
int       just_screenshot_session_shape_count(JustScreenshotSession *session);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* JUST_SCREENSHOT_H */

/*
 * 最小示例（伪代码）
 *
 *   JustScreenshotSession *s = just_screenshot_session_new(w, h);
 *   just_screenshot_session_push_frame(s, rgba_pixels, w * h * 4);
 *
 *   just_screenshot_session_pointer(s, 100, 100, 1);
 *   just_screenshot_session_move(s, 500, 400);
 *   just_screenshot_session_pointer(s, 500, 400, 0);
 *
 *   just_screenshot_session_set_tool(s, JUST_SCREENSHOT_TOOL_MOSAIC);
 *   just_screenshot_session_set_mosaic_level(s, JUST_SCREENSHOT_MOSAIC_COARSE);
 *   just_screenshot_session_pointer(s, 200, 200, 1);
 *   just_screenshot_session_move(s, 320, 200);
 *   just_screenshot_session_pointer(s, 320, 200, 0);
 *
 *   just_screenshot_session_add_number(s, 260, 180);   // 自动递增序号
 *   char hex[16];
 *   just_screenshot_session_color_at(s, 40, 40, hex, sizeof(hex));
 *
 *   JustScreenshotBuffer buf = just_screenshot_session_render(s);
 *   write_png("shot.png", buf.data, buf.width, buf.height);
 *   just_screenshot_buffer_free(buf);
 *   just_screenshot_session_free(s);
 */
