# 本地 ASR 模型

语笺默认使用 **tinyasr**（Telegram 出品，Apache-2.0）作为本地识别引擎，**音频全程不出网**。

## 模型下载

首次启用本地引擎时，程序自动下载中文简体模型（约 35.5MB）到：

```
%APPDATA%\VoiceNote\models\
```

- 下载器带进度显示与断点续传
- 下载完成前按下快捷键会提示「模型准备中」
- 模型不内置进安装包，保持安装器轻量

## 模型来源

- 引擎：https://github.com/dkaraush/tinyasr
- 模型库：https://huggingface.co/TelegramMessenger/TinyASR
- 中文简体模型：35.5 MiB（INT4 量化 Zipformer，流式 + 二遍精修）

## 备选引擎

- **sherpa-onnx streaming zipformer**：中文准确率更优（CER ~4.2，AISHELL-1），模型更大，作为「高精度本地模式」v2 扩展位。

> AI生成
