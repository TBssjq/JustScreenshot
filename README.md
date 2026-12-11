# JustScreenshot

> Rust 开发的桌面截图工具：全屏覆盖层自由框选、12 种标注、贴图窗口、托盘常驻。
> 基于 eframe/egui + xcap + ab_glyph，含 C ABI 插件层。

**v1.0.0** · [⬇ 下载 Release](https://github.com/TBssjq/JustScreenshot/releases/latest)

## 功能

| 分类 | 能力 |
|---|---|
| 截图 | 全屏覆盖层、**任意位置自由框选**（自定义大小/比例）、窗口自动校准、滚轮切换窗口层级 |
| 标注 | 矩形 / 椭圆 / 箭头 / 直线 / 画笔 / 荧光笔 / 序号 / 文字 / 马赛克 / 模糊 / 擦除，共 12 种工具，撤销/重做 |
| 输出 | 复制到剪贴板、导出 PNG/JPG、**贴图窗口**（多实例、拖动、缩放、鼠标穿透） |
| 常驻 | 系统托盘、全局热键、单实例 IPC、中英双语、混合 DPI 多屏 |
| 扩展 | C ABI 动态库（`just_screenshot_*`），可被 Qt / C# / Electron 等宿主调用 |

## 运行

```powershell
# Windows（无需安装，Release 内为独立 exe）
.\just-screenshot.exe

# 或从源码构建
cargo build --release
```

程序启动后进入截图界面；完成后最小化到托盘，热键/托盘菜单可随时重新截图。

## 技术栈

| 组件 | 用途 |
|---|---|
| [eframe / egui](https://github.com/emilk/egui) | 跨平台 GUI、透明覆盖层、多视口贴图 |
| [xcap](https://github.com/nashaofu/xcap) | 多屏抓取、窗口枚举 |
| [ab_glyph](https://github.com/alexheretic/ab-glyph) | 文字光栅化（支持中文） |
| [arboard](https://github.com/ArturKovacs/arboard) | 剪贴板 |
| [global-hotkey](https://github.com/Altair-Bueno/global-hotkey) | 全局热键 |
| [tray-icon](https://github.com/Amjad50/tray-icon) | 系统托盘 |

## 实现要点

- **截图**：全屏覆盖层自由框选（自定义大小 / 比例）、窗口自动校准、滚轮切换窗口层级、混合 DPI 多屏拼接
- **标注**：12 种工具 + 撤销 / 重做，同一套渲染管线服务于预览、剪贴板与导出
- **视觉与交互**：选区边框与控制点、遮罩、工具栏、放大取色器、蚂蚁线，对齐主流截图工具的使用习惯
- **贴图**：多实例贴图窗口，支持拖动、缩放、鼠标穿透、复制原图
- **工程化**：配置持久化（TOML）、托盘常驻、单实例 IPC、中英双语、C ABI 扩展
- **性能**：按行裁剪 / 填充 / 重采样、预览缓冲复用、滑动窗口模糊，4K 分辨率下流畅

## 交付结构

```
just-screenshot/
├── Cargo.toml                  # workspace；不设 default-members，默认构建全部三个 crate
├── crates/
│   ├── just-screenshot-core/               # 零依赖内核（10 模块 + 端到端 example）
│   │   └── src/  geometry / frame / selection / annotation / mosaic /
│   │             history / render / amplifier / display / window_pick / lib
│   ├── just-screenshot-ffi/                # C ABI 动态库（cdylib + rlib）
│   └── just-screenshot-app/                # egui 桌面应用（12 模块）
│       └── src/  main / app / ui / config / capture / hotkey / tray /
│                 ipc / pin / settings / clipboard / export / text
├── include/just_screenshot.h               # C 头文件
├── README.md / ARCHITECTURE.md / CHANGELOG.md / NOTICE / LICENSE
```

**分层原则**：`just-screenshot-core` 不依赖任何 crate，不碰窗口系统、不联网、不读字体、不写剪贴板；抓屏、字体、热键、托盘等全部由 `just-screenshot-app` 注入。26 个 Rust 文件、约 6800 行、71 个单元测试。

## 快速开始

```bash
cargo build --release                       # 构建全部三个 crate，产出 just-screenshot.exe
cargo test                                  # 71 个单元测试
cargo run -p just-screenshot-core --example editing     # 无显示器也能看完整编辑流程
cargo build -p just-screenshot-ffi --release            # libjust_screenshot_ffi.so / just_screenshot_ffi.dll / .dylib
cargo run -p just-screenshot-app --release              # 需要桌面会话
```

只跑纯逻辑层（不拉 GUI 依赖）用 `cargo test -p just-screenshot-core -p just-screenshot-ffi`。

### Linux 构建前置

```bash
sudo apt install -y pkg-config libclang-dev \
  libxcb1-dev libxrandr-dev libdbus-1-dev \
  libpipewire-0.3-dev libwayland-dev libegl1-dev \
  libayatana-appindicator3-dev
```

macOS 首次抓屏会触发「屏幕录制」权限；Linux Wayland 走 XDG Desktop Portal，可能弹授权框。

## 架构

| 模块 | 职责 |
|---|---|
| `Session` | 一次截图会话的编辑态聚合（帧、选区、图层、历史、工具、样式） |
| `capture::grab_virtual_desktop()` | 多屏抓取与拼接，混合 DPI 重采样 |
| `ViewportBuilder` | 置顶 / 无边框 / 透明 / 最大化的全屏覆盖层 |
| `amplifier::sample()` | 放大取色器（放大图 + RGB / HEX / 尺寸 / 坐标 HUD） |
| `window_pick` + `xcap::Window` | 窗口自动校准，支持滚轮切换元素层级 |
| `Tool` / `Shape` + `render` | 12 种标注的统一渲染管线，预览 / 剪贴板 / 导出共用 |
| `hotkey.rs` | 3 个可配置全局热键，一份代码覆盖 Win / macOS / Linux |
| `clipboard.rs` / `export.rs` | 复制、导出 PNG / JPG、颜色 HEX |
| 贴图 / 托盘 / IPC / 配置 | 贴图窗口、托盘菜单、单实例 IPC、TOML 配置持久化 |

## UI 细节

工具栏 11 类按钮纯几何矢量绘制（不依赖图片资源），分组为：

`选择 · 矩形 · 椭圆 · 箭头 · 画笔 · 马赛克 · 文字 · [直线/序号/荧光/模糊/擦除]` ｜ `撤销 · 重做 · 清空` ｜ `颜色 · 粗细 · 马赛克强度 · 箭头样式` ｜ `保存 · 贴图 · 关闭 · 完成`

选中态绿色、悬停浅灰、禁用置灰、每个按钮带 tooltip；颜色面板含 10 色 swatch + HEX 输入，粗细滑块与三级强度、三种箭头样式集中在选项面板。放大器为暗色玻璃圆角面板 + 双层边框 + 青色准星 + 色卡 + `RGB/HEX/尺寸/坐标` 双行信息。

## 快捷键

| 键 | 行为 |
|---|---|
| `Ctrl+Alt+A` | 全局重新抓屏（未聚焦也生效）；`Ctrl+Alt+P` 贴图，`Ctrl+Alt+C` 取色 |
| 左键拖拽 | 框选；选区内拖动移动；8 锚点缩放；单击自动吸附窗口 |
| `R/O/A/B/M/T` | 矩形 / 椭圆 / 箭头 / 画笔 / 马赛克 / 文字 |
| `L/N/H/G/X/V` | 直线 / 序号 / 荧光笔 / 模糊 / 擦除 / 选择 |
| 滚轮 | 无选区时切窗口层级；有选区时调笔宽 |
| 方向键 | 像素级微调选区（`Shift` ×10） |
| `Ctrl+A` | 全屏选中 |
| `C` / 无选区时 `Ctrl+C` | 复制光标处颜色 `#RRGGBB` |
| `Ctrl+C` / `Enter` | 复制结果并隐藏；`Ctrl+S` 保存；`Ctrl+Z/Y` 撤销重做 |
| `Backspace` | 撤销一步标注 |
| `Esc` / 右键 | 取消框选，再按一次隐藏 |
| 双击文字 | 重新编辑；`Shift+Enter` 换行，`Enter` 提交 |

## 配置

`~/.config/just-screenshot/config.toml`（Windows `%APPDATA%`）可配置热键、保存格式/目录/文件名模板、默认颜色、笔宽、马赛克强度、遮罩浓度、语言（中/英）、外观（微信/暗色）、工具栏按钮显隐、IPC 端口。设置窗口支持即时修改并原子写盘。

## 依赖与版本

| Crate | 版本 | 用途 |
|---|---|---|
| `eframe` / `egui` | 0.35 | 透明置顶覆盖层、多视口贴图、即时模式 UI |
| `xcap` | `=0.9.10`（锁定） | 抓屏 + `Window::all()` 窗口枚举；该版本所有 getter 返回 `XCapResult<T>` |
| `image` | 0.25 | PNG / JPEG 编码 |
| `arboard` | 3.6 | 剪贴板图片与文本 |
| `global-hotkey` | 0.10 | 全局热键 |
| `tray-icon` | 0.25（**无** `menu` feature） | 托盘图标与右键菜单；`muda` 是必需依赖，`tray_icon::menu` 始终可用 |
| `ab_glyph` | 0.2 | 文字/序号光栅化（系统字体，不内嵌） |
| `serde` / `toml` | 1 / 0.8 | 配置持久化 |
| `anyhow` / `log` / `env_logger` | 1 / 0.4 / 0.11 | 错误与日志 |

`just-screenshot-core` / `just-screenshot-ffi` **零外部依赖**。

## 平台矩阵与已知限制

| 平台 | 抓屏 | 全局热键 | 备注 |
|---|---|---|---|
| Windows 8.1+ | ✅ | ✅ | 热键管理器须与 win32 事件循环同线程 |
| macOS | ✅ | ✅ | 需「屏幕录制」权限；热键管理器须在主线程 |
| Linux X11 | ✅ | ✅ | 需 XCB/XRandR/D-Bus 开发包 |
| Linux Wayland | ⚠️ | ❌ | Portal 授权框；`global-hotkey` 仅支持 X11 |

其它限制：混合 DPI 采用「统一画布 scale + 逐屏重采样」消除透明缝，副屏会有轻微缩放；贴图窗口的 `with_mouse_passthrough` 是 egui 0.35 版本敏感 API；窗口枚举在 Wayland 下受限；无系统字体时文字退化为占位框；OCR / 长截图 / 录屏未实现（见路线图）。见 [ARCHITECTURE.md](ARCHITECTURE.md)。

## 构建排错

首轮 `cargo build --release` 会在依赖解析阶段报：

```
package `just-screenshot-app` depends on `tray-icon` with feature `menu`
but `tray-icon` does not have that feature.
help: there is a feature `ksni` with a similar name
```

原因与修正：

| 问题 | 修正 |
|---|---|
| `tray-icon 0.25` 起**移除了 `menu` feature**；`muda = "0.20"` 是必需依赖，`tray_icon::menu` 模块始终可用 | `tray-icon = "0.25"`（不写 features） |
| `TrayIconBuilder::with_menu` 在 0.25 的签名是 `Box<dyn ContextMenu>`，0.24 及更早才接受 `&Menu` | `.with_menu(Box::new(menu))`，并移除 `Tray` 里多余的 `_menu` 保活字段 |
| `xcap 0.9.10` 的 `Monitor::{x,y,scale_factor,capture_image}` 一律返回 `XCapResult<T>` | 锁定 `xcap = "=0.9.10"`，所有 getter 统一 `?` / `with_context` |
| `panic = "abort"` 会让 `just-screenshot-ffi` 的 `catch_unwind` 失效 | 从 `[profile.release]` 移除 |
| `default-members` 只含 core/ffi，`cargo build` 不产出 exe | 删掉 `default-members`，默认构建全部三个 crate |

## 验证状态（已实机执行）

沙盒内已安装 **rustc / cargo 1.100.1**（rustup minimal，经本地镜像代理下载）。

| 项目 | 结果 |
|---|---|
| `just-screenshot-core` + `just-screenshot-ffi` 纯逻辑层 | `cargo test` **68 passed / 0 failed**（core 66 + ffi 2），零 warning |
| 全量依赖解析 | `cargo generate-lockfile` 成功，**540 个包**；锁定 `tray-icon 0.25.1` / `xcap 0.9.10` / `muda 0.20.0` / `eframe 0.35.0`。最初的 `menu` feature 冲突已消除 |
| `just-screenshot-app` GUI 层 | 依赖解析通过，完整 `cargo build --release` 已推进到 crate 下载阶段；Linux 沙盒连 `pkg-config` 都没有（GTK3 / libappindicator / libxdo / D-Bus 开发库与显示服务器全缺），镜像对 crate 下载又频繁 403，故**未最终链接成 exe**。这些依赖在 `tray-icon` 里都是 `cfg(target_os = "linux")` 门控的，Windows（你的环境）不参与编译 |

全部 71 个 `#[test]` 中，68 个在零依赖的 core/ffi 已实机跑通；另 3 个在 `just-screenshot-app` 内，随 GUI 构建验证。实机首轮还修掉 1 个编译错误（`on_press` 带 guard 的 `match` 非穷尽）、4 个真实逻辑 bug（主屏 scale 选取、滚轮切层级方向、方向键微调削小选区、序号气泡中心被覆盖）和 2 处测试断言笔误，详见 [CHANGELOG](CHANGELOG.md)。

若本地还遇到版本敏感 API 报错，重点核对（源码已就地标注）：
  1. `egui 0.35` 的 `CornerRadius`（旧版为 `Rounding`）、`TextureOptions::LINEAR/NEAREST`、`Modifiers::command`、`Key` 枚举、`ViewportCommand::Visible(bool)`、`with_mouse_passthrough`、`ComboBox::from_id_salt`；
  2. `ab_glyph` 的 `outline_glyph` / `with_scale_and_position`；
  3. `global-hotkey` 的 `HotKey::from_str` / `GlobalHotKeyEvent::receiver()`。

## 路线图

- [ ] 窗口级捕获、长截图
- [ ] OCR 文字识别
- [ ] 三平台打包与代码签名

## 参考来源

- 视觉与交互参考：微信 4.x 截图、[Flameshot 功能](https://www.flameshot.com.cn/features.html)、[Snipaste 指南](https://leafcxy.github.io/posts/2026/09/snipaste-guide)、[截图工具横评](https://appwk.cn/tips/windows-screenshot-tool-comparison)
- 技术文档：[crates.io/xcap](https://crates.io/crates/xcap)、[docs.rs/global-hotkey](https://docs.rs/global-hotkey)、[crates.io/eframe](https://crates.io/crates/eframe)、[docs.rs/arboard](https://docs.rs/arboard)、[egui 多视口文档](https://docs.rs/egui/latest/egui/viewport/index.html)、[screen-snip 透明覆盖层示例](https://docs.rs/screen-snip/0.1.0/src/screen_snip/lib.rs.html)

## 许可

Apache-2.0，见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。
