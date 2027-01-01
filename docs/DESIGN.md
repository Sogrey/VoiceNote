# 语笺 VoiceNote — 软件设计文档

> 静默后台待命，一键唤起，语音化作纸上文字。
>
> 文档版本：v0.1 · 2027-01-01 · 状态：架构待确认

---

## 1. 项目概述

### 1.1 产品定位

语笺（VoiceNote）是一款轻量桌面语音输入工具：常驻系统托盘静默运行，按下全局快捷键开始聆听，实时将语音转为文字并输出到当前光标位置。面向写作、笔记、聊天、代码注释等日常文字录入场景，强调**安静、稳定、不打扰**。

**设计初衷：本地运行，实时识别转文字输出，不出网。** 语音数据在本机完成采集、识别与输出，默认全程离线；云端引擎仅作为可选扩展保留，默认关闭。

### 1.2 核心需求

| 编号 | 需求 | 验收标准 |
| --- | --- | --- |
| N1 | 后台静默运行 | 启动后仅托盘图标，内存占用 ≤ 80MB（含本地引擎） |
| N2 | 全局快捷键唤起 | 自定义组合键，任意前台窗口下生效，再按一次结束 |
| N3 | 实时语音转写 | 说话时浮窗实时刷新识别文本，延迟 ≤ 1s |
| N4 | 焦点分流输出 | 输入框聚焦→实时注入输入框；非输入组件→暂存列表可查看复制 |
| N5 | 本地引擎为核心 | tinyasr 流式识别开箱即用，音频全程不出网；云端引擎为可选扩展 |
| N6 | 轻量低占用 | 安装包 ≤ 30MB（本地模型按需下载，不内置） |

### 1.3 非目标（v1 不做）

- 语音指令/命令执行（只做转写）
- 多语言混合识别切换（v1 固定 zh-CN，引擎架构预留多语言）
- 移动端（v1 仅 Windows，架构不排除后续跨平台）

---

## 2. 技术选型

### 2.1 桌面框架：Tauri 2

| 候选 | 结论 | 理由 |
| --- | --- | --- |
| **egui (eframe) + Rust** | ✅ 选定 | 单 exe ~8MB、内存 ~30MB，无 WebView 依赖；界面仅 3 个窗口手写可控；纯 Rust 全链路（tinyasr/cpal/注入）无 IPC；分发最简单 |
| Tauri 2 + Vue3 | Plan B | Web 栈 UI 上限高、主栈复用，但 WebView 开销与「轻量」定位冲突，且本软件 UI 简单用不上 Web 优势；音频/引擎层与框架无关，后期可迁移 |
| Electron | ❌ | 包体 100MB+、内存 150MB+，与「轻量」定位冲突 |
| WPF/.NET | ❌ | 与技术栈割裂，分发体积大 |
| Python + PySide | ❌ | 分发体积大、启动慢，不适合常驻托盘 |

### 2.2 语音识别引擎调研（重点）

#### 结论：**tinyasr 为核心本地引擎（不出网），云端引擎为可选扩展**

**tinyasr**（dkaraush/tinyasr，Telegram 出品，Apache-2.0，15.3k Star）：

- Rust 编写的轻量 ASR 库 + INT4 量化 Zipformer 模型集合，**与 Tauri 同生态，可直接 cargo 依赖或 vendoring C API 集成**
- 单模型 30–38 MiB（中文简体 35.5 MiB），内存占用 ~120 MiB
- **流式 + 二遍架构**：第一遍轻量流式实时输出当前句子；第二遍全上下文（beam=4）精修已结束片段——天然匹配「实时上屏 + 最终质量」需求
- 内置 **Silero VAD**、话轮结束检测、自动标点、大小写、词级时间戳、长文本分段（tinypar）
- 中文简体 FLEURS CER 10.0 / Common Voice 17 CER 9.2，显著优于 MLKit（20.2/26.0）与 Apple Speech（11.7/12.2）
- 附带 tinylid 语言识别（78 语言，4 MiB）
- 桌面/mobile/WASM 全平台，SIMD 内核（x86_64 AVX2/AVX-512 VNNI）

**许可证决策（已定）**：crates.io 的 tinyasr 0.1.0 元数据标 GPL-3.0-or-later，与仓库 Apache-2.0 矛盾。为避免 GPL 传染（MIT 项目），采用 **vendoring 仓库 Apache-2.0 源码自编译**：`Cargo.toml` path 依赖 `vendor/tinyasr`（gitee 镜像 `Sogrey/tinyasr` 获取，不入库），`cargo check` 验证通过；CI release 构建自动拉取 vendor。

**备选：sherpa-onnx streaming zipformer**（v2 高精度可选引擎，评估依据见下）——中文流式更准（large/xlarge 档 AISHELL 系基准显著优于 tinyasr 级别），官方 Rust crate（`sherpa-onnx`，Apache-2.0 无许可证争议），但模型体积 2–4 倍、需链接 C++ 原生库 + ONNX Runtime（Windows 分发带 dll），无二遍精修。

**sherpa-onnx 评估依据（2027-01-01，调研 k2-fsa 官方文档与 crates.io）**：

| 中文流式模型（int8） | 体积 | RTF（单线程 CPU） | 定位 |
| --- | --- | --- | --- |
| multi-zh-hans-2023-12（small） | ~69MB | 0.088 | 轻量档 |
| zh-int8-2025-06-30（large） | ~161MB | 0.15 | 高准档 |
| zh-xlarge-int8-2025-06-30 | ~736MB | 0.46 | 顶配档 |

- **优势**：官方 safe Rust wrapper（docs.rs 流式 OnlineRecognizer 完整示例）；生态成熟——话轮结束 endpoint rules、hotwords 上下文偏置、独立 Silero VAD；Apache-2.0 许可证干净
- **代价**：非纯 Rust（sherpa-onnx C++ 库 + ONNX Runtime 原生依赖，Windows 分发需带 dll）；streaming 仅 greedy 解码，无二遍精修；模型最小档 69MB 已是 tinyasr 的 2 倍
- **结论**：适合 v2「高精度本地模式」可选引擎（large 161MB 档），不作 v1 默认——tinyasr 已接线、40MB、纯 Rust、二遍精修对「实时上屏 + 最终质量」体验更合适。真机验收若准确率不满意，trait 抽象已就绪，换一个 LocalEngine 实现即可切换

**云端引擎（OpenAI 兼容 HTTP，可选扩展）**：对接 OpenAI 兼容端点，可配置 base_url / api_key / model。因产品初衷为不出网，该模式**默认关闭**，开启时明确告知音频将上传，仅作为高精度场景的备选。

#### 引擎横向对比

| 维度 | tinyasr | sherpa-onnx zipformer | Whisper(faster-whisper) | 云端 API |
| --- | --- | --- | --- | --- |
| 模型体积 | 30–38 MiB | 69–736MB（分档） | 1.5GB | — |
| 流式 | ✅ 原生两遍 | ✅ 流式 | ❌ 非流式 | ✅ 可流式 |
| 中文准确率 | CER 9.2 (CV17) | CER ~4.2 (AISHELL) | 优 | 优 |
| Rust 集成 | ✅ 原生库 | ✅ binding | ❌ Python sidecar | ✅ HTTP |
| 隐私/离线 | ✅ 默认 | ✅ | ✅ | ❌ 上传 |
| 适合角色 | **核心引擎（默认）** | 高精度模式 | 不采用 | 可选扩展（默认关） |

### 2.3 关键依赖（Rust 侧）

| 依赖 | 用途 |
| --- | --- |
| `eframe` + `egui` | 桌面 UI（设置窗口 / 状态浮窗 / 暂存列表） |
| `tray-icon` | 系统托盘图标与菜单 |
| `global-hotkey` | 全局快捷键 |
| `cpal` | 麦克风采集（16kHz 单声道 PCM） |
| `arboard` | 剪贴板读写（注入 + 备份恢复） |
| `enigo` | 模拟 Ctrl+V / Ctrl+A 粘贴 |
| `tinyasr`（vendoring 或 crates.io） | 本地流式 ASR + Silero VAD（核心依赖） |
| `windows` | 前台窗口类名检测（焦点分流） |
| `keyring` | 凭据管理（可选扩展的 apiKey） |
| `serde` + `confy` | 配置序列化与持久化 |
| `tracing` | 日志 |
| `reqwest` + `tokio` | 云端可选扩展（懒加载，不启用不编译进主链路） |

---

## 3. 总体架构

```
┌─────────────────────────────────────────────────────────┐
│ egui UI 层（3 个窗口：设置 / 状态浮窗 / 暂存列表）        │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │
│  │ 设置窗口      │  │ 状态浮窗      │  │ 暂存列表窗口  │  │
│  │ 引擎/快捷键   │  │ 波形/实时文本 │  │ 查看/复制/删 │  │
│  └──────────────┘  └──────────────┘  └──────────────┘  │
├─────────────────────────────────────────────────────────┤
│ Rust 核心服务层（纯 Rust，无 IPC）                        │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐  │
│  │ Hotkey   │ │ Tray     │ │ Config   │ │ Stash    │  │
│  │ Service  │ │ Service  │ │ Service  │ │ Service  │  │
│  └────┬─────┘ └──────────┘ └──────────┘ └──────────┘  │
│       │ 状态机 + 焦点分流                                 │
│       ▼                                                 │
│  ┌──────────┐   ┌──────────┐   ┌──────────────────┐    │
│  │ Audio    │──▶│ VAD      │──▶│ AsrEngine (trait)│    │
│  │ Service  │   │ Service  │   │  ├ Local(tinyasr)│    │
│  │ (cpal)   │   │(Silero/  │   │  └ Cloud(HTTP)  │    │
│  └──────────┘   │ 能量VAD) │   └────────┬─────────┘    │
│                 └──────────┘            │               │
│                        ┌───────────────┴──────────┐    │
│                        │ TextInjector 焦点分流     │    │
│                        │ 输入框聚焦→实时注入       │    │
│                        │ 否则→StashService暂存    │    │
│                        └──────────────────────────┘    │
└─────────────────────────────────────────────────────────┘
```

分层原则：

1. **实时链路全在 Rust 侧**：音频采集 → VAD → 识别 → 焦点分流 → 注入/暂存，UI 零参与，无 IPC 瓶颈。
2. **AsrEngine 为 trait 抽象**：`start() / accept_chunk(pcm) / finish() -> StreamEvent`，本地与云端平级实现，配置切换。
3. **服务各自独立文件**，通过 `AppState`（Arc）共享句柄，单测可独立 mock。

---

## 4. 核心模块设计

### 4.1 HotkeyService — 快捷键与状态机

状态机：`Idle → Listening → Recognizing → Injecting → Idle`

- 注册全局快捷键（Tauri global-shortcut 插件），冲突时返回错误并由前端提示换键。
- 快捷键按下：Idle→Listening（开始采集）；Listening→Recognizing（结束采集，等引擎 finalize）；异常路径直接回 Idle 并推送错误事件。
- 结束条件（三选一，先到先得）：
  1. 再按一次快捷键（主路径）
  2. VAD 静音超时（默认 1.5s，可配置）
  3. 单次时长上限（默认 60s，防失控）

### 4.2 AudioService — 麦克风采集

- `cpal` 获取默认输入设备，**16kHz 单声道 f32**（tinyasr/流式引擎标准输入）。
- 采集在独立线程/任务环形缓冲，PCM 帧以通道推给 VAD。
- 启动自检：设备缺失 / 系统麦克风权限被隐私设置拦截 → 推送 `MicError` 事件，前端给出引导文案。
- 浮窗波形：Rust 侧计算每帧 RMS，通过事件节流（100ms）推前端绘制。

### 4.3 VADService — 静音检测

- v1 二级策略：
  - **能量 VAD**（默认，零依赖）：短时能量 + 短时过零率，双门限判定语音起止，应对「按了快捷键但没说话」的静音段。
  - **Silero VAD**（随 tinyasr 内置，作为升级路径）：更准的话轮切分，配合话轮结束检测自动收尾。
- 输出语义：`SpeechStart / SpeechEnd / Silence(duration)` 事件流。

### 4.4 AsrEngine — 可插拔识别引擎（trait）

```rust
#[async_trait]
pub trait AsrEngine: Send + Sync {
    fn name(&self) -> &'static str;
    /// 开始一次识别会话
    async fn start(&self, lang: &str) -> Result<Box<dyn AsrSession>>;
}

pub trait AsrSession: Send {
    /// 送入 PCM 帧（16kHz mono），返回增量事件
    fn accept_chunk(&mut self, pcm: Vec<f32>) -> Vec<StreamEvent>;
    /// 结束，返回最终精修文本
    async fn finish(&mut self) -> Result<FinalResult>;
}
```

- **LocalEngine（tinyasr）**：默认核心引擎。首次启用时按需下载模型到 `%APPDATA%\VoiceNote\models`（35MB，不内置安装包）；初始化时加载模型句柄；流式 `accept_chunk` 转发 tinyasr 流式接口，`finish` 触发二遍精修。
- **CloudEngine（OpenAI 兼容）**：`base_url + api_key + model` 可配置；流式走 HTTP（首选可配置的流式转写端点，退化方案：分段请求）；音频片段 PCM→WAV/base64 上传；失败重试与降级提示。
- 引擎实例按配置单例持有，切换引擎需重启会话（Idle 状态下热切换）。

### 4.5 TextInjector + StashService — 焦点分流输出（核心交互逻辑）

识别开始时检测前台焦点（`GetForegroundWindow` + 窗口类名判断），**锁定本次会话的输出模式**：

**模式 A：输入框聚焦 → 实时注入**

1. 实时阶段：每次 partial 文本更新（节流 300–500ms），模拟 `Ctrl+A`（全选）→ 剪贴板写入新文本 → `Ctrl+V` 粘贴，实现输入框内实时刷新；
2. 结束阶段：最终文本（第二遍精修）再全选替换一次；
3. 剪贴板全程备份/恢复，不破坏用户剪贴板；
4. `realtimeInject=false` 时降级为「浮窗实时显示 + 结束时一次性写入」。

**模式 B：非输入组件聚焦（桌面/游戏/文件管理器等）→ 暂存**

1. 实时文本累积到本次会话的暂存条目，浮窗提示「未检测到输入框，已暂存」；
2. 结束时整条存入 StashService（JSONL 持久化，最近 100 条）；
3. 托盘菜单「暂存列表」打开暂存窗口：每条可**复制到剪贴板 / 删除 / 粘贴到当前窗口**；
4. 用户切到输入框后可从暂存列表手动粘贴（v2 可做「自动重试注入」：检测到输入框聚焦时提示一键粘贴）。

**已知限制**：
- 全选替换会覆盖输入框中已有内容（语音输入场景通常可接受；设置页明示该行为）；
- 部分应用（全屏游戏、终端）不支持模拟粘贴 → 归入模式 B 暂存；
- 识别过程中切换窗口：v1 以会话开始时的焦点锁定模式，v2 支持动态切换。

### 4.6 TrayService — 系统托盘

- 托盘图标三态：待命 / 聆听中（呼吸动画图标）/ 识别中。
- 右键菜单：开始聆听 / 设置 / 最近识别（3 条）/ 引擎状态 / 退出。
- 单实例锁（防多开，第二实例唤起已有主窗口）。

### 4.7 ConfigService — 配置

```jsonc
{
  "globalHotkey": "Ctrl+Shift+V",   // 全局唤起
  "engine": "local",               // "local"（默认，不出网）| "cloud"（可选扩展，开启时提示音频出网）
  "cloud": {
    "baseUrl": "https://...",       // OpenAI 兼容端点
    "apiKey": "",                   // 存系统凭据管理器，不落明文
    "model": "whisper-1"
  },
  "language": "zh-CN",
  "autoPaste": true,
  "realtimeInject": true,
  "hotkeyMode": "toggle",
  "vad": { "silenceTimeoutMs": 1500, "maxDurationMs": 60000 },
  "showStatusWindow": true
}
```

- `hotkeyMode`：`toggle`（按下开始/再按结束）或 `hold`（按住说话/松开结束）；
- `realtimeInject`：输入框聚焦时是否实时写入（false 则浮窗显示、结束一次性写入）；
- 存 `%APPDATA%\VoiceNote\config.json`；可选扩展的 apiKey 用 Windows 凭据管理器（`keyring` crate）。
- 快捷键/引擎变更即时生效（Idle 状态下热生效）。

---

## 5. 核心交互流程

```
用户按下快捷键
  │
  ├─ Idle → HotkeyService 触发 start（hold 模式：按下触发/松开结束）
  │    ├─ AudioService 打开麦克风（自检失败→浮窗引导）
  │    ├─ TextInjector 检测前台焦点，锁定输出模式
  │    ├─ 状态置 Listening，浮窗"聆听中"（波形动画）
  │    └─ VAD 事件流：SpeechStart 后音频进 AsrEngine
  │
  ├─ AsrEngine.accept_chunk(pcm) → StreamEvent(partial text)
  │    ├─ 模式A(输入框聚焦)：节流全选替换 → 输入框实时刷新
  │    └─ 模式B(非输入组件)：浮窗显示"已暂存"，文本累积到暂存条目
  │
  └─ 结束条件触发（再按快捷键 / 松开(hold) / 静音 1.5s / 60s 上限）
       ├─ Engine.finish() → 最终文本（二遍精修替换 partial）
       ├─ 模式A：最终文本全选替换写入输入框
       ├─ 模式B：整条存入 StashService 暂存列表（托盘菜单可查看复制）
       └─ 状态回 Idle
```

---

## 6. 项目目录结构

```
VoiceNote/
├─ docs/
│  └─ DESIGN.md                  # 本文档
├─ src/                          # Rust（egui + 核心服务）
│  ├─ main.rs                    # 入口：事件循环 + 插件装配
│  ├─ app.rs                     # egui App 实现（窗口管理/UI 调度）
│  ├─ ui/                        # egui UI 组件
│  │  ├─ settings.rs             # 设置窗口（引擎/快捷键/语言/隐私）
│  │  ├─ overlay.rs             # 状态浮窗（聆听/波形/实时文本）
│  │  └─ stash_view.rs          # 暂存列表窗口（查看/复制/删除）
│  ├─ services/
│  │  ├─ hotkey.rs
│  │  ├─ audio.rs
│  │  ├─ vad.rs
│  │  ├─ tray.rs
│  │  ├─ injector.rs            # 焦点检测 + 注入（模式A）
│  │  ├─ stash.rs               # 暂存列表（模式B，JSONL）
│  │  └─ config.rs
│  ├─ engines/
│  │  ├─ mod.rs                 # AsrEngine trait
│  │  ├─ local.rs               # tinyasr
│  │  └─ cloud.rs               # OpenAI 兼容（可选扩展）
│  ├─ error.rs
│  └─ state.rs                  # AppState 组装
├─ models/                       # 模型清单（运行时按需下载，不入库）
│  └─ README.md                 # 模型下载说明
├─ assets/
│  └─ fonts/                    # 中文字体（嵌入，egui 默认不含中文）
├─ Cargo.toml
└─ README.md
```

---

## 7. 分阶段开发任务清单

### 阶段一：骨架与后台 ✅ 完成

1. egui (eframe) 脚手架：主窗口 + 托盘图标 + 单实例锁，`cargo run` 跑通
2. 托盘菜单（设置/暂存列表/引擎状态/退出）
3. ConfigService：配置文件读写 + 设置窗口表单
4. 日志与错误通道打通

### 阶段二：快捷键与采集 ✅ 完成

5. 全局快捷键注册（global-hotkey）+ 状态机（Idle/Listening/Recognizing），支持 toggle/hold 模式
6. AudioService：cpal 采集 + 设备自检 + 麦克风权限引导
7. 能量 VAD + 静音自动结束
8. 状态浮窗：聆听态 + 波形动画

### 阶段三：本地引擎跑通 ✅ 完成（tinyasr 0.1 crates.io 集成）

9. tinyasr 集成 spike：vendoring C API 或 cargo 依赖，验证流式接口与中文模型
10. 模型按需下载器（35MB，断点续传，首次启用本地引擎时触发）
11. 实时 partial 文本上屏（浮窗刷新）+ 二遍精修替换
12. TextInjector 焦点分流：模式A 实时注入（节流全选替换）/ 模式B 暂存
13. StashService：暂存列表（JSONL）+ 暂存窗口（查看/复制/删除）
14. 端到端验收：输入框内快捷键说话→实时出字；桌面任意处说话→暂存可复制，全程断网验证

### 阶段四：VAD 增强与打磨（进行中）

15. ✅ Silero VAD（tinyasr 内置）+ EOU 话轮结束检测自动收尾（p≥0.5）
16. ✅ 快捷键冲突检测提示（设置页红字）；语言切换/tinylid 留 v2
17. ✅ low_cpu 模式 + 模型懒加载（首次会话触发）

### 阶段五：可选扩展与发布

18. 云端引擎（可选扩展，默认关闭；开启时明确告知音频出网）
19. 打包：单 exe（release 优化，strip），图标与版本信息
20. 隐私说明、更新日志、README 完善

---

## 8. 风险与对策

| 风险 | 等级 | 对策 |
| --- | --- | --- |
| 文本注入对部分应用失效（游戏/终端） | 高 | 焦点检测归入模式B暂存，浮窗保留文本供复制；v2 评估 UIA 直写 |
| 全选替换覆盖输入框已有内容 | 高 | 设置页明示行为；`realtimeInject=false` 可降级为结束时一次性写入 |
| 中文 IME 干扰模拟键盘输入 | 高 | 不用逐字符模拟，统一剪贴板法（全选+粘贴） |
| egui 中文渲染缺字 | 中 | 嵌入中文字体（Noto Sans SC / 思源黑体子集化） |
| tinyasr API 未稳定（116 commits，新项目） | 高 | 阶段三第一步即 spike 验证；sherpa-onnx streaming zipformer 作为 Plan B 引擎实现 |
| 麦克风权限被系统隐私设置拦截 | 中 | 启动自检 + 引导文案；文档说明 Windows 设置路径 |
| 全局快捷键被其他程序占用 | 中 | 注册失败浮窗提示换键 |
| 本地模型首次下载体验 | 中 | 下载器带进度与断点续传；下载完成前快捷键给出「模型准备中」提示 |
| 常驻内存占用超标 | 低 | 引擎句柄懒加载：Idle 时释放本地模型 |

---

## 9. 演进方向（v2+）

- **UIAutomation 直写**：对 Office/浏览器部分控件免剪贴板注入，更干净
- **多语言自动识别**：接入 tinylid（4MiB，78 语言），中英混说自动切换
- **高精度本地模式**：sherpa-onnx streaming zipformer 作为可选引擎，中文 CER 更优
- **云端可选扩展**：默认关闭，开启时明确告知出网；支持 WebSocket 流式降低延迟
- **跨平台**：macOS/Linux（egui 跨平台；注入层需平台适配）
- **插件化引擎**：第三方引擎以 sidecar 进程接入（类似 Wox/Listary 生态）

---

## 附录：参考资料

- tinyasr：https://github.com/dkaraush/tinyasr （Apache-2.0）
- tinyasr 模型：https://huggingface.co/TelegramMessenger/TinyASR
- sherpa-onnx：https://github.com/k2-fsa/sherpa-onnx
- Tauri 2 文档：https://tauri.app/
- 知识库收录页：https://sogrey.wiki/zh/collection/research/model/tinyasr
