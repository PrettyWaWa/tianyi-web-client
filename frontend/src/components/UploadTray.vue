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
.tray {
  position: fixed;
  right: 28px;
  bottom: 28px;
  z-index: 5;
  width: 356px;
  max-width: calc(100vw - 32px);
  display: flex;
  flex-direction: column;
  border-radius: 16px;
  border: 1px solid rgba(14, 31, 56, 0.1);
  background: rgba(255, 255, 255, 0.94);
  backdrop-filter: blur(24px) saturate(1.4);
  -webkit-backdrop-filter: blur(24px) saturate(1.4);
  box-shadow: 0 18px 44px rgba(14, 31, 56, 0.16), 0 2px 6px rgba(14, 31, 56, 0.06);
  overflow: hidden;
  animation: tray-in 220ms cubic-bezier(0.4, 0, 0.2, 1);
}
.tray.collapsed { width: auto; min-width: 196px; max-width: min(320px, calc(100vw - 24px)); }

@keyframes tray-in {
  from { opacity: 0; transform: translateY(10px); }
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
  color: var(--ink);
  text-align: left;
  cursor: pointer;
}
.tray-head:hover { background: rgba(255, 255, 255, 0.6); }
.tray-head:focus-visible { box-shadow: inset 0 0 0 2px rgba(11, 99, 246, 0.35); }

.tray-ic {
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: 8px;
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.tray-ic svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
.tray-ic.ok { background: rgba(18, 128, 92, 0.12); color: var(--ok); }
.tray-ic.danger { background: var(--danger-soft); color: var(--danger); }

.tray-title { font-size: 13px; font-weight: 620; white-space: nowrap; }
.tray-sub { flex: 1; min-width: 0; font-size: 11.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.chev { width: 14px; height: 14px; flex-shrink: 0; fill: none; stroke: var(--ink-3); stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; transition: transform 160ms ease; }
.chev.up { transform: rotate(180deg); }

.tray-body { border-top: 1px solid var(--line); display: flex; flex-direction: column; min-height: 0; }
.tray-list { list-style: none; margin: 0; padding: 0; max-height: 248px; overflow-y: auto; overscroll-behavior: contain; }
.titem { padding: 10px 12px; display: flex; flex-direction: column; gap: 6px; border-bottom: 1px solid var(--line); }
.titem:last-child { border-bottom: none; }

.trow { display: flex; align-items: center; gap: 8px; min-width: 0; }
.tname { flex: 1; min-width: 0; font-size: 12.5px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tacts { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
.mini { font-size: 11.5px; padding: 3px 7px; border-radius: 7px; }
.mini.subtle { color: var(--ink-3); }
.mini.subtle:hover { color: var(--ink-2); }

.bar { height: 4px; border-radius: 999px; background: rgba(14, 31, 56, 0.08); overflow: hidden; }
.bar i { display: block; height: 100%; border-radius: inherit; background: var(--accent); transition: width 180ms ease; }
.bar.done i { background: var(--ok); }
.bar.error i { background: var(--danger); }
.bar.canceled i { background: rgba(14, 31, 56, 0.28); }
.titem.hashing .bar i, .titem.session .bar i, .titem.committing .bar i { opacity: 0.72; }
.titem.hashing .bar, .titem.session .bar, .titem.committing .bar {
  background-image: linear-gradient(90deg, transparent 0, rgba(11, 99, 246, 0.12) 50%, transparent 100%);
  background-size: 140px 100%;
  background-repeat: no-repeat;
  animation: bar-slide 1.15s ease-in-out infinite;
}
@keyframes bar-slide {
  0% { background-position: -140px 0; }
  100% { background-position: calc(100% + 140px) 0; }
}

.tmeta { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: 11.5px; }
.mstate {
  flex-shrink: 0;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent-strong);
  font-size: 11px;
  font-weight: 550;
  white-space: nowrap;
}
.mstate.done { background: rgba(18, 128, 92, 0.12); color: var(--ok); }
.mstate.error { background: var(--danger-soft); color: var(--danger); }
.mstate.canceled { background: rgba(14, 31, 56, 0.06); color: var(--ink-3); }
.mstate.queued { background: rgba(14, 31, 56, 0.06); color: var(--ink-2); }
.mtext { min-width: 0; color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
.tnote { margin: 0; font-size: 11.5px; line-height: 1.5; word-break: break-all; }
.tnote.danger { color: var(--danger); }
.tnote.warn { color: var(--warn); }

.tray-foot { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border-top: 1px solid var(--line); background: rgba(255, 255, 255, 0.5); }
.foot-spacer { flex: 1; }
.foot-btn { font-size: 11.5px; padding: 4px 8px; border-radius: 8px; }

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
