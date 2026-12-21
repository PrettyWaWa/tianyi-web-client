<template>
  <div class="upload glass">
    <!-- 上传页：所有尺寸统一上下布局（顶部上传区 / 底部选项与任务） -->
    <div
      class="dropzone" :class="{ over: dragging }"
      @dragover.prevent="dragging = true"
      @dragleave="dragging = false"
      @drop.prevent="onDrop"
      @click="pickFiles"
    >
      <svg class="icon big" viewBox="0 0 24 24"><path d="M12 16V4m0 0 4 4m-4-4-4 4M4 20h16"/></svg>
      <p class="dz-title">拖放文件到此处，或点击选择</p>
      <p class="dz-sub">M2 将实现：浏览器分片直传天翼云盘 + MD5 秒传（文件流不经过本服务）</p>
      <input ref="inputRef" type="file" multiple hidden @change="onPick" />
    </div>

    <div class="options">
      <div class="opt-row">
        <span class="opt-label">目标位置</span>
        <span class="opt-value">个人云 / 当前目录（根目录）</span>
      </div>
      <div class="opt-row">
        <span class="opt-label">传输通道</span>
        <span class="opt-value">自动：浏览器直传优先，CORS 不通时降级本机中转</span>
      </div>
      <div class="opt-row">
        <span class="opt-label">秒传检测</span>
        <span class="opt-value">上传前计算 MD5，命中秒传立即完成</span>
      </div>
    </div>

    <div class="tasks">
      <div v-if="!tasks.length" class="empty">暂无上传任务</div>
      <div v-for="(t, i) in tasks" :key="i" class="task">
        <span class="tname">{{ t.name }}</span>
        <span class="tsize">{{ formatSize(t.size) }}</span>
        <span class="tstate">{{ t.state }}</span>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref } from 'vue'

const dragging = ref(false)
const tasks = ref([])
const inputRef = ref(null)

function pickFiles() { inputRef.value?.click() }
function onPick(e) { addTasks([...e.target.files]) }
function onDrop(e) {
  dragging.value = false
  addTasks([...e.dataTransfer.files])
}
function addTasks(files) {
  tasks.value.push(...files.map(f => ({ name: f.name, size: f.size, state: '待 M2 直传引擎' })))
}

function formatSize(n) {
  if (n >= 1 << 30) return (n / (1 << 30)).toFixed(1) + ' GB'
  if (n >= 1 << 20) return (n / (1 << 20)).toFixed(1) + ' MB'
  if (n >= 1 << 10) return (n / (1 << 10)).toFixed(1) + ' KB'
  return n + ' B'
}
</script>

<style scoped>
.upload { flex: 1; display: flex; flex-direction: column; padding: 16px; gap: 14px; overflow-y: auto; }
.dropzone {
  border: 1.5px dashed var(--glass-border);
  border-radius: var(--glass-radius);
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: 10px; padding: 46px 20px; cursor: pointer; transition: all 0.15s;
}
.dropzone.over { border-color: var(--accent); background: var(--accent-soft); }
.icon.big { width: 34px; height: 34px; color: var(--accent); }
.dz-title { font-size: 15px; }
.dz-sub { font-size: 12px; color: var(--fg-dim); }
.options { border-radius: var(--glass-radius); background: rgba(255,255,255,0.06); padding: 4px 16px; }
.opt-row { display: flex; padding: 10px 0; border-bottom: 1px solid rgba(255,255,255,0.08); font-size: 13px; }
.opt-row:last-child { border-bottom: none; }
.opt-label { width: 90px; color: var(--fg-dim); flex-shrink: 0; }
.opt-value { flex: 1; }
.tasks { flex: 1; border-radius: var(--glass-radius); background: rgba(255,255,255,0.06); padding: 6px 16px; }
.empty { color: var(--fg-dim); font-size: 13px; padding: 10px 0; text-align: center; }
.task { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-bottom: 1px solid rgba(255,255,255,0.08); font-size: 13px; }
.task:last-child { border-bottom: none; }
.tname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tsize { color: var(--fg-dim); flex-shrink: 0; }
.tstate { color: var(--accent); flex-shrink: 0; }
</style>
