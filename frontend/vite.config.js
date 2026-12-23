import { cpSync, existsSync, statSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// 构建时把仓库根目录的 plugin-store/ 拷入 dist/plugin-store/，
// 使插件商店拥有同源内置镜像（不依赖 GitHub 可达）；dev 模式由后端代理提供。
function copyPluginStore() {
  return {
    name: 'copy-plugin-store',
    apply: 'build',
    closeBundle() {
      const src = fileURLToPath(new URL('../plugin-store', import.meta.url))
      const dest = fileURLToPath(new URL('./dist/plugin-store', import.meta.url))
      if (existsSync(src) && statSync(src).isDirectory()) {
        cpSync(src, dest, { recursive: true })
      }
    }
  }
}

export default defineConfig({
  plugins: [vue(), copyPluginStore()],
  server: {
    port: 5173,
    proxy: {
      '/api': 'http://localhost:8090',
      '/plugin-store': 'http://localhost:8090'
    }
  }
})
