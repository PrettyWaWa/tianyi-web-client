<template>
  <div class="shell">
    <!-- 桌面端：控制面板默认收起为图标侧栏，点击展开 -->
    <aside class="rail glass" :class="{ collapsed }">
      <button class="rail-toggle" :title="collapsed ? '展开' : '收起'" @click="collapsed = !collapsed">
        <svg class="icon" viewBox="0 0 24 24"><path d="M4 6h16M4 12h16M4 18h16"/></svg>
      </button>
      <nav class="rail-nav">
        <button
          v-for="v in views" :key="v.key"
          class="rail-item" :class="{ active: view === v.key }"
          :title="v.label" @click="view = v.key"
        >
          <svg class="icon" viewBox="0 0 24 24"><path :d="v.icon"/></svg>
          <span v-if="!collapsed" class="rail-label">{{ v.label }}</span>
        </button>
      </nav>
      <div class="rail-spacer"></div>
      <div class="rail-status" :title="auth.message">
        <span class="dot" :class="auth.logged_in ? 'ok' : 'warn'"></span>
        <span v-if="!collapsed" class="rail-label">{{ auth.logged_in ? '已连接' : '未登录' }}</span>
      </div>
    </aside>

    <main class="main">
      <FilesView v-if="view === 'files'" :auth="auth" />
      <UploadView v-else-if="view === 'upload'" />
      <SettingsView v-else :auth="auth" @refresh="loadAuth" />
    </main>
  </div>
</template>

<script setup>
import { onMounted, ref } from 'vue'
import { api } from './api'
import FilesView from './views/FilesView.vue'
import UploadView from './views/UploadView.vue'
import SettingsView from './views/SettingsView.vue'

const collapsed = ref(true)
const view = ref('files')
const auth = ref({
  logged_in: false,
  driver: '',
  message: '',
  driver_name: '',
  driver_transport: '',
  backend_url: '',
  login_storage: ''
})

const views = [
  { key: 'files', label: '文件', icon: 'M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z' },
  { key: 'upload', label: '上传', icon: 'M12 16V4m0 0 4 4m-4-4-4 4M4 20h16' },
  { key: 'settings', label: '设置', icon: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.5-2-3.4-2.3 1a7.4 7.4 0 0 0-2-1.2L14.6 3h-4l-.4 2.7a7.4 7.4 0 0 0-2 1.2l-2.3-1-2 3.4 2 1.5a7.4 7.4 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-1a7.4 7.4 0 0 0 2 1.2l.4 2.7h4l.4-2.7a7.4 7.4 0 0 0 2-1.2l2.3 1 2-3.4-2-1.5c.1-.4.1-.8.1-1.2Z' }
]

async function loadAuth() {
  try { auth.value = await api.authStatus() } catch { /* 后端未启动时静默 */ }
}
onMounted(loadAuth)
</script>

<style scoped>
.shell { display: flex; width: 100%; height: 100%; padding: 14px; gap: 14px; }
.rail { display: flex; flex-direction: column; width: 56px; padding: 10px 8px; gap: 8px; transition: width 0.2s; }
.rail:not(.collapsed) { width: 168px; }
.rail-toggle { border: none; background: transparent; align-self: flex-start; padding: 6px; }
.rail-nav { display: flex; flex-direction: column; gap: 6px; }
.rail-item { border: none; background: transparent; padding: 10px; border-radius: 12px; justify-content: flex-start; overflow: hidden; white-space: nowrap; }
.rail-item.active { background: var(--accent-soft); }
.rail-label { margin-left: 4px; font-size: 13px; }
.rail-spacer { flex: 1; }
.rail-status { display: flex; align-items: center; padding: 8px; font-size: 12px; color: var(--fg-dim); overflow: hidden; white-space: nowrap; }
.dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; margin-right: 6px; }
.dot.ok { background: #52d47f; box-shadow: 0 0 6px #52d47f; }
.dot.warn { background: #ffb84e; box-shadow: 0 0 6px #ffb84e; }
.main { flex: 1; min-width: 0; display: flex; }
</style>
