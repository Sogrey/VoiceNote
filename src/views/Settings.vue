<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

// 配置表单（与 Rust Config 字段对齐）
const config = reactive({
  global_hotkey: "",
  engine: "local",
  language: "zh-CN",
  auto_paste: true,
  realtime_inject: true,
  hotkey_mode: "toggle",
  capture: "mic",
  vad: { silence_timeout_ms: 1500, max_duration_ms: 60000 },
});

const hotkeyError = ref("");
const saved = ref(false);

onMounted(async () => {
  const c = await invoke<any>("get_config");
  Object.assign(config, c);
});

async function save() {
  saved.value = true;
  await invoke("save_config", { config });
  setTimeout(() => (saved.value = false), 2000);
}

const modeLabel = (v: string) =>
  v === "hold" ? "按住说话，松开结束" : "按下开始，再按结束";
</script>

<template>
  <div class="glass settings">
    <h1>语笺 VoiceNote</h1>
    <p class="dim">静默后台待命，一键唤起，语音化作纸上文字。</p>

    <section>
      <h2>快捷键</h2>
      <label>组合键（点击录制后直接按下）</label>
      <input v-model="config.global_hotkey" placeholder="如 RCtrl / Ctrl+Shift+V" />
      <label>模式</label>
      <select v-model="config.hotkey_mode">
        <option value="toggle">{{ modeLabel("toggle") }}</option>
        <option value="hold">{{ modeLabel("hold") }}</option>
      </select>
    </section>

    <section>
      <h2>采集源</h2>
      <label>音频来源</label>
      <select v-model="config.capture">
        <option value="mic">麦克风</option>
        <option value="system">系统声音（录电脑播放，无麦场景）</option>
      </select>
      <label>识别语言</label>
      <select v-model="config.language">
        <option value="zh-CN">中文</option>
      </select>
    </section>

    <section>
      <h2>输出</h2>
      <label class="row">
        <input type="checkbox" v-model="config.realtime_inject" /> 输入框聚焦时实时写入
      </label>
      <label class="row">
        <input type="checkbox" v-model="config.auto_paste" /> 结束时自动粘贴
      </label>
    </section>

    <section>
      <h2>VAD（语音活动检测）</h2>
      <label>静音超时（ms）</label>
      <input type="number" v-model.number="config.vad.silence_timeout_ms" min="500" max="5000" step="100" />
      <label>单次时长上限（ms）</label>
      <input type="number" v-model.number="config.vad.max_duration_ms" min="10000" max="120000" step="1000" />
    </section>

    <button class="primary" @click="save">保存配置</button>
    <span v-if="saved" class="ok">已保存并即时生效</span>
    <span v-if="hotkeyError" class="err">{{ hotkeyError }}</span>
  </div>
</template>

<style scoped>
.settings {
  padding: 20px;
  height: 100%;
  overflow-y: auto;
}
h1 {
  font-size: 20px;
  color: var(--accent);
}
h2 {
  font-size: 14px;
  color: var(--text-dim);
  margin: 16px 0 8px;
}
section {
  margin-bottom: 12px;
}
label {
  display: block;
  font-size: 12px;
  color: var(--text-dim);
  margin: 8px 0 4px;
}
label.row {
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
}
input,
select {
  width: 100%;
  padding: 7px 10px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: rgba(255, 255, 255, 0.06);
  color: var(--text);
  font-family: inherit;
  font-size: 13px;
}
button {
  margin-top: 8px;
}
.ok {
  margin-left: 12px;
  color: #7ee787;
  font-size: 12px;
}
.err {
  margin-left: 12px;
  color: var(--danger);
  font-size: 12px;
}
.dim {
  color: var(--text-dim);
  font-size: 12px;
}
</style>
