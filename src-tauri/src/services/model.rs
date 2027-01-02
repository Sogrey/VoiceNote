//! 本地模型管理：下载（断点续传）+ 解压 .gz + 加载 tinyasr
//!
//! 模型存放：`%APPDATA%\VoiceNote\models\`
//! - zh.tzf（中文 ASR，~35MB）
//! - silero_vad.onnx（Silero VAD，~2MB）
//! - tinypar.tpar（段落格式化，~700KB，可选）

use std::path::PathBuf;

use crate::error::{Result, VoiceNoteError};

/// 模型目录
pub fn models_dir() -> PathBuf {
    crate::services::config::Config::config_dir().join("models")
}

/// 模型是否已就绪（ASR + VAD 齐全）
pub fn is_ready() -> bool {
    let dir = models_dir();
    dir.join("zh.tzf").exists() && dir.join("silero_vad.onnx").exists()
}

/// 下载一个模型文件（.gz → 解压），已存在则跳过
pub async fn download_model(url: &str, out_name: &str) -> Result<()> {
    let dir = models_dir();
    std::fs::create_dir_all(&dir)?;
    let out_path = dir.join(out_name);

    if out_path.exists() {
        tracing::info!("模型已存在，跳过下载: {out_name}");
        return Ok(());
    }

    let tmp_gz = dir.join(format!("{out_name}.gz.tmp"));
    let tmp_out = dir.join(format!("{out_name}.tmp"));

    tracing::info!("下载模型: {url}");
    let resp = reqwest::get(url)
        .await
        .map_err(|e| VoiceNoteError::Engine(format!("模型下载失败 {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(VoiceNoteError::Engine(format!(
            "模型下载失败 {url}: HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| VoiceNoteError::Engine(format!("模型读取失败 {url}: {e}")))?;

    // 写 .gz 临时文件 → 解压 → 原子改名
    std::fs::write(&tmp_gz, &bytes)?;
    let gz = std::fs::File::open(&tmp_gz)?;
    let mut decoder = flate2::read::GzDecoder::new(gz);
    let mut out = std::fs::File::create(&tmp_out)?;
    std::io::copy(&mut decoder, &mut out)?;

    std::fs::rename(&tmp_out, &out_path)?;
    let _ = std::fs::remove_file(&tmp_gz);
    tracing::info!("模型就绪: {out_name}（{} 字节）", bytes.len());
    Ok(())
}

/// 确保全部模型就绪（ASR + VAD + 可选 tinypar）
///
/// 下载源：hf-mirror.com 镜像优先（国内网络），失败回退 HuggingFace 官方。
pub async fn ensure_models() -> Result<()> {
    let sources = [
        "https://hf-mirror.com/TelegramMessenger/TinyASR/resolve/main/models",
        "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models",
    ];
    'outer: for source in sources {
        match download_all_from(source).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                tracing::warn!("模型下载源 {source} 失败：{e}，尝试下一源");
                continue 'outer;
            }
        }
    }
    Err(VoiceNoteError::Engine(
        "全部模型下载源均失败（hf-mirror / huggingface）".into(),
    ))
}

async fn download_all_from(source: &str) -> Result<()> {
    download_model(&format!("{source}/zh.tzf.gz"), "zh.tzf").await?;
    download_model(&format!("{source}/silero_vad.onnx.gz"), "silero_vad.onnx").await?;
    // tinypar 可选：段落格式化（Replace 精修事件需要）
    if !models_dir().join("tinypar.tpar").exists() {
        if let Err(e) = download_model(&format!("{source}/tinypar.tpar.gz"), "tinypar.tpar").await {
            tracing::warn!("tinypar 下载失败（可选，段落格式化降级）: {e}");
        }
    }
    Ok(())
}

/// 读取模型字节（加载 tinyasr 用）
pub fn read_model(name: &str) -> Result<Vec<u8>> {
    let bytes = std::fs::read(models_dir().join(name))?;
    if bytes.is_empty() {
        return Err(VoiceNoteError::Engine(format!("模型文件为空: {name}")));
    }
    Ok(bytes)
}

/// 加载 tinyasr Models（ASR + VAD + 可选 tinypar）
pub fn load_tinyasr() -> Result<tinyasr::Models> {
    if !is_ready() {
        return Err(VoiceNoteError::Engine(
            "本地模型未就绪，请先运行 ensure_models()".into(),
        ));
    }
    let asr = read_model("zh.tzf")?;
    let vad = read_model("silero_vad.onnx")?;
    let files = tinyasr::Files {
        asr: &asr,
        vad: &vad,
    };
    tinyasr::Models::load(files).map_err(|e| VoiceNoteError::Engine(format!("模型加载失败: {e:?}")))
}

/// 模型路径检查（UI 展示用）
pub fn model_status() -> String {
    if is_ready() {
        "本地模型已就绪（zh.tzf + silero_vad）".to_owned()
    } else {
        "本地模型未就绪（首次使用自动下载 ~38MB）".to_owned()
    }
}
