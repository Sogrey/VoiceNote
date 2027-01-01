//! 麦克风音频采集（cpal 0.15）
//!
//! - 默认输入设备，16kHz 单声道 f32（tinyasr/流式引擎标准输入）
//! - 设备原生采样率非 16k 时线性重采样
//! - PCM 帧经 crossbeam 通道推送；stop() 发信号停采集
//! - 启动自检：设备缺失 / 权限拦截 → Mic 错误
//!
//! 线程模型：cpal Stream 非 Send，全部设备/流操作在采集线程内完成。

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};

use crate::error::{Result, VoiceNoteError};

/// 目标采样率
pub const TARGET_RATE: u32 = 16_000;

/// 音频服务（仅持有 stop 信号端，采集线程持有 stream）
pub struct AudioService {
    stop_tx: Option<Sender<()>>,
}

impl AudioService {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }

    /// 开始采集，返回帧接收端（设备/流在采集线程内创建）
    pub fn start(&mut self) -> Result<Receiver<Vec<f32>>> {
        if self.stop_tx.is_some() {
            return Err(VoiceNoteError::Audio("采集已在进行中".into()));
        }
        let (tx, rx) = bounded::<Vec<f32>>(64);
        let (stop_tx, stop_rx) = bounded::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::spawn(move || {
            if let Err(e) = run_capture(tx, stop_rx) {
                tracing::error!("采集线程退出: {e}");
            }
        });

        tracing::info!("麦克风采集已启动（16kHz mono f32）");
        Ok(rx)
    }

    /// 停止采集
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for AudioService {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 采集线程主体：设备打开 → 流构建 → 帧推送 → stop 信号后退出
fn run_capture(tx: Sender<Vec<f32>>, stop_rx: Receiver<()>) -> Result<()> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| VoiceNoteError::Mic("未找到默认麦克风设备".into()))?;

    let supported = device
        .default_input_config()
        .map_err(|e| VoiceNoteError::Mic(format!("无法获取输入设备配置: {e}")))?;

    if supported.sample_format() != SampleFormat::F32 || supported.channels() != 1 {
        return Err(VoiceNoteError::Mic(format!(
            "默认输入设备不支持单声道 F32（当前 {:?} / {} 声道），请更换麦克风",
            supported.sample_format(),
            supported.channels()
        )));
    }

    // 优先 16kHz；否则遍历支持配置找 16kHz mono F32，再否则用默认配置重采样
    let config: StreamConfig = if supported.sample_rate().0 == TARGET_RATE {
        supported.into()
    } else {
        let mut chosen: Option<cpal::SupportedStreamConfigRange> = None;
        if let Ok(ranges) = device.supported_input_configs() {
            for c in ranges {
                if c.channels() == 1 && c.sample_format() == SampleFormat::F32 {
                    chosen = Some(c);
                    break;
                }
            }
        }
        match chosen {
            Some(c) => c.with_sample_rate(cpal::SampleRate(TARGET_RATE)).into(),
            None => supported.into(),
        }
    };

    let ratio = config.sample_rate.0 as f32 / TARGET_RATE as f32;
    let tx_for_cb = tx;

    let stream = device
        .build_input_stream(
            &config,
            move |data: &[f32], _| {
                push_resampled(&tx_for_cb, data, ratio);
            },
            |_err| {},
            None,
        )
        .map_err(|e| VoiceNoteError::Mic(e.to_string()))?;

    stream
        .play()
        .map_err(|e| VoiceNoteError::Mic(e.to_string()))?;

    // 持有流直至 stop 信号
    let _stop = stop_rx.recv();
    tracing::info!("采集线程收到 stop，退出");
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
