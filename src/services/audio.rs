//! 麦克风 / 系统声音采集
//!
//! - 麦克风（cpal）：16kHz 单声道 f32；设备原生格式非 16k/单声道时
//!   自动重采样 + 多声道降混为单声道
//! - 系统声音（WASAPI loopback）：录电脑播放的声音（无麦场景，如放视频）
//!
//! 线程模型：采集线程持有流；stop() 发信号后退出。

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use windows::core::GUID;
use windows::Win32::Media::Audio::{
    IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

use crate::error::{Result, VoiceNoteError};

/// 目标采样率
pub const TARGET_RATE: u32 = 16_000;

/// 采集模式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    /// 麦克风
    Mic,
    /// 系统声音（loopback）
    System,
}

impl CaptureMode {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "mic" | "microphone" => Ok(CaptureMode::Mic),
            "system" | "loopback" | "系统" => Ok(CaptureMode::System),
            other => Err(VoiceNoteError::Config(format!(
                "未知采集模式: {other}（mic / system）"
            ))),
        }
    }
}

/// 音频服务（仅持有 stop 信号端，采集线程持有流）
pub struct AudioService {
    stop_tx: Option<Sender<()>>,
}

impl AudioService {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }

    /// 开始采集，返回帧接收端
    pub fn start(&mut self, mode: CaptureMode) -> Result<Receiver<Vec<f32>>> {
        // 状态复位：上次采集线程异常退出时也清掉旧信号
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        let (tx, rx) = bounded::<Vec<f32>>(64);
        let (stop_tx, stop_rx) = bounded::<()>(1);
        self.stop_tx = Some(stop_tx);

        let mode_label = match mode {
            CaptureMode::Mic => "麦克风",
            CaptureMode::System => "系统声音 loopback",
        };
        let thread_name = format!("voicenote-capture-{mode_label}");
        std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                let result = match mode {
                    CaptureMode::Mic => run_mic_capture(tx, stop_rx),
                    CaptureMode::System => unsafe { run_loopback_capture(tx, stop_rx) },
                };
                if let Err(e) = result {
                    tracing::error!("采集线程退出: {e}");
                }
            })
            .map_err(|e| VoiceNoteError::Audio(e.to_string()))?;

        tracing::info!("音频采集已启动（{mode_label}）");
        Ok(rx)
    }

    /// 停止采集
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Default for AudioService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AudioService {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 麦克风采集（cpal）：多声道降混 + 重采样兜底
fn run_mic_capture(tx: Sender<Vec<f32>>, stop_rx: Receiver<()>) -> Result<()> {
    let host = cpal::default_host();
    let Some(device) = host.default_input_device() else {
        crate::services::debuglog::log("mic: no default input device");
        return Err(VoiceNoteError::Mic("未找到默认麦克风设备".into()));
    };
    tracing::info!("麦克风设备: {}", device.name().unwrap_or_default());
    let supported = device
        .default_input_config()
        .map_err(|e| VoiceNoteError::Mic(format!("无法获取输入设备配置: {e}")))?;

    // 不强求 16kHz mono F32：任意配置都接受，回调内降混 + 重采样
    let config: StreamConfig = supported.into();
    let (rate, channels) = (config.sample_rate.0, config.channels);
    let ratio = rate as f32 / TARGET_RATE as f32;

    let tx_for_cb = tx;
    let stream = device
        .build_input_stream(
            &config,
            move |data: &[f32], _| {
                let mono_samples: Vec<f32> = if channels > 1 {
                    let n = data.len() / channels as usize;
                    (0..n)
                        .map(|i| {
                            let s: f32 = data[i * channels as usize..][..channels as usize]
                                .iter()
                                .sum();
                            s / channels as f32
                        })
                        .collect()
                } else {
                    data.to_vec()
                };
                push_resampled(&tx_for_cb, &mono_samples, ratio);
            },
            |_err| {},
            None,
        )
        .map_err(|e| VoiceNoteError::Mic(e.to_string()))?;

    stream
        .play()
        .map_err(|e| VoiceNoteError::Mic(e.to_string()))?;

    let _stop = stop_rx.recv();
    tracing::info!("麦克风采集线程退出");
    Ok(())
}

/// 线性重采样并推送（ratio = 源率/目标率）
fn push_resampled(tx: &Sender<Vec<f32>>, samples: &[f32], ratio: f32) {
    if (ratio - 1.0).abs() < 1e-6 {
        if !samples.is_empty() {
            let _ = tx.send(samples.to_vec());
        }
        return;
    }
    let out_len = ((samples.len() as f32) / ratio).round() as usize;
    if out_len == 0 {
        return;
    }
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f32 * ratio;
        let i0 = src_pos as usize;
        let i1 = (i0 + 1).min(samples.len().saturating_sub(1));
        let frac = src_pos - i0 as f32;
        let s0 = samples.get(i0).copied().unwrap_or(0.0);
        let s1 = samples.get(i1).copied().unwrap_or(s0);
        out.push(s0 + (s1 - s0) * frac);
    }
    let _ = tx.send(out);
}

/// 系统声音采集（WASAPI loopback）：录电脑播放的声音
///
/// COM 流程（windows 0.58 safe wrapper）：
/// IMMDeviceEnumerator → 默认渲染设备 → IAudioClient（LOOPBACK）
/// → IAudioCaptureClient → 取缓冲。
unsafe fn run_loopback_capture(tx: Sender<Vec<f32>>, stop_rx: Receiver<()>) -> Result<()> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        EDataFlow, ERole, AUDCLNT_SHAREMODE, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };

    // CLSID_MMDeviceEnumerator / IID_IMMDeviceEnumerator
    let clsid = GUID::from_values(
        0xBCDE0395,
        0xE52F,
        0x467C,
        [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    );
    let enumerator = CoCreateInstance::<_, IMMDeviceEnumerator>(&clsid, None, CLSCTX_ALL)
        .map_err(|e| VoiceNoteError::Audio(format!("CoCreateInstance 失败: {e}")))?;

    // 默认渲染设备（eRender, eConsole）
    let device = enumerator
        .GetDefaultAudioEndpoint(EDataFlow(0), ERole(0))
        .map_err(|e| VoiceNoteError::Audio(format!("GetDefaultAudioEndpoint 失败: {e}")))?;

    // Activate IAudioClient
    // Activate IAudioClient（泛型式，返回接口实例）
    let client = device
        .Activate::<IAudioClient>(CLSCTX_ALL, None)
        .map_err(|e| VoiceNoteError::Audio(format!("Activate 失败: {e}")))?;

    // 混合格式（通常 48kHz 立体声 float）
    let mix_format = client
        .GetMixFormat()
        .map_err(|e| VoiceNoteError::Audio(format!("GetMixFormat 失败: {e}")))?;
    let fmt = &*mix_format;
    let rate = fmt.nSamplesPerSec;
    let channels = fmt.nChannels as usize;
    let bits = fmt.wBitsPerSample;
    tracing::info!("loopback 混合格式: {rate}Hz {channels}ch {bits}bit");

    // Initialize（共享模式 + loopback）
    client
        .Initialize(
            AUDCLNT_SHAREMODE(0),
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            0,
            0,
            mix_format as *const _,
            None,
        )
        .map_err(|e| VoiceNoteError::Audio(format!("Initialize 失败: {e}")))?;

    // GetService → IAudioCaptureClient
    let capture = client
        .GetService::<IAudioCaptureClient>()
        .map_err(|e| VoiceNoteError::Audio(format!("GetService 失败: {e}")))?;
    client
        .Start()
        .map_err(|e| VoiceNoteError::Audio(format!("Start 失败: {e}")))?;

    let ratio = rate as f32 / TARGET_RATE as f32;
    let tx_for_cb = tx;
    loop {
        // stop 信号
        if stop_rx.try_recv().is_ok() {
            break;
        }
        // 捕获一帧
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut frames: u32 = 0;
        let mut flags: u32 = 0;
        let mut pos1: u64 = 0;
        let mut pos2: u64 = 0;
        capture
            .GetBuffer(
                &mut data,
                &mut frames,
                &mut flags,
                Some(&mut pos1),
                Some(&mut pos2),
            )
            .map_err(|e| VoiceNoteError::Audio(format!("GetBuffer 失败: {e}")))?;
        if frames == 0 {
            continue;
        }
        // 解析 PCM（float32 或 16bit）
        let mono: Vec<f32> = if bits == 32 {
            let floats = unsafe {
                std::slice::from_raw_parts(data as *const f32, frames as usize * channels)
            };
            downmix(floats, channels)
        } else {
            let n = frames as usize * channels;
            let raw = unsafe { std::slice::from_raw_parts(data, n * 2) };
            let pcm: Vec<f32> = (0..n)
                .map(|i| {
                    let v = i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]);
                    v as f32 / 32768.0
                })
                .collect();
            downmix(&pcm, channels)
        };
        capture
            .ReleaseBuffer(frames)
            .map_err(|e| VoiceNoteError::Audio(format!("ReleaseBuffer 失败: {e}")))?;
        push_resampled(&tx_for_cb, &mono, ratio);
    }

    let _ = client.Stop();
    Ok(())
}
/// 多声道降混为单声道
fn downmix(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    let n = samples.len() / channels;
    (0..n)
        .map(|i| {
            let s: f32 = samples[i * channels..][..channels].iter().sum();
            s / channels as f32
        })
        .collect()
}
