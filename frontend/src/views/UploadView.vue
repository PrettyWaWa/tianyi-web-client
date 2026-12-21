<template>
  <div class="page-body upload">
    <p class="lede">把文件放进个人云，当前目标位置为根目录。</p>

    <!-- 上传页：所有尺寸统一上下布局（顶部拖放区 / 下方选项与队列） -->
    <div
      class="drop" :class="{ over: dragging }"
      role="button" tabindex="0"
      aria-label="选择或拖放文件"
      @dragover.prevent="dragging = true"
      @dragleave="dragging = false"
      @drop.prevent="onDrop"
      @click="pickFiles"
      @keydown.enter.prevent="pickFiles"
      @keydown.space.prevent="pickFiles"
    >
      <span class="drop-icon">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 16V4m0 0 4 4m-4-4-4 4M4 20h16" /></svg>
      </span>
      <p class="drop-title">把文件拖到这里</p>
      <p class="drop-sub">或点击选择文件，可一次添加多个</p>
      <input ref="inputRef" type="file" multiple hidden @change="onPick" />
    </div>

    <div class="specs">
      <div class="spec">
        <span class="k">目标位置</span>
        <span class="v">个人云 · 根目录</span>
      </div>
      <div class="spec">
        <span class="k">传输方式</span>
        <span class="v">浏览器直传优先，失败时自动中转</span>
      </div>
      <div class="spec">
        <span class="k">秒传检测</span>
        <span class="v">上传前校验文件 MD5</span>
      </div>
      <div class="spec">
        <span class="k">可用空间</span>
        <span class="v num">{{ freeText }}</span>
      </div>
    </div>

    <section class="queue">
      <div class="queue-head">
        <div class="queue-title">
          <h2>上传队列</h2>
          <span v-if="tasks.length" class="queue-count">{{ tasks.length }} 个文件</span>
        </div>
        <button v-if="tasks.length" type="button" class="ghost clear" @click="tasks = []">清空</button>
      </div>

      <div v-if="!tasks.length" class="empty">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7.5 12 4l8 3.5-8 3.5-8-3.5Zm0 0V16l8 4 8-4V7.5M12 11v9" /></svg>
        <div>
          <p class="empty-title">队列是空的</p>
          <p class="empty-sub">添加文件后会出现在这里</p>
        </div>
      </div>

      <ul v-else class="task-list">
        <li v-for="t in tasks" :key="t.id" class="task">
          <svg class="ticon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M13.5 3H6.5A2.5 2.5 0 0 0 4 5.5v13A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V9.5zM13.5 3v5a1.5 1.5 0 0 0 1.5 1.5h5" />
          </svg>
          <span class="tname" :title="t.name">{{ t.name }}</span>
          <span class="tsize">{{ formatBytes(t.size) }}</span>
          <span class="state">待上传</span>
        </li>
      </ul>
    </section>
  </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { primaryScope } from '../store/capacity'
import { formatBytes } from '../utils/format'

const dragging = ref(false)
const tasks = ref([])
const inputRef = ref(null)
let nextId = 1

// 与侧栏卡/环/胶囊同源：已融合读合计 free，未融合读 primaryScope（个人云池）free
const freeText = computed(() => {
  const scope = primaryScope.value
  if (!scope) return '—'
  return formatBytes(scope.free)
})

function pickFiles() { inputRef.value?.click() }
function onPick(e) {
  addTasks([...e.target.files])
  e.target.value = ''
}
function onDrop(e) {
  dragging.value = false
  addTasks([...e.dataTransfer.files])
}
function addTasks(files) {
  tasks.value.push(...files.map(f => ({ id: nextId++, name: f.name, size: f.size })))
}
</script>

<style scoped>
.upload { display: flex; flex-direction: column; gap: 16px; }
.lede { font-size: 12.5px; line-height: 1.55; color: var(--ink-2); }
.lede + .drop { margin-top: 0; }

.drop {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 40px 20px 38px;
  border: 1.5px dashed rgba(11, 99, 246, 0.26);
  border-radius: var(--glass-radius);
  background: rgba(255, 255, 255, 0.34);
  cursor: pointer;
  transition: border-color var(--dur-1, 150ms), background var(--dur-1, 150ms);
  outline: none;
}
.drop:hover { background: rgba(255, 255, 255, 0.5); border-color: rgba(11, 99, 246, 0.42); }
.drop:focus-visible { border-color: var(--accent); box-shadow: 0 0 0 3px rgba(11, 99, 246, 0.14); }
.drop.over { border-color: var(--accent); background: var(--accent-soft); }
.drop-icon {
  width: 46px;
  height: 46px;
  border-radius: 14px;
  display: grid;
  place-items: center;
  background: #fff;
  border: 1px solid var(--line);
  box-shadow: 0 4px 14px rgba(14, 31, 56, 0.06);
  color: var(--accent);
  margin-bottom: 4px;
}
.drop-icon svg { width: 22px; height: 22px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.drop-title { font-size: 14.5px; font-weight: 580; }
.drop-sub { font-size: 12.5px; color: var(--ink-2); }

.specs {
  flex-shrink: 0;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  border: 1px solid var(--line);
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.34);
  overflow: hidden;
}
.spec { padding: 12px 15px; display: flex; flex-direction: column; gap: 4px; border-right: 1px solid var(--line); min-width: 0; }
.spec:last-child { border-right: none; }
.spec .k { font-size: 11.5px; font-weight: 550; letter-spacing: 0.04em; color: var(--ink-3); }
.spec .v { font-size: 12.5px; line-height: 1.5; color: var(--ink-2); }
.spec .v.num { font-variant-numeric: tabular-nums; }

.queue { flex: 1; min-height: 180px; display: flex; flex-direction: column; gap: 10px; }
.queue-head { display: flex; align-items: center; justify-content: space-between; padding: 0 2px; }
.queue-title { display: flex; align-items: baseline; gap: 8px; }
.queue-title h2 { font-size: 13.5px; font-weight: 620; }
.queue-count { font-size: 12px; color: var(--ink-3); }
.clear { font-size: 12px; padding: 4px 8px; }

.empty {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 24px;
  border: 1px dashed var(--line-2);
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.22);
  color: var(--ink-3);
  text-align: left;
}
.empty svg { width: 28px; height: 28px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; flex-shrink: 0; }
.empty-title { font-size: 13px; font-weight: 550; color: var(--ink-2); }
.empty-sub { margin-top: 3px; font-size: 12px; color: var(--ink-3); }

.task-list {
  list-style: none;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.42);
  overflow: hidden;
}
.task {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 15px;
  border-bottom: 1px solid var(--line);
  font-size: 13px;
}
.task:last-child { border-bottom: none; }
.ticon { width: 17px; height: 17px; flex-shrink: 0; fill: none; stroke: var(--ink-3); stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
.tname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tsize { flex-shrink: 0; font-size: 12px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
.state {
  flex-shrink: 0;
  padding: 3px 9px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent-strong);
  font-size: 11.5px;
  font-weight: 550;
}

@media (max-width: 820px) {
  .specs { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .spec:nth-child(2) { border-right: none; }
  .spec:nth-child(1), .spec:nth-child(2) { border-bottom: 1px solid var(--line); }
}

@media (max-width: 720px) {
  .upload { gap: 14px; }
  .specs { grid-template-columns: 1fr; }
  .spec { border-right: none; border-bottom: 1px solid var(--line); }
  .spec:last-child { border-bottom: none; }
  .drop { padding: 32px 16px 30px; }
  .tsize { display: none; }
}
</style>
