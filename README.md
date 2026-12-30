<img alt="" src="design/assets/mark-128.png" width="68" align="right">

# 框个图 · Higlo Capture

Windows 上的中文截图工具。框出一段资料，标重点、提取文字、遮住号码，再复制到文档里。常用操作在本机完成，免安装，不用注册账号。

**Windows x64 · 0.4.3 预览版**　[使用说明](docs/使用说明.txt)　[来源与许可](docs/来源与许可.md)　[构建与测试](#构建与测试)

![选中一幅山水插画，用文字和箭头标出竹筏的位置](docs/annotation.png)

*示例图由 Windows 原生编辑器在测试画布上绘制。山水底图仅用于演示。*

## 先试一次

下载源码后，请先按[构建步骤](#构建与测试)生成程序。已有 Windows 便携包的用户可以解压后直接运行。

1. 打开 `HigloCapture.exe`。任务栏右侧会出现中间带橙色圆点的取景框图标。
2. 按 **Alt+A**，拖出一块区域，或单击高亮的窗口。选中箭头工具，拖一下标出重点。
3. 按 **Enter** 复制，回到文档按 **Ctrl+V** 粘贴。按 **Esc** 取消。

如果其他程序占了 Alt+A，单击托盘图标也能截图。右键图标，进「设置 → 快捷键」更换按键。首次启动不会自动添加登录启动项。

<details>
<summary>查看设置界面</summary>

<img src="docs/settings.png" alt="常规与启动，包含托盘状态、启动方式和截图快捷键" width="820">

示例在 200% 缩放下绘制。开关展示的是测试时的状态。浅色、深色和跟随系统可在「外观与字体」切换。

</details>

| 想做的事 | 框选后怎么操作 |
| --- | --- |
| 把资料放在旁边看 | **F3** 钉住，拖动换位置，滚轮缩放，双击还原 |
| 把图片里的字贴进文档 | **T** 本机识字，核对文字后点「复制文字」 |
| 分享截图前遮住号码 | **T** →「遮挡敏感行」，返回后检查成图。遗漏处用马赛克里的「完全盖住」 |
| 识别二维码 | **T** →「二维码」，只显示结果，不自动打开链接 |
| 截取多屏内容 | **L** 开始，在选区内向下滚动，保留重叠内容，检查预览后完成 |
| 修改标注、保存原图选区 | **Ctrl+Z** 撤销，**Ctrl+Y** 重做，**Ctrl+S** 保存 PNG、JPEG 或 WebP |

自动识别会漏掉人名、地址、号码等内容。普通马赛克仍可保留部分图像信息，分享前请逐处检查。长截图仅支持向下拼接，上限 3800 万像素。纯色区域、重复表格、动画或滚动太快时可能无法对齐，长图暂不支持继续标注。

## 可选的模型和 MCP

不配置任何模型也能截图、标注、贴图、提取文字和识别二维码。Windows OCR 需要与文字对应的识字语言包。

**翻译和问答**　在「设置 → 识字与 AI」选择服务或自定义地址。可以使用本机 Ollama 或兼容 Chat Completions、Responses、Claude Messages 的视觉服务。点击「测试看图」并确认后只发送程序生成的纯色测试图。正式提问时，请核对对话框中的接收地址、模型、选区大小和问题。确认后发送带标注的选区和问题，云服务可能计费。关闭等待窗口无法撤回已发的请求。

**个人配置**　偏好和模型配置在 `%LOCALAPPDATA%\HigloCapture`。已保存的密钥用当前账户的 Windows DPAPI 加密，同一账户下的其他进程仍可能读取。请勿分享 `vision.json`。更换电脑后请重新配置。

**连接客户端**　在「设置 → MCP 连接」复制带当前程序路径的 JSON 或 TOML。客户端通过标准输入输出启动 `HigloCapture.exe --mcp`，无需预先启动托盘，也不需要监听端口。仅连接可信客户端，客户端可能继续处理或转发返回内容。

| 工具 | 会返回什么 |
| --- | --- |
| `screen_info` | 虚拟桌面像素范围和模型配置状态，不读屏幕图像 |
| `capture_selection` | 手动框选、标注并确认的 PNG |
| `capture_region` | 输入物理像素坐标 x、y、width、height，确认后才截取该区域 |
| `ocr_selection` | 框选后返回本机识别的文字 |
| `qr_selection` | 框选后返回二维码文本 |
| `analyze_selection` | 输入问题 question，手动框选并确认服务后返回回答 |

![MCP 请求区域截图时，默认选中取消](docs/consent.png)

## 构建与测试

在 Windows x64 上安装 Rust 的 MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。需要能读取 UTF-8 的终端。已在 Windows 10 22H2、Rust 1.99.1、Visual Studio 2022 和 200% 缩放的单显示器上验证。

```powershell
cargo build --locked --release
cargo fmt --all --check
cargo clippy --no-deps --locked --all-targets -- -D warnings
cargo test --workspace --locked -- --test-threads=1
```

程序位于 `target\release\HigloCapture.exe`。支持 `--snip`、`--delay`、`--settings`、`--ai-settings` 和 `--mcp`。如需输出测试样图，运行测试前设置 `$env:HIGLO_CAPTURE_FIXTURES = "verification"`。

<details>
<summary>可选的 Windows 窗口测试</summary>

先退出正在运行的框个图。在已解锁的测试桌面运行，安装简体中文 OCR 语言组件。测试会显示截图和设置窗口，短时注册可用快捷键。图片来自测试窗口，模型请求由本机回环服务响应。

```powershell
python -m pip install pywin32 psutil Pillow mcp
python -X utf8 tests/smoke.py target/release/HigloCapture.exe
python -X utf8 tests/native_ui.py target/release/HigloCapture.exe
python -X utf8 tests/save_dialog.py target/release/HigloCapture.exe
python -X utf8 tests/ai_providers.py target/release/HigloCapture.exe
```

</details>

当前测试覆盖 Windows 原生窗口、三种图片格式、中文识别、敏感行遮挡、贴图、滚动拼接和六个 MCP 工具。没有验证所有云端账号和模型、混合缩放多屏或所有 Windows 版本。预览版未做数字签名。

<details>
<summary>从源码打包 Windows 便携版</summary>

在项目根目录使用 PowerShell 和 Python 3.11 以上版本。需要随 Rust 工具链安装标准库的版权说明。构建时去掉可执行文件中的本机路径，再核对第三方许可和分发文件。

~~~powershell
$flags = @(
  "--remap-path-prefix=$env:USERPROFILE\.cargo=/cargo",
  "--remap-path-prefix=$env:USERPROFILE\.rustup=/rust",
  "--remap-path-prefix=$env:USERPROFILE=/user",
  "--remap-path-prefix=$((Get-Location).Path)=/app"
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
cargo build --locked --release
python -X utf8 scripts/package.py
~~~

</details>

## 来源与致谢

本项目代码采用 [MIT 许可](LICENSE)。第三方组件保留各自许可。

早期原型使用过 RustPin 的部分代码，感谢作者的开源贡献。当前版本的 [像素处理](src/bitmap.rs)、[滚动拼接](src/panorama.rs) 和 [二维码接入](src/codes.rs) 已重新实现。打包时会[检查旧模块是否被重新引入](scripts/provenance.py)。图标使用 Lucide 和 Feather。开源依赖、测试素材和历史来源见[来源说明](docs/来源与许可.md)与[第三方许可汇编](THIRD_PARTY_NOTICES.txt)。

This software is based in part on the work of the Independent JPEG Group.
