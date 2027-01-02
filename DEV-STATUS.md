# 语笺 VoiceNote — 开发状态记录

> 记录时间：2027-01-02 · 状态：**暂停开发**（用户决定，待 UI 与卡死问题解决后继续）
> 分支：`dev`（常态化开发）/ `main`（发版）· 远端：`git@github.com:Sogrey/VoiceNote.git`

---

## 1. 项目定位

静默后台语音输入工具：常驻托盘 → 快捷键唤起 → 实时语音转文字 → 输出到光标处（输入框注入 / 暂存列表 + 剪贴板）。**本地识别（tinyasr），不出网。**

- 技术栈：egui (eframe) 0.29 + Rust，纯 Rust 全链路（cpal 音频 / Win32 交互 / tinyasr 引擎）
- 引擎：tinyasr（vendoring Apache-2.0 源码自编译，绕开 crates.io GPL 元数据），中文 zh-Hans 流式 + 二遍精修
- 单 exe ~4.5MB，无原生依赖

## 2. 已实现且验证可用的功能 ✅

| 功能 | 状态 | 说明 |
| --- | --- | --- |
| 全局快捷键 | ✅ | Win32 RegisterHotKey 自实现（global-hotkey 0.7 不支持右 Ctrl）；toggle / hold 模式；hold 松开 3 帧防抖 |
| 音频采集 | ✅ | 麦克风（cpal，任意格式降混+重采样）/ 系统声音（WASAPI loopback，无麦场景） |
| 实时转写 | ✅ | tinyasr 流式 partial 实时上屏，二遍精修后台线程；放视频转写质量已真机验证 |
| 文本输出 | ✅ | 模式A 剪贴板注入（仅 Ctrl+V，不全选）；模式B 暂存列表 + 剪贴板 |
| 托盘 | ✅ | 图标聆听波形动画、菜单（开始/结束聆听切换、设置、暂存、退出）、单实例锁 |
| 会话控制 | ✅ | 静音时段不自动结束（仅手动/时长上限）；菜单事件 500ms 防抖 |
| 退出 | ✅ | 托盘退出走 process::exit（Win32 消息对隐藏窗口不可靠） |
| CI/CD | ✅ | fmt/clippy/test 门禁 + release 自动 tag + GitHub Release |

## 3. 已知未解决问题 ⚠️（暂停时的遗留）

### 3.1 「停止聆听」后程序卡死（最高优先级）
- 现象：点菜单「结束聆听」后程序卡死（用户复测仍卡）
- 已修但未根治：arboard 剪贴板写入已从 UI 线程移入后台线程（`finish_async` 内）——
  但用户反馈仍卡。**下一步排查方向**：
  1. 后台线程 `asr.finish()` 二遍精修是否持锁/阻塞（与采集泵线程抢 `inner` 锁？）
  2. `InjectorService::inject_final`（模式A）在后台线程模拟 Ctrl+V 是否有副作用
  3. 用日志时间戳定位：`menu: session finish` 之后到 `quit` 之间 UI 心跳是否停
- 诊断工具已就绪：debug.log 记录 menu/session/clipboard 全链路时间戳

### 3.2 浮窗 UI 丑（用户多次反馈）
- 现状：波形柱「两侧高中间低」的静态正弦图案（电平低时 `0.6+0.4*sin` 调制主导），
  波形区下方大面积空白，文字面板排版拥挤
- 期望：音乐播放器风格——等宽细柱、**动态跟随音量**（静默时低、说话时高且乱）、
  峰值归一化；毛玻璃文字层；布局紧凑
- 待办：波形绘制去掉固定正弦调制（或仅作微差），纯电平驱动；区域利用重排

### 3.3 设置窗显示不稳定
- 现状：`move_window_onscreen` 已加 HWND_TOPMOST + SetForegroundWindow，
  托盘左键单击也可打开；用户反馈仍偶发不显示
- 待办：复现时查 debug.log 的 `main window move OK/FAILED`；考虑 egui 内置
  窗口显隐（Visible 命令在部分场景有效）替代 Win32 移动

### 3.4 其他遗留
- 菜单事件通道（muda）重复投递 2-3 次——已加 500ms 防抖，但根因未除
- 托盘图标 RGBA 像素风生成代码可读性差，可重构
- 设置页「采集源/模式」等表单未接实时生效验证

## 4. 关键架构与踩坑备忘（继续开发必读）

```
src/
├─ main.rs        入口：单实例锁（端口 7878）+ 字体加载 + eframe
├─ app.rs        UI 调度：tick / 托盘轮询 / 主窗口屏外移动 / 浮窗 viewport
├─ services/
│  ├─ hotkey.rs   Win32 RegisterHotKey（消息窗口线程，hold 轮询 GetAsyncKeyState）
│  ├─ audio.rs    cpal 麦克风 + WASAPI loopback（16k mono f32 输出）
│  ├─ session.rs  会话状态机（锁纪律：每处只拿一次！run_start 接收已持锁 guard）
│  ├─ model.rs    模型下载（hf-mirror 优先）+ load_tinyasr
│  ├─ injector.rs  焦点检测 + 剪贴板注入（仅 Ctrl+V）
│  ├─ tray.rs     托盘（菜单随聆听态切换文案；图标 RGBA 生成）
│  ├─ win32.rs    窗口查找/显隐/屏外移动/置顶（FindWindowW + EnumWindows PID 兜底）
│  └─ stash.rs    JSONL 暂存列表
├─ engines/local.rs  tinyasr 引擎（unsafe Send/Sync 断言：clock=None 前提）
└─ ui/            settings.rs / overlay.rs（浮窗）/ stash_view.rs
```

**血泪教训（按时间序）**：
1. eframe 0.29 根窗口创建即隐藏 → 视口命令失效；隐藏窗口收不到重绘 → update() 停摆
   （主循环冻结元凶）→ 改「移到屏外」保持可见
2. parking_lot 锁不可重入：`on_hotkey_pressed` 持锁后调 `start_inner` 重入 → 全应用死锁
3. egui/winit 与 Win32 混用：Visible/Close 命令实测不可靠，窗口操作用 Win32 直达
4. global-hotkey 0.7 无 ControlRight（右 Ctrl）→ 自实现 RegisterHotKey
5. WASAPI loopback COM 接口签名与直觉不同（返回值式非出参式；GUID::from_values）
6. arboard 在 UI 线程 → OpenClipboard 阻塞卡死；WNDCLASSEXW.cbSize 必须显式设置
7. muda 菜单事件重复投递 → 防抖；hold 模式 GetAsyncKeyState 单帧抖动 → 3 帧确认

## 5. 环境与产物

- 本机：`CARGO_TARGET_DIR=D:\Programs\rust\target`，release 产物复制为项目根 `voicenote2.exe`
- 模型：`%APPDATA%\VoiceNote\models\`（zh.tzf 47.5MB + VAD + tinypar，已预置）
- 配置：`%APPDATA%\VoiceNote\config.json`（当前：Ctrl+Shift+L / hold / system 采集）
- 日志：`%APPDATA%\VoiceNote\debug.log`（全链路时间戳，诊断首选）
- vendor：tinyasr 源码在 `vendor/tinyasr`（gitee 镜像 Sogrey/tinyasr，不入库）

## 6. 下一步建议（恢复开发时）

1. **先修卡死**：日志定位 `menu: session finish` 后心跳是否停 → 查后台精修线程锁
2. **再修 UI**：波形纯电平驱动 + 紧凑布局（用户已三次反馈）
3. 设置窗稳定性复测
4. 以上稳定后：发版 v0.2.0（dev → main → tag → CI release）

## 7. Git 与发布流程

- Conventional Commits（type/scope 英文，subject 中文，「——」分隔）
- dev 攒批 → `chore(release): vX.Y.Z` → 合并 main → push（CI 自动打 tag + Release）
- 发版推送前须用户确认

> AI生成
