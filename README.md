<p align="center"><img src="assets/icon.png" width="128" alt="RustKanKan 图标"></p>

# RustKanKan

用 Rust 编写的看图软件：轻快、本地运行、无广告、不上传图片。

![浅色界面](docs/light.png)

![深色界面](docs/dark.png)

## 下载

安装版装好后，右键图片 →“打开方式”里就有 RustKanKan。免安装版要先到“选项 → 支持格式”点一次“应用”。

到 [Releases](https://github.com/nwnuyhs/rustkankan/releases/latest) 下载：

| 系统 | 文件 | 说明 |
|---|---|---|
| Windows 10 / 11（64 位） | `…-windows-x64-setup.exe` | 安装包，推荐 |
| Windows 10 / 11（64 位） | `…-windows-x64-portable.zip` | 免安装，解压即用 |
| macOS 11 及以上 | `…-macos-universal.dmg` | Intel 和 Apple 芯片通用，试用版 |
| Linux（64 位） | `…_amd64.deb` 或 `…-linux-x64.tar.gz` | 试用版 |

- **Windows**：程序没有购买数字签名，首次运行可能提示“Windows 已保护你的电脑”，点“更多信息”→“仍要运行”。
- **macOS**：没有苹果开发者签名。首次打开被拦下后，到“系统设置 → 隐私与安全性”底部点“仍要打开”。
- macOS 和 Linux 版由自动流程编译，还没有在真机上试用，欢迎反馈。

## 功能

- 打开一张图片，自动列出同文件夹的其他图片；键盘、滚轮、悬浮箭头和缩略图条都能翻页
- 缩放、拖动、适应窗口、实际尺寸、全屏、窗口置顶
- GIF 和 WebP 动图播放
- 左右旋转，可另存、覆盖或不保存，保留拍摄参数
- 图片信息：尺寸、大小、相机、光圈、快门、ISO 等
- 复制图片，分享到微信、QQ、Facebook、X
- 移到回收站，删除前可确认
- 浅色和深色界面，看图背景颜色可选
- 仅 Windows：打印（带预览和版式选择）、系统托盘、开机启动、设为默认看图程序

支持的格式：JPG、PNG、GIF、BMP、WebP、TIFF、ICO、TGA、PNM、QOI。暂不支持 PSD、HEIC 和相机 RAW。

## 常用快捷键

| 操作 | 按键 |
|---|---|
| 上一张 / 下一张 | ← / → |
| 第一张 / 最后一张 | Home / End |
| 打开图片 | Ctrl+O |
| 复制 / 打印 | Ctrl+C / Ctrl+P |
| 全屏 | F11 |
| 选项 | Alt+O |

## 自己编译

需要 Rust 1.92 或更新版本；Windows 上还需要 Visual Studio 2022 生成工具（双击 `scripts\setup-env.cmd` 可自动检查并安装）。

```
cargo run --release -- 图片路径
```

## 反馈

请到 [Issues](https://github.com/nwnuyhs/rustkankan/issues) 或 [大佬AI论坛](https://www.dalao.cc/) 留言。

## 说明

代码、界面和文案均为原创，图标由 AI 辅助设计。微信、QQ、Facebook、X 等名称归各自所有者所有，仅用于说明分享去处。

由大佬AI论坛开发，以 [MIT](LICENSE) 许可开源。
