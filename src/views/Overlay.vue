<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

// 会话状态（Rust 轮询任务推送）
const active = ref(false);
const text = ref("");
const level = ref(0);

// 波形：36 根柱的平滑值
const BARS = 36;
const bars = ref<number[]>(Array(BARS).fill(0));
const canvas = ref<HTMLCanvasElement | null>(null);

let unlisten: (() => void) | null = null;

onMounted(async () => {
  unlisten = await listen<{ active: boolean; text: string; level: number }>(
    "session",
    (e) => {
      active.value = e.payload.active;
      text.value = e.payload.text;
      level.value = e.payload.level;
      // 波形平滑：电平幂律 + 逐柱衰减
      const scaled = Math.pow(Math.min(e.payload.level / 32767, 1), 0.5);
      for (let i = 0; i < BARS; i++) {
        const target = scaled * (0.85 + 0.15 * Math.sin(i * 0.7));
        bars.value[i] = Math.max(bars.value[i] * 0.8 + target * 0.2, bars.value[i] * 0.92);
      }
    },
  );
});

onUnmounted(() => unlisten?.());

// Canvas 绘制：蓝青渐变柱、中线对称
watch(bars, draw, { deep: true });

// 转写文字多行自动滚动（最新在底）
const textpanel = ref<HTMLElement | null>(null);
watch(
  () => text.value,
  () => {
    requestAnimationFrame(() => {
      const el = textpanel.value;
      if (el) el.scrollTop = el.scrollHeight;
    });
  },
);

function draw() {
  const cv = canvas.value;
  if (!cv) return;
  const ctx = cv.getContext("2d");
  if (!ctx) return;
  const w = cv.width;
  const h = cv.height;
  ctx.clearRect(0, 0, w, h);
  const mid = h / 2;
  // 中线
  ctx.strokeStyle = "rgba(120,130,145,0.25)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, mid);
  ctx.lineTo(w, mid);
  ctx.stroke();
  // 柱
  const slot = w / BARS;
  const barW = Math.max(slot * 0.42, 1.5);
  for (let i = 0; i < BARS; i++) {
    const v = Math.min(bars.value[i], 1);
    const barH = Math.max(3, 76 * v);
    const x = i * slot + (slot - barW) / 2;
    // 蓝→青渐变
    const t = i / (BARS - 1);
    const r = Math.round(30 + t * 10);
    const g = Math.round(110 + t * 115);
    const b = Math.round(220 - t * 15);
    ctx.fillStyle = `rgba(${r},${g},${b},0.92)`;
    ctx.fillRect(x, mid - barH / 2, barW, barH);
  }
}

async function hideSelf() {
  await getCurrentWindow().hide();
}
async function endSession() {
  // 关闭 = 结束会话（写剪贴板）+ 隐藏浮窗
  await invoke("end_session");
}
</script>

<template>
  <div class="overlay" :class="{ active }">
    <!-- 标题栏 -->
    <div class="titlebar">
      <span class="title">实时录音转写</span>
      <span class="controls">
        <button class="winbtn" title="隐藏" @click="hideSelf">—</button>
        <button class="winbtn close" title="结束聆听" @click="endSession">✕</button>
      </span>
    </div>

    <!-- 计时行 -->
    <div class="timer">
      <span class="dot" v-if="active"></span>
      <span class="status" v-if="active">聆听中…（再按一次结束）</span>
      <span class="status idle" v-else>待命中 — 按下快捷键开始聆听</span>
    </div>

    <!-- 文字面板（多行，自动滚动，最新在底） -->
    <div class="textpanel" ref="textpanel">
      <div class="text">{{ text || "（等待语音…）" }}</div>
      <div class="recognizing" v-if="active">正在识别…</div>
    </div>

    <!-- 波形区（底部，两行文字高度） -->
    <div class="wave">
      <canvas ref="canvas" width="312" height="40"></canvas>
      <div class="cursor"></div>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 10px;
  gap: 8px;
  /* 毛玻璃：WebView2 backdrop-filter 真实模糊 */
  background: rgba(16, 16, 20, 0.55);
  backdrop-filter: blur(20px) saturate(150%);
  -webkit-backdrop-filter: blur(20px) saturate(150%);
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: 14px;
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
  user-select: none;
}
.titlebar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  height: 24px;
}
.title {
  font-size: 13px;
  font-weight: 600;
  color: #d8dce2;
}
.controls {
  display: flex;
  gap: 6px;
}
.winbtn {
  width: 20px;
  height: 18px;
  padding: 0;
  font-size: 11px;
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.08);
}
.winbtn.close:hover {
  background: rgba(235, 60, 60, 0.35);
  color: #fff;
}
.timer {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  height: 18px;
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: #eb3c3c;
  box-shadow: 0 0 6px rgba(235, 60, 60, 0.8);
  animation: pulse 1.4s ease-in-out infinite;
}
@keyframes pulse {
  0%,
  100% {
    opacity: 1;
  }
  50% {
    opacity: 0.4;
  }
}
.status {
  color: var(--accent);
}
.status.idle {
  color: var(--text-dim);
}
.wave {
  position: relative;
  height: 40px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 10px;
  overflow: hidden;
  background: rgba(0, 0, 0, 0.25);
}
canvas {
  width: 100%;
  height: 100%;
  display: block;
}
.cursor {
  position: absolute;
  left: 50%;
  top: 0;
  bottom: 0;
  width: 1px;
  background: rgba(235, 76, 76, 0.9);
  box-shadow: 0 0 4px rgba(235, 76, 76, 0.6);
}
.textpanel {
  flex: 1;
  border-radius: 10px;
  background: rgba(10, 12, 16, 0.5);
  border: 1px solid rgba(255, 255, 255, 0.08);
  padding: 10px 12px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
}
.text {
  flex: 1;
  font-size: 13px;
  line-height: 1.55;
  color: #e6e8ec;
  white-space: pre-wrap;
  word-break: break-all;
}
.recognizing {
  font-size: 11px;
  color: #5ac8dc;
  margin-top: 4px;
}
</style>
