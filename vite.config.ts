import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// Tauri 期望 dev server 在 1420 端口
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    // 前端产物输出到 dist（Tauri frontendDist）
    outDir: "dist",
  },
});
