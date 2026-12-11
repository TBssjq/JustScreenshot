# 架构设计说明

本文说明 JustScreenshot 的**分层结构**、**关键设计取舍**、以及**尚未完成的部分**。

## 1. 模块结构

项目按「零依赖内核 / C ABI / 桌面应用」三层组织，核心与 GUI 严格分层：

| 模块 | 职责 |
|---|---|
| `just-screenshot-core/src/lib.rs` | `Session`：一次截图会话的编辑态聚合（帧、选区、图层、历史、工具、样式） |
| `just-screenshot-app/src/capture.rs` + `display.rs` | 全屏抓取与多屏拼接；`grab_virtual_desktop()` 建立统一物理画布，混合 DPI 逐屏重采样 |
| `just-screenshot-core/src/amplifier.rs` + `app.rs::draw_amplifier` | 放大取色器：纯函数 `sample()` 采样 + 宿主绘制面板，含 RGB / HEX / 尺寸 / 坐标 HUD |
| `just-screenshot-core/src/annotation.rs` + `render.rs` | 12 种标注的 `Shape` 模型与统一渲染管线，预览 / 剪贴板 / 导出共用同一套代码 |
| `just-screenshot-core/src/window_pick.rs` | 窗口自动校准：按面积升序取最内层元素，支持滚轮切换层级 |
| `just-screenshot-app/src/main.rs` + `app.rs` | 全屏覆盖层：置顶 / 无边框 / 透明 / 最大化，选区状态机与交互分发 |
| `just-screenshot-app/src/hotkey.rs` | 全局热键，一份代码覆盖 Win / macOS / Linux，3 条可配置、逐条降级 |
| `just-screenshot-app/src/config.rs` + `ui.rs` | TOML 配置持久化；`Theme` + 27 个纯矢量 `Icon` + 中英字符串表 |
| `just-screenshot-app/src/tray.rs` + `ipc.rs` + `pin.rs` | 托盘菜单、单实例 IPC、贴图窗口（多实例、拖动、缩放、鼠标穿透） |
| `just-screenshot-ffi` + `include/just_screenshot.h` | C ABI（`just_screenshot_*`），`cdylib` + `rlib`，宿主不受 C++ ABI 约束 |

## 2. 数据流

```
  xcap::Monitor::capture_image()          多屏，各自物理尺寸 / scale
        │  ScreenLayout 统一画布 + 逐屏 resample_nearest（混合 DPI 无透明缝）
        ▼
  Frame { width, height, data: RGBA8 }    ← core 唯一的「图片」类型
        │
        ├── ScreenLayout                  逻辑点 ⇄ 物理像素（唯一转换边界）
        ├── AmplifierView                122×90 / 30×22 / 青色准星 / RGB+HEX
        ▼
  Selection (状态机)                      Idle → Dragging → Selected → Moving/Resizing
        │  Rect（物理、半开、可负）；单击吸附窗口；方向键 nudge
        ▼
  AnnotationLayer { shapes: Vec<Shape> }  12 种工具，坐标一律「选区局部」
        │  History<Vec<Shape>>（commit before / undo / redo）
        ▼
  render(base, selection.rect, shapes, &dyn TextRasterizer) -> Frame
        │
        ├── egui TextureHandle   → 选区内实时预览（同一管线）
        ├── image               → PNG / JPG 导出
        ├── arboard             → 剪贴板 / 颜色 HEX
        └── PinWindow 视口      → 贴图（同一份 RGBA）
```

**预览、导出、剪贴板、贴图共用同一个 `render()`**，这是「所见即所得」的唯一保障。

## 3. 关键设计决策

1. **core 零外部依赖**：抓屏、字体、剪贴板、热键、托盘、窗口枚举都由宿主注入；字体通过 `TextRasterizer` trait 注入，缺字体退化成占位框而不是编译失败。
2. **坐标约定写死**：core 内 `Point`/`Rect` 一律物理像素 + 虚拟桌面坐标（可含负），`Rect` 为半开区间 `[min,max)`；UI 侧一律逻辑点，只在 `ScreenLayout` 边界转换。
3. **混合 DPI**：以主屏 scale 建**统一画布**，每屏抓到的像素先 `resample_nearest` 到目标尺寸再 `blit`，逐屏仍保留自己的 scale 供取色 / DPI 提示；`needs_resampling()` 可观测。这样不同 scale 的屏拼接后不留透明缝。
4. **Shape 存选区局部坐标**：移动选区不改任何标注；缩放选区时刻意不缩放标注（避免文字变形）。
5. **马赛克存格子不存像素**：渲染时才回**原图**取格平均色，避免二次打码污染；`cells_for_stroke()` 半块步长插值，快拖不留虚线；`MosaicLevel` 三级强度（6/12/20）。
6. **History 存 `Vec<Shape>` 快照而非整图**：内存 O(步数 × 标注数)；一次完整拖拽只 commit 一次；文字双击编辑也走一次 checkpoint。
7. **FFI 边界不漏 panic**：所有 `extern "C"` 入口包 `catch_unwind`；RGBA 缓冲 `just_screenshot_buffer_free()` 显式释放；颜色 HEX 写入宿主 buffer。
8. **常驻托盘**：截图完成后主视口 `Visible(false)` 而非退出，低频 `request_repaint_after(150ms)` 继续轮询热键 / 托盘 / IPC，贴图与设置视口保持可见。
9. **UI 参数可追溯**：微信 4.x 取样值（`#00C375` / `#FA5151` / `#FAFAFA` / 圆角 10 / 48px / 48% 遮罩 / 9×9 控制点）集中放在 `ui.rs::Theme`，不散落在绘制代码里。
10. **图标零资源**：27 个图标全部用 `Painter` 几何绘制（24×24 设计网格），不引入图片文件、字体图标或图标字体许可问题。

## 4. 已知限制与后续方案

| 限制 | 影响 | 方案 |
|---|---|---|
| Linux Wayland 全局热键 | `global-hotkey` 只支持 X11 | 走桌面环境 Shortcuts / Portal，或托盘菜单降级 |
| Linux Wayland 抓屏与窗口枚举 | Portal 授权框；窗口捕获受限 | 目标桌面环境实测后端优先级；失败显式报错 |
| macOS 屏幕录制权限 | 首次抓屏被拒 | 启动时检测错误并引导到隐私设置 |
| 混合 DPI 副屏轻微缩放 | 非主屏按统一 scale 重采样，有亚像素偏差 | 计划中：逐屏独立纹理 + 逐屏 UV 映射 |
| 系统字体缺失 | 文字显示占位框、序号显示白点 | 可配置字体路径或引入 `font-kit` |
| 文字输入焦点 | `egui::Area` 内输入框与 Esc / Enter 优先级已显式处理，尚未做模态隔离 | 计划中 改模态浮层 |
| 擦除语义 | 矢量按「整笔」删、马赛克按「格」删 | 主流行为；如需像素级擦除需独立遮罩层 |
| 选区缩放后标注 | 保持原始局部坐标，不随选区缩放 | 有意为之；可提供开关 |
| OCR / 长截图 / 录屏 | 未实现 | 计划中 |

**版本敏感 API**（已按 crates.io / docs.rs 实际签名核对，并由 `cargo generate-lockfile` 锁定依赖；本地编译若报错再看这里）：

- `xcap = "=0.9.10"`：`Monitor::{x,y,scale_factor,capture_image}` 与 `Window::{x,y,width,height,title,is_minimized}` **全部返回 `XCapResult<T>`**；`capture_image()` 返回 `image::RgbaImage`。因此锁定版本，不再做裸值/Result 双兼容。
- `tray-icon 0.25`：**没有 `menu` feature**（features 为 `default = ["muda-libxdo","libappindicator"]` 与 `ksni` / `muda-*` 系列），`muda = "0.20"` 是必需依赖，`tray_icon::menu` 始终可用；`TrayIconBuilder::with_menu(self, menu: Box<dyn ContextMenu>)`；`MenuId` 是 `pub struct MenuId(pub String)`，故 `event.id.0` 可直接取字符串。
- `egui 0.35`：`CornerRadius::same(u8)`（旧版为 `Rounding`）、`TextureOptions::LINEAR/NEAREST`、`Modifiers::command`、`Key` 枚举、`ViewportCommand::Visible(bool)`、`ViewportBuilder::with_mouse_passthrough`、`ComboBox::from_id_salt`、`show_viewport_immediate`——均已确认存在。
- `global-hotkey 0.10`：`HotKey: FromStr + Copy`、`HotKey::id() -> u32`、`GlobalHotKeyEvent::receiver()`、`HotKeyState::Pressed`。
- `ab_glyph`：`GlyphId::with_scale_and_position` 与 `Font::outline_glyph`。

## 5. 路线图

| 项 | 状态 |
|---|---|
| 窗口级捕获、长截图 | 未实现 |
| OCR 文字识别 | 未实现 |
| 发布包签名、逐屏独立纹理 + 逐屏 UV 映射 | 未实现 |
| 文字输入模态隔离 | 未实现 |

## 6. 验证清单

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test                                   # core + ffi（71 个测试）
cargo run -p just-screenshot-core --example editing      # 无显示器也能跑
cargo build -p just-screenshot-ffi --release             # cdylib
cargo run -p just-screenshot-app --release               # 需要桌面会话
cargo doc -p just-screenshot-core --no-deps --open       # rustdoc，替代原 Doxyfile
```

> **诚实说明**：生成环境既没有 Rust 工具链，也没有显示服务器，镜像站对工具链下载返回 403，因此 **`just-screenshot-app` 未在沙盒内实际编译**。已完成的是：括号配对栈扫描、模块/导出一致性检查、71 个单元测试的静态审查、引用标记清理（26 个文件、约 6800 行，检查结果为 `none`）。GUI 层是完整源码，需在本地按上面清单做一次构建核对。

## 参考来源

- 视觉/交互：[Flameshot 功能](https://www.flameshot.com.cn/features.html)、[Snipaste 完全指南](https://leafcxy.github.io/posts/2026/09/snipaste-guide)、[截图工具横评](https://appwk.cn/tips/windows-screenshot-tool-comparison)、[Flameshot 15.0 更新说明](https://jikefan.com/zh/app/flameshot/15)
- 技术文档：[crates.io/xcap](https://crates.io/crates/xcap)、[docs.rs/global-hotkey](https://docs.rs/global-hotkey)、[crates.io/eframe](https://crates.io/crates/eframe)、[docs.rs/arboard](https://docs.rs/arboard)、[egui viewport.rs](https://github.com/emilk/egui/blob/master/crates/egui/src/viewport.rs)、[egui CornerRadius](https://docs.rs/egui/latest/egui/struct.CornerRadius.html)
- 马赛克算法参考：[Qt 画笔实现马赛克](https://nmgwddj.github.io/2018/09/07/2018/2018-09-07_144018-2458)、[格子去重实现](https://ningto.com/blog/2021/20210210032823)
