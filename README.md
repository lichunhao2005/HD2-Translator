# <img src="assets/app.png" width="36" height="36" alt=""> HD2 翻译器

在《绝地潜兵 2》的游戏聊天中输入中文、把消息译成英文发送，或翻译队友的对话。

**[下载最新版](https://github.com/Meteor-Q/HD2-Translator/releases/latest)** · Windows x64 · [使用说明书](使用说明书.txt)

## 快速开始

1. 在发布页的 **Assets** 中下载 `HD2-Translator-1.01.zip`，完整解压，并保留与 `绝地潜兵2翻译器.exe` 同目录的 `rapid_ocr` 文件夹。
2. 退出已运行的旧版本，双击 `绝地潜兵2翻译器.exe`。
3. 进入游戏，按 `Ctrl + /` 打开输入框，输入中文，完成选词后按 `Enter` 发送。

推荐 Windows 10/11。只发中文无需密钥，也不用安装 Python 或手动启动 OCR。建议在主显示器上以无边框窗口运行游戏，并保留默认聊天键 `Enter`。

## 主要功能与快捷键

| 操作 | 默认快捷键 |
| --- | --- |
| 打开或收起中文输入框 | `Ctrl + /` |
| 发送中文原文 | `Enter` |
| 翻译成英文后发送 | `Shift + Enter` |
| 同时发送中文原文和英文译文 | `Ctrl + Enter` |
| 识别并翻译队友对话 | `Ctrl + \` |
| 呼出战备圆环 | 按住反引号键（`` ` ``） |
| 刷新战备识别缓存 | 按住圆环键，再按 `Del` |

中文输入支持预设短语、文字颜色和历史记录。本地文字识别支持 RapidOCR 和 Windows OCR。战备圆环和截图键可在设置中修改；鼠标 X2 延时射击和右键准星可按需关闭。

在输入框内双击 `Tab` 或点右侧的 `*` 打开设置。

## 翻译密钥与使用限制

**只发中文原文，无需密钥。** 翻译需要 DeepSeek API Key；待翻译文本会发送到 DeepSeek，并消耗账户额度。

1. 在 Windows 搜索并打开「编辑帐户的环境变量」。
2. 在「用户变量」中新建 `DEEPSEEK_API_KEY`，值填入自己的 DeepSeek API Key。
3. 重启程序，或在设置页点击「保存」重新读取。

程序从当前用户的环境变量读取密钥，不会把它写入配置文件。提交问题或截图前，请检查是否含有密钥。配置文件位于 `%USERPROFILE%\chinese_input_config-3.ini`，日志位于 `%APPDATA%\HD2Rust\app.log`。

战备圆环基于截图辅助输入，不会实时判断冷却、干扰、换装或按键是否被游戏接收。识别异常时，请在战备列表完整、方向箭头清晰时重新截图，并以游戏内结果为准。

本项目是个人开发的第三方工具，与 Arrowhead Game Studios、PlayStation 和 Steam 官方无关。使用时请遵守游戏相关规则。

<details>
<summary><strong>从源码构建（开发者）</strong></summary>

需要 Windows 10/11 x64、Rust stable（MSVC）、Visual Studio C++ 生成工具和 Windows SDK。构建脚本使用 `rc.exe` 编译图标资源，也可用环境变量 `RC_EXE` 指定路径。

```powershell
cargo build --release --locked
```

构建产物为 `target/release/hd2_input_chinese_rust.exe`。如需本地 OCR 和战备识别，从成品 ZIP 复制完整的 `rapid_ocr` 文件夹（含 `RapidOCR-json.exe` 和 `models`）到可执行文件旁。

</details>

## 项目出处

本项目基于 B 站视频 [《绝地潜兵2中文输入和对话框翻译 2.1版本》](https://www.bilibili.com/video/BV1orKJzmEBY/) 提供的源码继续开发，原作者 B 站 UID：[346602494](https://space.bilibili.com/346602494)。当前仓库为 Rust 重写版。

## 更新日志

### 1.01（2026-12-30）

- 战备圆环默认按住反引号键呼出，默认按 `Del` 手动截图；按下或松开圆环键时不会自动截图。
- 圆环和截图快捷键可重新录制，升级时保留已保存的键位。
- 修复聊天滚动后，顶部只剩正文、没有玩家名的消息无法正常翻译的问题。
- 同步更新使用说明书。

### 早期版本（原 3.0）

- 首个公开版本，包含中文输入、DeepSeek 翻译、RapidOCR / Windows OCR 本地识别、战备圆环、鼠标 X2 延时射击和准星功能。
