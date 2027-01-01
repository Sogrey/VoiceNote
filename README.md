# 语笺 VoiceNote

> 静默后台待命，一键唤起，语音化作纸上文字。

轻量桌面语音输入工具：常驻系统托盘，按下全局快捷键开始聆听，实时将语音转为文字并输出——输入框聚焦时直接注入输入框；非输入组件聚焦时暂存到列表，可查看复制。**本地识别，不出网。**

## 特性

- 后台静默运行（托盘常驻，内存 ~30MB）
- 全局快捷键唤起（toggle / hold 两种模式）
- 实时语音转写（本地 tinyasr，流式 + 二遍精修）
- 焦点分流输出：输入框 → 实时注入；其他窗口 → 暂存列表
- 可插拔引擎：本地（默认）/ 云端可选扩展

## 技术栈

- egui (eframe) + Rust，纯 Rust 全链路，无 WebView
- cpal 音频采集 / tinyasr 本地识别 / arboard + enigo 文本注入

## 开发

```bash
# 首次：拉取 vendored 引擎源码（tinyasr，Apache-2.0，Gitee 镜像）
git clone --depth 1 https://gitee.com/Sogrey/tinyasr.git vendor/tinyasr

cargo run            # 开发运行
cargo check          # 静态检查
cargo build --release # 发布构建（单 exe，strip + LTO）
```

设计文档：[docs/DESIGN.md](docs/DESIGN.md)

## 开发流程（Git 工作流）

- **`dev` 分支**：常态化开发，攒批提交（Conventional Commits：type/scope 英文，subject 中文，长破折号「——」分隔）
- **`main` 分支**：发版分支；dev 攒批到更新程度时，在 dev 上 `chore(release): vX.Y.Z` → 合并 dev 到 main
- **发布**：推送 main 时 GitHub Actions 自动打 tag（版本号取自 Cargo.toml）并构建发布 Release（单 exe）
- **CI**：push 到 dev 或 PR 自动跑 fmt / clippy / test

## 许可证

MIT

> AI生成
