<div align="center">

![JSTools — Tools, one shortcut away](docs/assets/hero.svg)

# JSTools

**一个快捷键，打开你的日常工具箱。**

适用于 macOS 和 Windows 的桌面工具合集：格式化、转换、比对、剪贴板与快速启动。
常驻状态栏，随用随开；文本和数据工具在本地处理。

[![Release](https://img.shields.io/github/v/release/syjs10/js_tools?style=flat-square&color=7c6ee6)](https://github.com/syjs10/js_tools/releases/latest)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon-242938?style=flat-square&logo=apple)](https://github.com/syjs10/js_tools/releases/latest)
[![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app/)
[![Vue](https://img.shields.io/badge/Vue-3-42b883?style=flat-square&logo=vuedotjs&logoColor=white)](https://vuejs.org/)

[**下载安装包**](https://github.com/syjs10/js_tools/releases/latest) · [功能一览](#功能一览) · [开始使用](#开始使用) · [快捷键](#快捷键) · [详细使用文档](docs/usage.md)

</div>

---

## 为什么用 JSTools

- **随时唤起**：按 `⌥ Space` 打开面板，输入工具名、应用名，或直接粘贴内容。
- **少一步操作**：自动识别 JSON、Base64 和 URL，将合适的工具排在前面；最近一分钟复制的文本可自动带入。
- **在同一处完成**：工具默认在面板内使用，按快捷键再打开独立窗口，支持多个窗口并存。
- **剪贴板直接粘贴**：记录文本、图片和文件，查看来源应用，选中后粘贴回原应用。
- **按你的习惯设置**：管理工具开关、自定义快捷键、设置保存期限与开机启动。
- **本地处理**：格式化、转换、Diff、Token 和哈希均在本机运行；翻译使用在线服务。

## 功能一览

### 数据与开发

| 工具 | 功能 |
| :--- | :--- |
| **JSON 格式化** | 原地格式化、压缩、先压缩再转义、反转义、语法检查；高亮、折叠、缩进对齐折行 |
| **数据格式转换** | JSON / YAML / XML 转换，JSON / YAML → Go struct，JSON ↔ Python dict/list，JSON ↔ Go map/slice |
| **YAML 格式化** | 格式化与校验，保留注释、锚点和多行字符串；高亮、折叠与自动折行 |
| **文本 Diff** | 双栏对齐、行内差异高亮、增删统计、差异导航与相同内容折叠 |
| **RegEx 测试器** | 实时匹配、六种 flags、编号和命名捕获组、匹配高亮与结果复制 |
| **内网文件互传** | 分享地址与二维码，电脑 / 手机浏览器双向传输，进度显示与重名保护 |
| **脑图** | MindNode 风格彩色曲线，节点 / 布局编辑，PNG / SVG 导出与工程库 |
| **白板** | Excalidraw 手绘编辑器，图片 / 工程导出与本地自动保存 |
| **二维码** | URL / 文本生成，图片识别，剪贴板二维码内容提取 |
| **文件检索** | Windows MFT / USN、macOS Spotlight / FSEvents，中文拼音索引检索 |
| **Token 计算** | 输入长度不限，可取消后台统计；按国内外模型选择本地词表；明确标注估算模型，查看 Token 数、ID、字节与完整分批着色（[词表说明](TOKENIZERS.md)） |
| **哈希生成器** | MD5、SHA-1、SHA-256、SHA-512，可同时计算四种 UTF-8 文本摘要 |
| **UUID 生成器** | UUID v4 / v7 批量生成，大小写及连字符选项 |
| **进制转换** | 2～36 进制整数转换，支持负数和任意精度大整数 |

### 文本与日常

| 工具 | 功能 |
| :--- | :--- |
| **表情包搜索** | 斗图啦 / 发表情中文搜索，图片网格与预览、分页加载、键盘选择，选中后直接粘贴回原应用；GIF 原文件与 PNG 兼容模式 |
| **Todo List** | 本地待办管理，新增 / 编辑 / 完成 / 删除、优先级、截止日期、搜索与筛选，多个窗口共享清单 |
| **剪贴板历史** | 文本、图片、文件记录；来源应用图标、搜索、预览、收藏与直接粘贴 |
| **Base64 编解码** | 标准 Base64 编码 / 解码，支持中文、Emoji 和 UTF-8 |
| **URL 编解码** | URL 参数和路径片段的编码 / 解码 |
| **时间戳转换** | 秒、毫秒、纳秒与日期换算，时区、世界时间和时间加减 |
| **文本翻译** | 自动识别语言、中英互译、常用语言选择、交换语言与复制译文 |
| **字数统计** | 字符、词数、行数、段落、句子、UTF-8 字节与阅读时间 |
| **Markdown 预览** | 实时 GFM 预览，支持表格、代码块、任务列表和复制 HTML |
| **Chrome 搜索** | 进入插件后检索 Chrome 历史与书签，在对应浏览器配置中打开 |

另支持**本地应用快速启动**：中文名、英文名、全拼或拼音首字母搜索，例如 `微信` / `weixin` / `wx`。

## 安装

| 系统 | 安装包 |
| :--- | :--- |
| macOS · Apple Silicon | `JSTools_0.1.10_aarch64.dmg` |
| Windows 10 / 11 · x64 | `JSTools_0.1.10_x64-setup.exe` |

Windows 下载 EXE 后运行安装程序，启动后在系统托盘查看图标。默认 `Alt+Space` 唤起工具箱，`Ctrl+Shift+V` 打开剪贴板，`Ctrl+Shift+Enter` 打开独立窗口。Windows 11 通常已提供 WebView2；安装程序会在缺少运行环境时引导安装。

Windows 原生剪贴板、实际粘贴、启动注册及安装后的面板回调、Esc 关闭和后台常驻已通过检查。CI 无法投递模拟全局热键，实体按键唤起仍需在 Windows 10 / 11 上进一步确认，详见 [发布验证记录](docs/releases/v0.1.6.md#windows-验证)。

以下为 macOS 安装步骤：

1. 前往 [Releases](https://github.com/syjs10/js_tools/releases/latest)，下载 `JSTools_0.1.10_aarch64.dmg`。
2. 打开 DMG，将 **JSTools.app** 拖到 **Applications（应用程序）**。
3. 从应用程序文件夹启动 JSTools。应用常驻菜单栏，**不会显示 Dock 图标**。
4. 按 `⌥ Space` 唤起面板，或点击菜单栏图标 → **打开面板**。

> 当前安装包面向 Apple Silicon Mac（M 系列芯片），使用临时签名，尚未经过 Apple 公证。下载后的 macOS 安全检查可能提示无法打开或“文件已损坏”；这与磁盘映像校验失败不同。请参阅下面的 [常见问题](#常见问题)。

## 开始使用

### 打开工具或应用

按 `⌥ Space`，点击图标或输入名称，用方向键选择、`Enter` 打开。首页顶部的“最近使用”按最后使用时间排序；在 **设置 → 工具管理** 中选择哪些工具出现在面板。所有工具默认开启。

直接粘贴 JSON、Base64 或 URL 时，面板会把对应工具排在首位。打开 JSON 工具后，内容自动带入并格式化；无效内容保留原文并显示错误。唤起时也会尝试带入最近 60 秒内复制的文本。

### 格式化与数据转换

打开工具 → 输入或粘贴内容 → 选择操作 → 点击处理按钮，或按 `⌘ Enter`。支持填入示例、清空与复制结果。

数据转换的输入与结果按语言高亮，带行号、折叠和自动折行。例如：

| 方向 | 输入 | 结果 |
| :--- | :--- | :--- |
| JSON → Python | `{"ok":true,"items":[1,null]}` | `{"ok": True, "items": [1, None]}` |
| Python → JSON | `{'ok': True, 'items': [1, None]}` | `{"ok":true,"items":[1,null]}` |
| JSON → Go | `{"ok":true}` | `map[string]interface{}{"ok": true}` |
| Go → JSON | `[]any{1, true, nil}` | `[1,true,null]` |

*表中结果为便于阅读的紧凑示例，实际结果带缩进。* Python / Go 反向转换仅解析数据字面量，支持嵌套、注释和字符串转义；不执行代码，不支持函数或赋值，映射键须为字符串。会丢失精度的大整数、小数需改为带引号的字符串。

### 表情包搜索与待办

在目标聊天输入框中按 ⌥ Space / Alt+Space 唤起面板，打开 **表情包搜索**，输入关键词并搜索。可以切换 **斗图啦**和**发表情**，点击图片立即粘贴；使用方向键选择，Enter 粘贴。向下滚动加载更多，也可点击“加载更多”。搜索框中的 Enter 执行搜索。

默认粘贴方式为自动：GIF 以原文件保留动图，其他图片转换为 PNG。目标应用不支持动图或文件粘贴时，切换“PNG 图片 · 兼容模式”；该模式使用 GIF 首帧。macOS 直接粘贴需要辅助功能权限。网站不可用时可切换来源；关键词只在搜索时发送，图片预览和粘贴时下载到本机缓存。

打开 **Todo List**，输入待办，选择优先级和截止日期，按 Enter 添加。勾选完成，按待完成 / 全部 / 已完成筛选，支持搜索、编辑、删除和清理已完成。清单保存在应用数据目录的 todos.json，自动保存并同步到独立窗口；编辑同一条待办发生冲突时会提示重新编辑，不覆盖另一窗口的修改。

两个新工具默认开启，可在 **设置 → 工具管理** 中关闭，均支持独立窗口。表情来源和默认粘贴方式可在设置中选择。

### 使用剪贴板

1. 在目标应用中点击可以粘贴的位置。
2. 按 `⌘ ⇧ V` 打开剪贴板历史，输入文字搜索，或用方向键选中记录。
3. 按 `Enter`、双击记录或点击 **粘贴内容**，面板隐藏并粘贴回原应用。
4. 通过剪贴板快捷键进入时，`Esc` 直接关闭面板。

首次直接粘贴，需要在 **系统设置 → 隐私与安全性 → 辅助功能** 中允许 JSTools。应用的 **设置 → 剪贴板历史** 提供跳转入口和权限状态检查。

历史记录显示来源应用名称与图标；文件以文件名展示，支持常见类型预览。默认保存最近 **200 条**，可自定义或设为“不限制”；每页加载 **50 条**，向下滚动自动加载。文本、图片和文件可分别设置保存期限，收藏不受期限影响。文件记录引用原文件，移动或删除原文件后无法继续粘贴。

### 使用独立窗口

旧版本使用默认快捷键时，升级会自动迁移为 Option+Space 和 Command+Shift+V；自定义绑定保留。

在任意工具内按 `⌘ ⇧ Enter`，打开携带当前内容和选项的独立窗口。再次按下可以继续打开多个窗口，彼此独立编辑；剪贴板窗口共享同一份历史。独立窗口可调整大小，失焦时保持打开，`Esc` 直接关闭。

### 设置与后台运行

点击面板齿轮或 **菜单栏图标 → 设置…**。可修改面板唤醒、剪贴板唤醒和独立窗口快捷键，以及各工具的默认选项。

开启 **设置 → 通用 → 开机自动启动** 后保存，确认显示“系统自动启动已启用”。该功能要求从 `/Applications/JSTools.app` 运行；不能从 DMG 或开发模式启用。登录后在后台启动，不弹出面板。关闭面板后应用仍运行，彻底退出请使用 **菜单栏图标 → 退出 JSTools**。

面板每次唤起都会回到焦点屏幕的固定位置：左右居中、顶部位于屏幕高度约 20% 处。无法识别焦点屏幕时沿用上一次屏幕；拖拽位置不影响下次唤起。

## 快捷键

| 快捷键（macOS 默认） | 操作 |
| :--- | :--- |
| `⌥ Space` | 显示 / 隐藏主面板 |
| `⌘ ⇧ V` | 直接打开剪贴板历史 |
| `↑` / `↓`、`Enter` | 选择并打开工具、应用或剪贴板记录 |
| `⌘ Enter` | 执行当前工具操作 |
| `⌘ ⇧ Enter` | 打开一个新的独立工具窗口 |
| `Esc` | 工具内返回搜索；搜索页关闭面板；独立窗口或快捷键剪贴板直接关闭 |
| `⌘ F` | 在支持的代码编辑器中搜索 |
| `⌘ Z` | 撤销编辑 |
| `⌘ S` | 在剪贴板中收藏 / 取消收藏当前记录 |
| `F7` / `⇧ F7` | 在 Diff 中跳转下一处 / 上一处差异 |

`⌥` = Option，`⌘` = Command，`⇧` = Shift。Windows / Linux 对应使用 Alt / Ctrl；平台功能差异见下文。

## 数据与联网

Windows 开机启动写入当前用户启动项，正确处理带空格的安装路径，并核对系统启用状态。Windows 直接粘贴通过标准 Ctrl+V 输入流恢复原应用焦点；目标应用以管理员身份运行时需与 JSTools 保持相同权限等级。

格式化、转换、Diff、正则、字数、Token、哈希及 Markdown 在本机处理。剪贴板历史、设置和最近使用记录保存在应用数据目录；Chrome 插件只在进入插件并输入关键词后读取本地历史、书签，不读取无痕内容。

**表情包搜索使用斗图啦和发表情的公开网页**，搜索发送关键词，预览和粘贴下载图片；Todo 数据保存在本机。

**文本翻译使用 Google 在线翻译服务**，执行翻译时会发送原文；自动翻译默认关闭。Markdown 图片不自动加载，点击 HTTP(S) 链接会在外部浏览器打开。

## 常见问题

<details>
<summary><strong>启动后没有看到窗口或 Dock 图标？</strong></summary>

JSTools 是状态栏应用。查看 macOS 顶部菜单栏，按 `⌥ Space` 或从状态栏菜单打开面板。全局快捷键被其他应用占用时，可进入设置重新绑定。

</details>

<details>
<summary><strong>macOS 提示无法打开或“文件已损坏”？</strong></summary>

本版有完整临时签名与 DMG 校验，但尚未使用 Developer ID 签名及 Apple 公证，下载后的 Gatekeeper 仍可能拦截。先确认文件来自本仓库 Release，并用提供的 `SHA256SUMS.txt` 核对。

将应用移到应用程序文件夹后，可尝试 Finder 右键 → 打开，或查看“系统设置 → 隐私与安全性”的允许打开提示。如系统仍以隔离标记拦截，且你已确认来源与校验和，可仅对该应用移除下载隔离标记：

```sh
xattr -dr com.apple.quarantine /Applications/JSTools.app
```

这不会补齐 Apple 公证，也不需要关闭系统整体安全检查。构建正式公证包的方法见 [开发与打包](#开发与打包)。

</details>

<details>
<summary><strong>已给辅助功能权限，还是无法直接粘贴？</strong></summary>

更新临时签名版本后，旧授权可能失效。在辅助功能列表中移除旧 JSTools，重新添加 `/Applications/JSTools.app` 并开启权限，再退出重启应用。回到目标输入框后用 `⌘ ⇧ V` 唤起。设置页可检查权限和显示当前应用位置。

</details>

<details>
<summary><strong>开机自动启动没有生效？</strong></summary>

退出 DMG 内或开发模式的应用，从 `/Applications/JSTools.app` 打开，再开启并保存设置。以界面显示的实际系统状态为准；失败会给出原因。系统外部禁用的启动项不会被应用启动时强行重新开启。

</details>

<details>
<summary><strong>支持 Intel Mac、Windows 或 Linux 吗？</strong></summary>

本次 Release 提供 Apple Silicon DMG 和 Windows x64 EXE。Windows 已接入文本 / 图片 / 文件剪贴板、来源应用图标、直接粘贴、开始菜单 / UWP 应用与拼音检索、Chrome 历史书签、系统缩略预览、托盘和登录启动。向管理员应用粘贴需要相同权限等级；Office / PDF / 媒体预览效果取决于系统缩略图提供程序。Linux 和 Intel Mac 可从源码构建，但本版没有对应安装包；Linux 剪贴板以文本记录为主，需要 wl-clipboard 或 xclip。

</details>

## 开发与打包

需要 Node.js **22.18+**、pnpm、Rust，以及 [Tauri 平台依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
git clone https://github.com/syjs10/js_tools.git
cd js_tools/app
pnpm install --frozen-lockfile
pnpm tauri dev
```

| 命令（在 `app` 目录） | 说明 |
| :--- | :--- |
| `pnpm dev` | 浏览器预览，默认端口 1420 |
| `pnpm test` | 前端转换逻辑与组件状态测试 |
| `pnpm build` | TypeScript 检查与前端生产构建 |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Rust 测试；部分原生测试需要系统环境或权限 |
| `pnpm package:macos` | 构建临时签名的 `.app` 与 DMG，并验证签名、映像校验和 |
| `pnpm package:macos:release` | 使用 Developer ID 签名、Apple 公证并进行 Gatekeeper 检查 |

正式公证打包需要钥匙串中的 **Developer ID Application** 证书，将 `APPLE_SIGNING_IDENTITY` 设置为证书名称，`JSTOOLS_NOTARY_PROFILE` 设置为已保存的 notarytool 钥匙串配置名称。凭据不写入项目。

Windows 验证流程运行前端 / Rust 测试、原生剪贴板与粘贴测试、启动项检查及安装后快捷键测试，再构建 NSIS 安装包。推送与应用版本一致的 `v*` 标签后上传 Windows 安装包，并由 [Release 流程](.github/workflows/release.yml) 同步已验证的 macOS DMG 和校验文件。macOS 使用临时签名，Windows 安装包当前未进行 Authenticode 签名。打包脚本支持通过 `--target aarch64-apple-darwin` 指定架构。

若开发时提示 `Port 1420 is already in use`，先关闭之前启动的 Vite / Tauri 开发进程，再重新运行。浏览器预览可用 `pnpm dev --port 1425`；桌面端需与 `tauri.conf.json` 的 `devUrl` 保持一致。

```text
js_tools/
├── app/src/              Vue 页面、工具与数据处理
├── app/src-tauri/        Rust 桌面入口与 macOS 系统集成
├── app/tests/            前端测试
├── app/scripts/          macOS 打包与签名
└── docs/usage.md         详细功能说明与转换约定
```

---

遇到问题或有新的工具需求，欢迎提交 [Issue](https://github.com/syjs10/js_tools/issues)。

新增工具的操作方法、工程保存格式和文件检索性能说明见 [新工具使用说明](NEW_TOOLS.md)。
