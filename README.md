# <img src="assets/app.png" width="42" height="42" alt=""> HD2 翻译器

在《绝地潜兵 2》里用中文聊天：直接发原文，把自己的消息译成英文，或按键查看队友英文对话的中文译文。

**[下载 Windows x64 成品 · 1.01（ZIP）](https://github.com/Meteor-Q/HD2-Translator/releases/download/v1.01/HD2-Translator-1.01.zip)** · [发布说明](https://github.com/Meteor-Q/HD2-Translator/releases/tag/v1.01) · [使用说明书](使用说明书.txt)

![游戏聊天区的两条英文消息与上方逐条对应的中文译文](assets/screenshots/chat-translation.webp)

*下方是识别到的英文聊天，上方是对应的中文译文。要输入自己的消息，默认按 `Ctrl + /`（正斜杠）打开输入框。*

## 第一次使用：发一条中文消息

1. **解压。** 完整解压 `HD2-Translator-1.01.zip`，进入 `1.01版本` 文件夹。保留与 `绝地潜兵2翻译器.exe` 同级的 `rapid_ocr` 文件夹。无需安装 Python 或手动启动 OCR。
2. **启动。** 完全退出旧版，再双击 `绝地潜兵2翻译器.exe`。推荐 Windows 10/11 x64；游戏建议在主显示器使用无边框窗口，聊天键保留默认的 `Enter`。
3. **发送。** 让游戏处于前台，先关好游戏聊天框。按 `Ctrl + /` 唤起输入框，输入中文，完成输入法选词后按 `Enter`。发送期间保持游戏焦点。

只发原文无需密钥。需要翻译时，再做下面的配置。

## 启用翻译

1. 在 Windows 搜索并打开「编辑帐户的环境变量」。在当前账户的**用户变量**中新建 `DEEPSEEK_API_KEY`，值填自己的 DeepSeek API Key。
2. 重启工具，或在输入框内快速按两次 `Tab`（也可点右侧 `*`），进入设置后点「保存」重新读取密钥。
3. 回到游戏，按 `Ctrl + /` 输入一条中文消息，按 `Shift + Enter` 译成英文并发送。若翻译失败，程序不会发送，草稿会保留。

| ① 在白色输入框写中文 | ② 按 `Shift + Enter` 后，在游戏聊天中看到英文 |
| --- | --- |
| ![中文草稿：坚持住，我马上过去支援你！](assets/screenshots/chinese-input.webp) | ![游戏聊天中已发送的英文：Hold on, I'm coming to support you right now!](assets/screenshots/english-output.webp) |

对话截图与文字识别在本机完成；翻译时会把待翻译的**文字**发往 DeepSeek，使用你的账户额度。程序读取当前用户持久保存的环境变量，不读取仅在终端临时设置的值；旧 INI 中的密钥会被忽略，保存配置时密钥字段写为空。反馈问题前请隐去截图、日志或旧配置中的密钥。

## 操作速查

以下是成品的默认键位。升级会沿用已保存的设置；圆环键与截图键都可以在设置中重新录制。

| 场景 | 按键 | 效果 |
| --- | --- | --- |
| 游戏中 | `Ctrl + /`（正斜杠） | 打开或收起输入框 |
| 输入框内 | `Enter` / `Shift + Enter` / `Ctrl + Enter` | 分别发送原文、英文、原文与英文 |
| 游戏中 | `Ctrl + \`（反斜杠） | 识别队友对话并显示译文；再按一次或点击浮层关闭 |
| 输入框内 | `↑` / `↓`；`Ctrl + 1` 至 `Ctrl + 9` | 浏览本次运行的历史；调用颜色或文案预设。`Ctrl + 0` 清空文字和颜色 |
| 输入框内 | 鼠标右键 / 按住中键拖动 | 选择文字颜色 / 移动输入框 |
| 输入框内 | `Esc` / 快速按两次 `Tab` | 收起输入框 / 打开设置。完全退出请点设置中的「退出程序」 |
| 游戏中 | 按住反引号键（`` ` ``），保持按住时按 `Del` | 呼出战备圆环；手动截图刷新缓存 |

**看队友对话：** 默认要求 `helldivers2.exe` 在前台。让聊天区保持无遮挡，在没有编辑游戏消息时按 `Ctrl + \`；工具会打开聊天、截图，再收起聊天。译文浮层约 90 秒后自动隐藏。

**用战备圆环：** 第一次使用时，按住圆环键，等列表完整、箭头清晰再按 `Del`。有缓存后，按住圆环键、将指针拖出内圈选中图标，松开执行；移回中心再松开则取消。单独按 `Del` 或只按下、松开圆环键都不会刷新缓存。缓存只在内存中；重启、换装、换任务或遇到干扰后请重新截图。工具不会实时判断冷却或游戏是否接收了按键。

![左侧是游戏内战备列表，中央圆环按扇区展示对应的战备图标](assets/screenshots/stratagem-wheel.webp)

*中央分区显示战备图标的是本工具的圆环；准星旁的弹药计数不属于本项目。*

**肘击核弹（默认开启）：** 这是《绝地潜兵 2》中的一种操作：利用表情动作带来的高加速度，让「最后通牒」发射的弹丸获得更高初速。工具辅助控制动作与开火的时机。按住鼠标 X2 侧键，上下移动可调节延时，右键可切换「肘击／飞扑」；绿线时松开执行，红线时松开取消。

**本项目的「肘击核弹」辅助功能尚未经过测试，请谨慎使用。** 操作演示见原作者（B 站 UID：[346602494](https://space.bilibili.com/346602494)）的[肘击核弹使用视频（BV1x86SB7EMj）](https://www.bilibili.com/video/BV1x86SB7EMj/)。

**右键准星（默认关闭）：** 开启后，在游戏内按右键显示准星。它与「肘击核弹」可分别在设置中关闭，详见[使用说明书](使用说明书.txt)。

## 遇到问题时

| 现象 | 检查方法 |
| --- | --- |
| 原文能发，翻译失败 | 确认密钥设在当前账户的用户变量中，并已重启或点过「保存」。显示已配置只表示读到了值；还需检查网络和账户额度。接口支持 `https://api.deepseek.com` 或其 `/v1` 路径。 |
| 识别不到聊天 | 检查前台窗口、聊天区域和 `rapid_ocr` 目录。聊天识别默认优先 RapidOCR；首选引擎报错时尝试另一引擎。使用 Windows OCR 时建议安装「英语（美国）」OCR 语言包。 |
| 漏字或文字发串 | 先关闭游戏聊天框，再唤起工具。若将呼出键改成 `Enter`，请取消「输入前回车」；仍漏字时可增大输入间隔或尝试兼容模式。 |
| 设置与默认键位不同 | 配置优先使用 `%USERPROFILE%\chinese_input_config-3.ini`；它不存在而同目录已有 `chinese_input_config-3.0.ini` 时沿用后者。改动前可先备份。日志位于 `%APPDATA%\HD2Rust\app.log`。 |

## 从源码构建

以下命令适用于 Windows x64，对应核对过的 `main` 提交 `f6abfc5`。准备 Git、Rust stable（x64 MSVC 工具链）、Visual Studio C++ 生成工具和 Windows SDK。`build.rs` 调用 SDK 的 `rc.exe` 编译图标资源；非标准安装路径可用环境变量 `RC_EXE` 指向该文件。

```powershell
git clone https://github.com/Meteor-Q/HD2-Translator.git
cd HD2-Translator
git switch --detach f6abfc5b794203568181fe4916d5d865de303eda
cargo build --release --locked
```

产物为 `target/release/hd2_input_chinese_rust.exe`，发布包中改名为 `绝地潜兵2翻译器.exe`。仓库不含 RapidOCR 引擎与模型；要使用随包的识别引擎，请将成品 ZIP 内的**整个** `rapid_ocr` 目录复制到新 EXE 旁：

```text
target/release/
├── hd2_input_chinese_rust.exe
└── rapid_ocr/
    ├── RapidOCR-json.exe
    └── models/                  # ONNX 模型、配置和字典，保持原样
```

源码导航：[`src/app.rs`](src/app.rs) 处理输入与浮层，[`src/config.rs`](src/config.rs) 管理键位与配置，[`src/translation.rs`](src/translation.rs) 调用 DeepSeek。[`src/ocr/`](src/ocr/) 处理聊天 OCR 与引擎回退；[`src/game/summon.rs`](src/game/summon.rs) 和 [`src/vision.rs`](src/vision.rs) 处理战备截图、图标与方向识别。[`tests/data/`](tests/data/) 存放回放测试图。

## 版本记录

- **1.01**（原更新记录：2026-12-30；`v1.01` 发布页：2027-01-02）：默认圆环键为反引号、手动截图键为 `Del`；两键可重新录制，保留已有配置。修复聊天滚动后顶部无玩家名的正文无法正常翻译的问题，并更新使用说明。
- **早期公开版（原 3.0）**：提供中文输入、DeepSeek 翻译、本地 OCR、战备圆环、X2 延时射击及准星。

`v1.01` 统一了发布标签与下载包名称，沿用原 1.01 成品；启动时仍可能显示内部版本 `3.0`。发布页自动生成的 **Source code** 指向较早提交，默认圆环键与截图键不同于成品。玩家请下载页首 ZIP；开发者请参照上面的源码提交。

## 来源、致谢与许可

感谢原作者（B 站 UID：[346602494](https://space.bilibili.com/346602494)）在[《绝地潜兵2中文输入和对话框翻译 2.1版本》](https://www.bilibili.com/video/BV1orKJzmEBY/)中提供源码。本项目在该版本基础上继续开发，当前实现为 Rust 重写版。

对于维护者拥有著作权的部分，任何人都可以自由使用、复制、修改和再发布，包括商业使用，无需另行征得同意。原作、游戏素材及第三方组件（包括 OCR 引擎、模型与字典）的权利归各自权利人所有，不在这项授权范围内。

本项目为个人开发的第三方工具，与 Arrowhead Game Studios、PlayStation 及 Steam 官方无关。使用者应自行了解并遵守游戏相关规则。

<sub>绝地潜兵 挂</sub>
