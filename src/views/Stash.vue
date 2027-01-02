<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

interface StashEntry {
  id: number;
  text: string;
  created_at: number;
}

const entries = ref<StashEntry[]>([]);

onMounted(async () => {
  await load();
});

async function load() {
  entries.value = await invoke<StashEntry[]>("get_stash");
}

async function copy(text: string) {
  await navigator.clipboard.writeText(text);
}

async function remove(id: number) {
  await invoke("remove_stash", { id });
  await load();
}
</script>

<template>
  <div class="glass stash">
    <h1>暂存列表</h1>
    <p class="dim">非输入组件聚焦时，实时转写文本暂存于此，可查看复制。</p>

    <div v-if="entries.length === 0" class="empty">（暂无）</div>
    <div v-for="e in entries" :key="e.id" class="entry">
      <div class="meta">{{ new Date(e.created_at * 1000).toLocaleString() }}</div>
      <div class="text">{{ e.text }}</div>
      <div class="actions">
        <button @click="copy(e.text)">复制</button>
        <button @click="remove(e.id)">删除</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.stash {
  padding: 20px;
  height: 100%;
  overflow-y: auto;
}
h1 {
  font-size: 18px;
  color: var(--accent);
}
.dim {
  color: var(--text-dim);
  font-size: 12px;
  margin: 6px 0 14px;
}
.empty {
  color: var(--text-dim);
  font-size: 13px;
}
.entry {
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 10px 12px;
  margin-bottom: 10px;
  background: rgba(255, 255, 255, 0.03);
}
.meta {
  font-size: 11px;
  color: var(--text-dim);
  margin-bottom: 4px;
}
.text {
  font-size: 13px;
  line-height: 1.5;
  color: var(--text);
  white-space: pre-wrap;
}
.actions {
  display: flex;
  gap: 8px;
  margin-top: 8px;
}
</style>
