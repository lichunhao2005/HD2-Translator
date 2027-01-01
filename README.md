# 绝地潜兵 2 中文输入和翻译（HD2 翻译器）

Windows x64 桌面工具：在《绝地潜兵 2》（Helldivers 2）里输入中文、翻译聊天与队友对话，并辅助战备圆环等游戏操作。

当前版本：**1.01**（方案 A · 纯手动缓存），2026-12-30 构建。

## 功能概览

- **中文输入框**：`Ctrl + /` 唤起，在游戏聊天里逐字输入中文；支持预设短语、文字颜色、历史记录。
- **翻译**：`Shift + Enter` 中译英后发送，`Ctrl + \` 翻译队友对话（需自备 DeepSeek API 密钥）。
- **本地 OCR**：RapidOCR 或 Windows OCR 识别聊天区与战备圆环，截图只在内存中传递，不落盘。
- **战备圆环（方案 A · 纯手动缓存）**：默认按住反引号键（`` ` ``）呼出圆环，按 `Del` 截图并刷新识别缓存；按/松圆环键不会自动截图。缓存只在按手动截图键时采集两帧识别，仅保存在内存中，重启、换装、换任务或遇到干扰后需要重新截图。两个键都可以在设置里重新录制，升级时保留已保存的键位。
- **游戏辅助**：鼠标 X2 调节延时射击（肘击 / 飞扑）、右键显示准星，均可关闭。

完整操作与配置见 [使用说明书.txt](使用说明书.txt)。

## 下载与运行（成品）

1. 到 [Releases](../../releases/latest) 下载最新版本的完整成品压缩包（Release 附件中的 zip）。
2. 完整解压，确保 `rapid_ocr` 文件夹与 `绝地潜兵2翻译器.exe` 位于同一目录，不要删除或移动相关文件。
3. 完全退出旧版本或其他变体，避免多个版本同时运行。
4. 双击 `绝地潜兵2翻译器.exe` 启动。无需安装 Python，也无需手动启动 OCR。

运行环境：Windows x64，建议游戏使用主显示器、无边框窗口，聊天键保持默认 Enter。

## 翻译密钥

仅发送中文原文时不需要 API Key。使用翻译功能需自行准备 DeepSeek API Key：

1. 在 Windows 搜索「编辑帐户的环境变量」；
2. 在当前用户的「用户变量」中新建 `DEEPSEEK_API_KEY`，值为你自己的 DeepSeek API Key；
3. 保存后重启程序，或在设置页点「保存」重新读取。

密钥只从当前用户的持久化环境变量读取，不会写入配置，也不在本仓库中。具体配置方法见 [使用说明书.txt](使用说明书.txt)。

## 从源码构建

需要 Windows 10/11 x64、Rust 工具链（stable，MSVC）、Visual Studio C++ 生成工具以及 Windows SDK（`build.rs` 会调用其中的 `rc.exe` 编译图标资源，也可用环境变量 `RC_EXE` 指定）。

```powershell
cargo build --release --locked
```

产物为 `target/release/hd2_input_chinese_rust.exe`（成品中改名为 `绝地潜兵2翻译器.exe`），分发时与 `rapid_ocr` 目录放在一起（OCR 引擎与模型不随仓库提供，成品压缩包中已包含）。

## 目录结构

```
src/                      Rust 源码
  app/                    应用主循环与界面目标
  game/summon.rs          战备圆环识别与方向输入（方案 A 手动缓存）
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

## 说明与限制

- 仅支持 Windows x64。
- 使用翻译会把待翻译文本发送到 DeepSeek API，消耗你账户的额度。
- 本程序不会实时判断游戏冷却、干扰、换装或游戏是否接收了按键，战备圆环识别结果请以游戏内实际效果为准；异常时请在战备列表完整、箭头清楚时重新截图。
- 配置文件在 `%USERPROFILE%\chinese_input_config-3.ini`，日志在 `%APPDATA%\HD2Rust\app.log`；提交问题或截图前请给 API Key 打码。
- 本项目为个人工具，与 Arrowhead Game Studios、PlayStation、Steam 无关；请自行评估并遵守游戏规则。
