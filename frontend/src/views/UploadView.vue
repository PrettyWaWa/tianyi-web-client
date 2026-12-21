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
          <span v-if="tasks.length" class="queue-count">{{ summaryText }}</span>
        </div>
        <div v-if="tasks.length" class="queue-actions">
          <button v-if="activeCount" type="button" class="ghost clear" @click="cancelAllUploads">全部取消</button>
          <button v-if="finishedCount" type="button" class="ghost clear" @click="clearFinishedUploads">清除已完成</button>
        </div>
      </div>
      <p v-if="activeCount" class="queue-hint">上传在后台继续，切换到其他页面不会中断。</p>

      <div v-if="!tasks.length" class="empty">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7.5 12 4l8 3.5-8 3.5-8-3.5Zm0 0V16l8 4 8-4V7.5M12 11v9" /></svg>
        <div>
          <p class="empty-title">队列是空的</p>
          <p class="empty-sub">添加文件后会出现在这里</p>
        </div>
      </div>

      <ul v-else class="task-list">
        <li v-for="t in tasks" :key="t.id" class="task" :class="t.status">
          <span class="ticon-wrap" :class="iconTone(t)">
            <svg v-if="t.status === 'done' && t.rapid" viewBox="0 0 24 24" aria-hidden="true"><path d="M13 2 4.5 13.5H11L10 22l8.5-11.5H12L13 2Z" /></svg>
            <svg v-else-if="t.status === 'done'" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5" /></svg>
            <svg v-else-if="t.status === 'error'" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 8v5m0 3.2v.1M12 3.5 2.8 19.5h18.4L12 3.5Z" /></svg>
            <svg v-else-if="t.status === 'canceled'" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
            <svg v-else viewBox="0 0 24 24" aria-hidden="true"><path d="M13.5 3H6.5A2.5 2.5 0 0 0 4 5.5v13A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V9.5zM13.5 3v5a1.5 1.5 0 0 0 1.5 1.5h5" /></svg>
          </span>

          <div class="tbody">
            <div class="trow">
              <span class="tname" :title="t.name">{{ t.name }}</span>
              <span class="tsize">{{ formatBytes(t.size) }}</span>
              <span class="state" :class="stateClass(t)">{{ stateLabel(t) }}</span>
              <div class="tactions">
                <button
                  v-if="isTaskActive(t)"
                  type="button" class="mini ghost" @click="cancelUpload(t.id)"
                >取消</button>
                <button
                  v-if="t.status === 'error' || t.status === 'canceled'"
                  type="button" class="mini ghost" @click="retryUpload(t.id)"
                >重试</button>
                <button
                  v-if="!isTaskActive(t)"
                  type="button" class="mini ghost subtle" @click="removeUpload(t.id)"
                >移除</button>
              </div>
            </div>

            <div class="tprogress">
              <div
                class="bar" :class="barTone(t)"
                role="progressbar"
                :aria-label="`${t.name} 上传进度`"
                aria-valuemin="0" aria-valuemax="100"
                :aria-valuenow="percent(t)"
              ><i :style="{ width: percent(t) + '%' }"></i></div>
              <span class="tmeta">{{ metaText(t) }}</span>
            </div>

            <p v-if="t.status === 'error' && t.error" class="tnote danger">{{ t.error }}</p>
            <p v-else-if="t.status === 'done' && t.resultName" class="tnote warn">同名文件已存在，已保存为「{{ t.resultName }}」</p>
          </div>
        </li>
      </ul>
    </section>
  </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { primaryScope } from '../store/capacity'
import { formatBytes } from '../utils/format'
import {
  uploadStore,
  addUploadFiles,
  cancelUpload,
  retryUpload,
  removeUpload,
  clearFinishedUploads,
  cancelAllUploads,
  isTaskActive
} from '../store/upload'

const dragging = ref(false)
const inputRef = ref(null)

const tasks = computed(() => uploadStore.tasks)
const activeCount = computed(() => tasks.value.filter((t) => isTaskActive(t)).length)
const finishedCount = computed(() => tasks.value.length - activeCount.value)
const summaryText = computed(() => {
  const parts = [`${tasks.value.length} 个文件`]
  if (activeCount.value) parts.push(`${activeCount.value} 个进行中`)
  return parts.join(' · ')
})

// 与侧栏卡/环/胶囊同源：已融合读合计 free，未融合读 primaryScope（个人云池）free
const freeText = computed(() => {
  const scope = primaryScope.value
  if (!scope) return '—'
  return formatBytes(scope.free)
})

function pickFiles() { inputRef.value?.click() }
function onPick(e) {
  addUploadFiles(e.target.files, { scope: 'personal', parentId: '-11' })
  e.target.value = ''
}
function onDrop(e) {
  dragging.value = false
  addUploadFiles(e.dataTransfer.files, { scope: 'personal', parentId: '-11' })
}

function percent(t) {
  const p = Number(t.progress) || 0
  return Math.round(Math.max(0, Math.min(1, p)) * 100)
}

function stateLabel(t) {
  switch (t.status) {
    case 'queued': return '等待中'
    case 'hashing': return '校验中'
    case 'session': return '准备上传'
    case 'uploading': return '上传中'
    case 'committing': return '提交中'
    case 'done': return t.rapid ? '秒传完成' : '已完成'
    case 'error': return '失败'
    case 'canceled': return '已取消'
    default: return ''
  }
}

function metaText(t) {
  switch (t.status) {
    case 'queued': return '等待上传'
    case 'hashing': return `校验 MD5 ${percent(t)}%`
    case 'session': return '创建上传会话…'
    case 'uploading':
      return `已上传 ${formatBytes(t.uploadedBytes)} / ${formatBytes(t.size)}`
    case 'committing': return '提交上传…'
    case 'done': return t.rapid ? '云端已有相同文件，已秒传保存' : '已保存到个人云 · 根目录'
    case 'error': return '上传未完成，可重试'
    case 'canceled': return '已取消，可重试'
    default: return ''
  }
}

function iconTone(t) {
  if (t.status === 'done') return 'ok'
  if (t.status === 'error') return 'danger'
  if (t.status === 'canceled') return 'muted'
  return 'active'
}

function stateClass(t) {
  if (t.status === 'done') return 'done'
  if (t.status === 'error') return 'error'
  if (t.status === 'canceled') return 'canceled'
  if (t.status === 'queued') return 'queued'
  return 'on'
}

function barTone(t) {
  if (t.status === 'done') return 'done'
  if (t.status === 'error') return 'error'
  if (t.status === 'canceled') return 'canceled'
  return ''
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
.queue-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 0 2px; }
.queue-title { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
.queue-title h2 { font-size: 13.5px; font-weight: 620; white-space: nowrap; }
.queue-count { font-size: 12px; color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.queue-actions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
.clear { font-size: 12px; padding: 4px 8px; }
.queue-hint { margin: -2px 2px 0; font-size: 11.5px; color: var(--ink-3); }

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
  align-items: flex-start;
  gap: 11px;
  padding: 13px 15px;
  border-bottom: 1px solid var(--line);
  font-size: 13px;
}
.task:last-child { border-bottom: none; }

.ticon-wrap {
  flex-shrink: 0;
  width: 30px;
  height: 30px;
  margin-top: 1px;
  border-radius: 9px;
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.ticon-wrap svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.ticon-wrap.ok { background: rgba(18, 128, 92, 0.12); color: var(--ok); }
.ticon-wrap.danger { background: var(--danger-soft); color: var(--danger); }
.ticon-wrap.muted { background: rgba(14, 31, 56, 0.06); color: var(--ink-3); }

.tbody { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 7px; }
.trow { display: flex; align-items: center; gap: 10px; min-width: 0; }
.tname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 520; }
.tsize { flex-shrink: 0; font-size: 12px; color: var(--ink-3); font-variant-numeric: tabular-nums; }

.state {
  flex-shrink: 0;
  padding: 3px 9px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent-strong);
  font-size: 11.5px;
  font-weight: 550;
  white-space: nowrap;
}
.state.done { background: rgba(18, 128, 92, 0.12); color: var(--ok); }
.state.error { background: var(--danger-soft); color: var(--danger); }
.state.canceled { background: rgba(14, 31, 56, 0.06); color: var(--ink-3); }
.state.queued { background: rgba(14, 31, 56, 0.06); color: var(--ink-2); }

.tactions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
.mini { font-size: 11.5px; padding: 3px 7px; border-radius: 7px; }
.mini.subtle { color: var(--ink-3); }
.mini.subtle:hover { color: var(--ink-2); }

.tprogress { display: flex; align-items: center; gap: 10px; min-width: 0; }
.bar {
  flex: 1;
  min-width: 60px;
  height: 4px;
  border-radius: 999px;
  background: rgba(14, 31, 56, 0.08);
  overflow: hidden;
}
.bar i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 180ms ease;
}
.bar.done i { background: var(--ok); }
.bar.error i { background: var(--danger); }
.bar.canceled i { background: rgba(14, 31, 56, 0.28); }
/* 校验 / 创建会话 / 提交等无字节进度阶段：轻微流动提示进行中 */
.task.hashing .bar i, .task.session .bar i, .task.committing .bar i { opacity: 0.72; }
.task.hashing .bar, .task.session .bar, .task.committing .bar { background-image: linear-gradient(90deg, transparent 0, rgba(11, 99, 246, 0.12) 50%, transparent 100%); background-size: 140px 100%; background-repeat: no-repeat; animation: bar-slide 1.15s ease-in-out infinite; }
@keyframes bar-slide {
  0% { background-position: -140px 0; }
  100% { background-position: calc(100% + 140px) 0; }
}
.tmeta { flex-shrink: 0; font-size: 11.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }

.tnote { font-size: 11.5px; line-height: 1.5; word-break: break-all; }
.tnote.danger { color: var(--danger); }
.tnote.warn { color: var(--warn); }
.tnote + .tprogress { margin-top: 0; }

.task.error .tbody, .task.canceled .tbody { gap: 6px; }

@media (prefers-reduced-motion: reduce) {
  .bar i { transition: none; }
  .task.hashing .bar, .task.session .bar, .task.committing .bar { animation: none; }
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
  .task { padding: 12px 12px; gap: 9px; }
  .tmeta { white-space: normal; text-align: right; max-width: 52%; }
  .tprogress { align-items: flex-start; }
  .bar { margin-top: 6px; }
  .state { order: 3; }
  .tactions { order: 4; }
}
</style>
