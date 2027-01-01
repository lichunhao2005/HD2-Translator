# HD2 翻译器

《绝地潜兵 2》中文输入与翻译工具

当前版本：**1.01**，Windows x64。

## 功能概览

- **中文输入：** 通过快捷键唤起输入框，在游戏聊天中输入中文，支持预设短语、文字颜色和历史记录。
- **聊天翻译：** 支持将中文消息翻译成英文发送，以及识别并翻译队友对话。
- **战备圆环：** 支持通过快捷键呼出战备圆环，并手动截图识别战备列表，辅助方向输入。
- **快捷键设置：** 支持自定义战备圆环和截图快捷键，升级时保留已保存的键位。
- **游戏辅助：** 支持鼠标 X2 调节延时射击，以及右键显示准星，相关功能均可关闭。
- **本地 OCR：** 支持 RapidOCR 和 Windows OCR，用于识别游戏画面。

常用快捷键：`Ctrl + /` 打开或收起输入框，`Enter` 发送原文，`Shift + Enter` 翻译成英文后发送，`Ctrl + \` 翻译队友对话。战备圆环默认按住反引号键（`` ` ``）呼出，按 `Del` 截图并刷新识别缓存。完整操作与配置见 [使用说明书.txt](使用说明书.txt)。

## 下载与运行

> **最新版本：HD2 翻译器 1.01**
>
> 前往 [Releases](../../releases/latest) 下载完整成品压缩包。
>
> 下载后完整解压，运行 `绝地潜兵2翻译器.exe` 即可。

运行步骤：

1. 完整解压下载的压缩包。
2. 确保 `rapid_ocr` 文件夹与 `绝地潜兵2翻译器.exe` 位于同一目录，不要删除或移动相关文件。
3. 完全退出旧版本或其他变体，避免多个版本同时运行。
4. 双击 `绝地潜兵2翻译器.exe` 启动程序。

运行环境：

- Windows x64（推荐 Windows 10/11）。
- 无需单独安装 Python，也无需手动启动 OCR。
- 建议游戏使用主显示器、无边框窗口，聊天键保持默认 Enter。

## 翻译密钥

仅发送中文原文时，无需配置 API Key。使用翻译功能需要自行准备 DeepSeek API Key：

1. 在 Windows 搜索「编辑帐户的环境变量」；
2. 在当前用户的「用户变量」中新建 `DEEPSEEK_API_KEY`，值为你自己的 DeepSeek API Key；
3. 保存后重启程序，或在设置页点「保存」重新读取。

程序从当前 Windows 用户的环境变量中读取 API Key，不会将密钥写入程序配置文件。请勿将自己的 API Key 上传至公开仓库或提交至问题反馈中。具体配置方法见 [使用说明书.txt](使用说明书.txt)。

## 从源码构建

如果需要自行编译程序，可以按照以下环境要求配置开发环境：Windows 10/11 x64、Rust 工具链（stable，MSVC）、Visual Studio C++ 生成工具以及 Windows SDK（`build.rs` 会调用其中的 `rc.exe` 编译图标资源，也可用环境变量 `RC_EXE` 指定）。

```powershell
cargo build --release --locked
```

产物为 `target/release/hd2_input_chinese_rust.exe`（成品中改名为 `绝地潜兵2翻译器.exe`）。

注意：仓库不包含 OCR 引擎和模型，编译产物需要与 `rapid_ocr` 文件夹放在同一目录才能使用战备圆环识别和本地 OCR。可以从 [Releases](../../releases/latest) 的成品压缩包中获取完整的 `rapid_ocr` 文件夹（含 `RapidOCR-json.exe` 与 `models`），复制到 exe 同级目录即可。

## 目录结构

```text
src/                      Rust 源码
  app/                    应用主循环与界面目标
  game/summon.rs          战备圆环识别与方向输入
  ocr/                    OCR 回退与 Windows OCR
  settings/               设置页提示文本
  translation.rs          DeepSeek 翻译客户端
  vision.rs               截图与战备圆环视觉识别
tests/data/               离线回放测试用截图
assets/                   应用图标
build.rs, app.rc          资源编译脚本
Cargo.toml, Cargo.lock    依赖清单
使用说明书.txt            当前版本用户手册（与成品包内一致）
```

## 源代码出处

本项目的源代码来源于 B 站视频 **【绝地潜兵2中文输入和对话框翻译 2.1版本】**（原作者 B 站 UID：[346602494](https://space.bilibili.com/346602494)）：

- 视频地址：https://www.bilibili.com/video/BV1orKJzmEBY/
- 原作者空间：https://space.bilibili.com/346602494

本项目在该版本的基础上继续开发，当前仓库为 Rust 重写后的 1.01 版。

## 说明与限制

- 仅支持 Windows x64。
- 使用翻译会把待翻译文本发送到 DeepSeek API，消耗你账户的额度。
- 本程序不会实时判断游戏冷却、干扰、换装或游戏是否接收了按键，战备圆环识别结果请以游戏内实际效果为准；异常时请在战备列表完整、箭头清楚时重新截图。
- 配置文件在 `%USERPROFILE%\chinese_input_config-3.ini`，日志在 `%APPDATA%\HD2Rust\app.log`；提交问题或截图前请给 API Key 打码。
- 本项目为个人开发的第三方工具，与 Arrowhead Game Studios、PlayStation 及 Steam 官方无关。使用者应自行了解并遵守游戏相关规则。

## 更新日志

### 1.01（2026-12-30）

- **战备圆环：** 默认按住反引号键（`` ` ``）呼出圆环。
- **手动截图：** 默认按下 `Del` 键截图并刷新识别缓存；按/松圆环键不会自动截图。
- **快捷键自定义：** 两个快捷键均可在设置中重新录制，升级时保留此前保存的键位。
- **翻译修复：** 聊天滚动后顶部只剩正文、没有玩家名的消息也会正常翻译，浮窗直接显示译文，不再出现行数不符的报错。
- **使用说明：** 同步更新 `使用说明书.txt`。

### 3.0

- 首个公开版本：中文输入框、DeepSeek 翻译、RapidOCR / Windows OCR 本地识别、战备圆环识别、鼠标 X2 延时射击与准星等游戏辅助。
