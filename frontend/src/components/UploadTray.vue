<template>
  <!-- 全局上传浮层：文件页拖拽 / 选择文件后出现，切到其他页面也持续可见 -->
  <div v-if="tasks.length" class="tray" :class="{ collapsed }" role="region" aria-label="上传队列">
    <button
      type="button"
      class="tray-head"
      :aria-expanded="!collapsed"
      :title="collapsed ? '展开上传队列' : '收起上传队列'"
      @click="collapsed = !collapsed"
    >
      <span class="tray-ic" :class="toneClass">
        <svg v-if="toneClass === 'ok'" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5" /></svg>
        <svg v-else-if="toneClass === 'danger'" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 8v5m0 3.2v.1M12 3.5 2.8 19.5h18.4L12 3.5Z" /></svg>
        <svg v-else viewBox="0 0 24 24" aria-hidden="true"><path d="M12 16V4m0 0 4 4m-4-4-4 4M4 20h16" /></svg>
      </span>
      <span class="tray-title">上传</span>
      <span class="tray-sub">{{ summaryText }}</span>
      <svg class="chev" :class="{ up: collapsed }" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
    </button>

    <div v-if="!collapsed" class="tray-body">
      <ul class="tray-list">
        <li v-for="t in tasks" :key="t.id" class="titem" :class="t.status">
          <div class="trow">
            <span class="tname" :title="t.name">{{ t.name }}</span>
            <div class="tacts">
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

          <div
            class="bar" :class="barTone(t)"
            role="progressbar"
            :aria-label="`${t.name} 上传进度`"
            aria-valuemin="0" aria-valuemax="100"
            :aria-valuenow="percent(t)"
          ><i :style="{ width: percent(t) + '%' }"></i></div>

          <div class="tmeta">
            <span class="mstate" :class="t.status">{{ stateLabel(t) }}</span>
            <span class="mtext" :title="metaText(t)">{{ metaText(t) }}</span>
          </div>

          <p v-if="t.status === 'error' && t.error" class="tnote danger">{{ t.error }}</p>
          <p v-else-if="t.status === 'done' && t.resultName" class="tnote warn">同名文件已存在，已保存为「{{ t.resultName }}」</p>
        </li>
      </ul>

      <div v-if="activeCount || finishedCount" class="tray-foot">
        <button v-if="activeCount" type="button" class="ghost foot-btn" @click="cancelAllUploads">全部取消</button>
        <span class="foot-spacer"></span>
        <button v-if="finishedCount" type="button" class="ghost foot-btn" @click="clearFinishedUploads">清除已完成</button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { formatBytes } from '../utils/format'
import {
  uploadStore,
  isTaskActive,
  cancelUpload,
  retryUpload,
  removeUpload,
  clearFinishedUploads,
  cancelAllUploads
} from '../store/upload'

/** 全部成功（无失败/无进行中）时浮层自动收起并清除的延时 */
const AUTO_DISMISS_MS = 4200

const collapsed = ref(false)
let dismissTimer = null

const tasks = computed(() => uploadStore.tasks)
const activeCount = computed(() => tasks.value.filter((t) => isTaskActive(t)).length)
const errorCount = computed(() => tasks.value.filter((t) => t.status === 'error').length)
const finishedCount = computed(() => tasks.value.length - activeCount.value)

const overallPct = computed(() => {
  const list = tasks.value.filter((t) => isTaskActive(t))
  if (!list.length) return 0
  let done = 0
  let total = 0
  for (const t of list) {
    total += t.size
    done += Number(t.uploadedBytes) || 0
  }
  return total > 0 ? Math.round(Math.min(1, done / total) * 100) : 0
})

const summaryText = computed(() => {
  if (activeCount.value) return `${activeCount.value} 个上传中 · ${overallPct.value}%`
  if (errorCount.value) return `${errorCount.value} 个失败`
  if (tasks.value.some((t) => t.status === 'canceled')) return '已取消'
  return '全部完成'
})

const toneClass = computed(() => {
  if (activeCount.value) return 'active'
  if (errorCount.value) return 'danger'
  return 'ok'
})

function clearDismissTimer() {
  if (dismissTimer) {
    clearTimeout(dismissTimer)
    dismissTimer = null
  }
}

// 新任务进来：展开浮层并取消自动收起
watch(
  () => tasks.value.length,
  (n, old) => {
    clearDismissTimer()
    if (n > 0 && !old) collapsed.value = false
  }
)

// 出现失败时展开，便于看到原因并重试
watch(errorCount, (n) => {
  if (n > 0) collapsed.value = false
})

// 全部成功且无失败：稍后自动清除已完成项（收起浮层）
watch(
  [activeCount, errorCount, () => tasks.value.length],
  () => {
    clearDismissTimer()
    if (tasks.value.length > 0 && activeCount.value === 0 && errorCount.value === 0) {
      dismissTimer = setTimeout(() => {
        dismissTimer = null
        if (activeCount.value === 0 && errorCount.value === 0) clearFinishedUploads()
      }, AUTO_DISMISS_MS)
    }
  }
)

onBeforeUnmount(clearDismissTimer)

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
    case 'uploading': return `已上传 ${formatBytes(t.uploadedBytes)} / ${formatBytes(t.size)}`
    case 'committing': return '提交上传…'
    case 'done': return t.rapid ? '云端已有相同文件，已秒传保存' : '已保存'
    case 'error': return '上传未完成，可重试'
    case 'canceled': return '已取消，可重试'
    default: return ''
  }
}

function barTone(t) {
  if (t.status === 'done') return 'done'
  if (t.status === 'error') return 'error'
  if (t.status === 'canceled') return 'canceled'
  return ''
}
</script>

<style scoped>
/* 右下浮层：z 45（可与弹窗共存，低于弹窗遮罩），宽 320px（规范 §4.8/§6.5） */
.tray {
  position: fixed;
  right: 28px;
  bottom: 28px;
  z-index: 45;
  width: 320px;
  max-width: calc(100vw - 32px);
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-xl);
  border: 1px solid var(--separator);
  background: var(--glass-bg);
  backdrop-filter: blur(24px) saturate(1.2);
  -webkit-backdrop-filter: blur(24px) saturate(1.2);
  box-shadow: var(--shadow-window);
  overflow: hidden;
  animation: tray-in var(--dur-2) var(--ease);
}
.tray.collapsed { width: auto; min-width: 196px; max-width: min(320px, calc(100vw - 24px)); }

@keyframes tray-in {
  from { opacity: 0; transform: translateY(4px); }
  to { opacity: 1; transform: translateY(0); }
}

.tray-head {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 10px 12px;
  border: none;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  font: inherit;
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
}
.tray-head:hover { background: var(--fill-1); }
.tray-head:focus-visible { box-shadow: var(--focus-ring); outline: none; }

.tray-ic {
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: var(--radius-s);
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.tray-ic svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.tray-ic.ok { background: color-mix(in srgb, var(--ok) 14%, transparent); color: var(--ok); }
.tray-ic.danger { background: var(--danger-soft); color: var(--danger); }

.tray-title { font-size: var(--fs-2); font-weight: var(--fw-semibold); white-space: nowrap; }
.tray-sub {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-1);
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.chev {
  width: 14px;
  height: 14px;
  flex-shrink: 0;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
  transition: transform var(--dur-1) var(--ease);
}
.chev.up { transform: rotate(180deg); }

.tray-body { border-top: 1px solid var(--separator); display: flex; flex-direction: column; min-height: 0; }
.tray-list { list-style: none; margin: 0; padding: 0; max-height: 248px; overflow-y: auto; overscroll-behavior: contain; }
.titem { padding: 10px 12px; display: flex; flex-direction: column; gap: 6px; border-bottom: 1px solid var(--separator); }
.titem:last-child { border-bottom: none; }

.trow { display: flex; align-items: center; gap: 8px; min-width: 0; }
.tname {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-2);
  font-weight: var(--fw-medium);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tacts { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
.mini { font-size: var(--fs-1); padding: 3px 7px; border-radius: var(--radius-s); }
.mini.subtle { color: var(--text-3); }
.mini.subtle:hover { color: var(--text-2); }

/* 进度条：6px（.meter 规格），成功 --ok / 失败 --danger / 取消 --fill-3 */
.bar { height: 6px; border-radius: 999px; background: var(--fill-2); overflow: hidden; }
.bar i { display: block; height: 100%; border-radius: inherit; background: var(--accent); transition: width var(--dur-1) var(--ease); }
.bar.done i { background: var(--ok); }
.bar.error i { background: var(--danger); }
.bar.canceled i { background: var(--fill-3); }
.titem.hashing .bar i, .titem.session .bar i, .titem.committing .bar i { opacity: 0.72; }
.titem.hashing .bar, .titem.session .bar, .titem.committing .bar {
  background-image: linear-gradient(90deg, transparent 0, var(--accent-soft) 50%, transparent 100%);
  background-size: 140px 100%;
  background-repeat: no-repeat;
  animation: bar-slide 1.15s ease-in-out infinite;
}
@keyframes bar-slide {
  0% { background-position: -140px 0; }
  100% { background-position: calc(100% + 140px) 0; }
}

.tmeta { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: var(--fs-1); }
.mstate {
  flex-shrink: 0;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent-strong);
  font-weight: var(--fw-medium);
  white-space: nowrap;
}
.mstate.done { background: color-mix(in srgb, var(--ok) 14%, transparent); color: var(--ok-text); }
.mstate.error { background: var(--danger-soft); color: var(--danger); }
.mstate.canceled { background: var(--fill-1); color: var(--text-3); }
.mstate.queued { background: var(--fill-1); color: var(--text-2); }
.mtext {
  min-width: 0;
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.tnote { margin: 0; font-size: var(--fs-1); line-height: 1.5; word-break: break-all; }
.tnote.danger { color: var(--danger); }
.tnote.warn { color: var(--warn-text); }

.tray-foot {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border-top: 1px solid var(--separator);
  background: var(--fill-1);
}
.foot-spacer { flex: 1; }
.foot-btn { font-size: var(--fs-1); padding: 4px 8px; border-radius: var(--radius-s); }

@media (max-width: 640px) {
  .tray { right: 12px; bottom: 12px; left: 12px; width: auto; max-width: none; }
  .tray.collapsed { left: auto; min-width: 0; max-width: calc(100vw - 24px); }
  .tray-list { max-height: 34vh; }
}

@media (pointer: coarse) {
  .mini, .foot-btn { min-height: 32px; }
}

@media (prefers-reduced-motion: reduce) {
  .tray { animation: none; }
  .bar i { transition: none; }
  .chev { transition: none; }
  .titem.hashing .bar, .titem.session .bar, .titem.committing .bar { animation: none; }
}
</style>
