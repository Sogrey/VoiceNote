<script setup lang="ts">
import { computed } from "vue";
import Settings from "./views/Settings.vue";
import Overlay from "./views/Overlay.vue";
import Stash from "./views/Stash.vue";

// hash 路由：#/settings（设置）/#/overlay（浮窗）/#/stash（暂存）
const route = computed(() => window.location.hash.replace("#/", "") || "settings");
</script>

<template>
  <Settings v-if="route === 'settings'" />
  <Overlay v-else-if="route === 'overlay'" />
  <Stash v-else-if="route === 'stash'" />
</template>
