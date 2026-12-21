<template>
  <div class="page-body files" @click="onPanelClick">
    <!-- 顶部：范围切换（个人云 / 家庭云）+ 面包屑；≤640 自动折成两行，避免窄屏挤压/溢出 -->
    <div class="file-bar">
      <div class="scope-switch" role="tablist" aria-label="文件范围">
        <button
          v-for="(s, i) in SCOPES"
          :key="s.id"
          :ref="(el) => setTabEl(el, i)"
          :id="`scope-tab-${s.id}`"
          type="button"
          role="tab"
          class="scope-tab"
          :class="{ on: scope === s.id }"
          :aria-selected="scope === s.id"
          :tabindex="scope === s.id ? 0 : -1"
          aria-controls="file-panel"
          @click="switchScope(s.id)"
          @keydown="onTabKey($event, i)"
        >{{ s.label }}</button>
      </div>

      <!-- 面包屑行：28px、无边框 -->
      <nav class="crumbs-row" aria-label="当前位置">
        <template v-for="(c, i) in crumbItems" :key="c.key">
          <svg v-if="i > 0" class="chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
          <span v-if="c.ellipsis" class="crumb-ellipsis" :title="c.title" aria-hidden="true">…</span>
          <button
            v-else
            type="button"
            class="crumb"
            :class="{ current: c.current }"
            :aria-current="c.current ? 'page' : undefined"
            @click="go(c.index)"
          >{{ c.name }}</button>
        </template>

        <span class="crumbs-spacer"></span>

        <button
          type="button"
          class="crumb-refresh ghost"
          :disabled="loading"
          title="刷新"
          aria-label="刷新"
          @click="reload"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4" />
          </svg>
        </button>
      </nav>
    </div>

    <!-- ≥769 选中条（L3）：文件名 + 操作 -->
    <div v-if="selectedEntry" class="sel-bar">
      <span class="sel-name" :title="selectedEntry.name">{{ selectedEntry.name }}</span>
      <span class="sel-size">{{ selectedEntry.is_dir ? '文件夹' : formatBytes(selectedEntry.size) }}</span>
      <div class="sel-actions">
        <MoreMenu
          v-if="visibleFileActions.length > 1"
          :actions="visibleFileActions"
          label="更多"
          @run="runFileAction"
        />
        <button
          v-else-if="visibleFileActions.length === 1"
          type="button"
          class="ghost"
          @click="runFileAction(visibleFileActions[0])"
        >{{ visibleFileActions[0].label }}</button>

        <button
          type="button"
          class="primary"
          :disabled="!canDownload || linkLoading"
          :title="canDownload ? '获取所选文件的下载直链' : '请先选择一个文件（目录不支持直链）'"
          @click="downloadSelected"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.2 1.2M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.2-1.2" />
          </svg>
          {{ linkLoading ? '获取中…' : '获取直链' }}
        </button>
      </div>
    </div>

    <div v-if="error" class="notice error" role="alert">
      <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="9" />
        <path d="M12 7.5v5.5M12 16.5h.01" />
      </svg>
      <span>{{ error }}</span>
    </div>
    <div v-else-if="auth && auth.message && !auth.logged_in" class="notice">{{ auth.message }}</div>

    <div id="file-panel" class="content" role="tabpanel" :aria-labelledby="`scope-tab-${scope}`">
      <template v-if="loading">
        <div class="cols"><span></span><span class="col-name">名称</span><span class="col-size">大小</span><span class="col-time">修改时间</span></div>
        <div class="skeleton" aria-hidden="true">
          <div v-for="n in 5" :key="n" class="sk-row">
            <span class="sk sk-ic"></span>
            <span class="sk sk-name" :style="{ width: 28 + ((n * 17) % 34) + '%' }"></span>
            <span class="sk sk-meta"></span>
            <span class="sk sk-time"></span>
          </div>
        </div>
      </template>

      <template v-else-if="entries.length">
        <div class="cols"><span></span><span class="col-name">名称</span><span class="col-size">大小</span><span class="col-time">修改时间</span></div>
        <div class="list" role="list">
          <div
            v-for="f in entries" :key="f.id"
            class="row" :class="{ selected: selected === f.id }"
            :data-id="f.id"
            role="listitem" tabindex="0"
            @dblclick="open(f)" @keydown.enter="open(f)"
          >
            <svg class="ficon" :class="{ dir: f.is_dir }" viewBox="0 0 24 24" aria-hidden="true">
              <path v-if="f.is_dir" d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z" />
              <path v-else d="M13.5 3H6.5A2.5 2.5 0 0 0 4 5.5v13A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V9.5zM13.5 3v5a1.5 1.5 0 0 0 1.5 1.5h5" />
            </svg>
            <span class="name" :title="f.name">{{ f.name }}</span>
            <span class="size">{{ f.is_dir ? '—' : formatBytes(f.size) }}</span>
            <span class="time">{{ f.modified || '—' }}</span>
          </div>
        </div>
      </template>

      <div v-else-if="!error" class="empty">
        <div class="empty-icon">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z" /></svg>
        </div>
        <p class="empty-title">这个文件夹是空的</p>
        <p class="empty-sub">返回上一级，或稍后再来看看</p>
      </div>
    </div>

    <div v-if="directUrl" class="link-bar">
      <div class="link-info">
        <span class="link-label">下载直链</span>
        <a :href="directUrl" target="_blank" rel="noopener" :title="directUrl">{{ directUrl }}</a>
      </div>
      <button type="button" class="ghost" @click="copy">{{ copied ? '已复制' : '复制链接' }}</button>
    </div>

    <footer class="foot-hint">
      <span>双击文件夹进入</span>
      <span class="sep-dot">·</span>
      <span class="hint-2">选中文件后获取直链</span>
    </footer>

    <!-- ≤768 浮动选中条：贴底，不占布局流 -->
    <div v-if="selectedEntry" class="sel-float">
      <div class="sf-info">
        <span class="sf-name" :title="selectedEntry.name">{{ selectedEntry.name }}</span>
        <span class="sf-size">{{ selectedEntry.is_dir ? '文件夹' : formatBytes(selectedEntry.size) }}</span>
      </div>
      <MoreMenu
        v-if="visibleFileActions.length"
        :actions="visibleFileActions"
        label="更多"
        @run="runFileAction"
      />
      <button
        type="button"
        class="primary"
        :disabled="!canDownload || linkLoading"
        :title="canDownload ? '获取所选文件的下载直链' : '请先选择一个文件（目录不支持直链）'"
        @click="downloadSelected"
      >{{ linkLoading ? '获取中…' : '获取直链' }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api } from '../api'
import { formatBytes } from '../utils/format'
import { fileActions, openDrawer, closeDrawer } from '../plugins/registry'
import { toast as pushToast } from '../store/toast'
import { clearEscFallback, setHeaderSub, setEscFallback } from '../store/shell'
import MoreMenu from '../components/MoreMenu.vue'

defineProps({ auth: Object })

// 两个独立文件范围：存储融合只合并容量，家庭云文件仍独立
// personal 根目录 parent_id '-11'；family 根目录 parent_id ''（字符串 id，勿写数字）
const SCOPES = [
  { id: 'personal', label: '个人云', rootId: '-11' },
  { id: 'family', label: '家庭云', rootId: '' }
]
function rootCrumb(id) {
  const s = SCOPES.find(x => x.id === id) || SCOPES[0]
  return { id: s.rootId, name: s.label }
}

const scope = ref('personal')
const entries = ref([])
const error = ref('')
const loading = ref(false)
const selected = ref(null)
const directUrl = ref('')
const linkLoading = ref(false)
const copied = ref(false)
const crumbs = ref([rootCrumb('personal')])

const parentId = computed(() => crumbs.value[crumbs.value.length - 1].id)
const selectedEntry = computed(() => entries.value.find(e => e.id === selected.value) || null)
const canDownload = computed(() => !!selectedEntry.value && !selectedEntry.value.is_dir)

// 面包屑：>3 级折叠为「首 / … / 父 / 当前」
const crumbItems = computed(() => {
  const list = crumbs.value
  const n = list.length
  if (n <= 3) {
    return list.map((c, i) => ({
      key: `c-${i}-${c.id}`,
      name: c.name,
      index: i,
      current: i === n - 1
    }))
  }
  const hidden = list.slice(1, n - 2).map(c => c.name).join(' / ')
  return [
    { key: `c-0-${list[0].id}`, name: list[0].name, index: 0, current: false },
    { key: 'ellipsis', ellipsis: true, title: hidden, index: -1 },
    { key: `c-${n - 2}-${list[n - 2].id}`, name: list[n - 2].name, index: n - 2, current: false },
    { key: `c-${n - 1}-${list[n - 1].id}`, name: list[n - 1].name, index: n - 1, current: true }
  ]
})

// 已启用插件贡献的文件操作（when 为真才显示，随启停实时变化）
const visibleFileActions = computed(() => {
  const entry = selectedEntry.value
  if (!entry) return []
  return fileActions.filter((a) => {
    if (typeof a.when !== 'function') return true
    try {
      return !!a.when(entry)
    } catch {
      return false
    }
  })
})

// 请求序号：只接受最新一次请求的响应，防止快速切换目录/选中文件时旧响应覆盖新状态
let listSeq = 0
let linkSeq = 0
let copyTimer = null
// 双击进入目录的兜底：首次选中会让选中条插入布局、行整体下移，第二次点击可能落到列表头部/空白
// 这里按「同一行 450ms 内的第二次点击」与「上一次点击行 + 450ms 内的任意列表点击」两种情形识别
let lastPick = { id: null, at: 0 }
let lastOpen = { id: null, at: 0 }

function clearLink() {
  linkSeq++
  directUrl.value = ''
  linkLoading.value = false
  copied.value = false
  if (copyTimer) { clearTimeout(copyTimer); copyTimer = null }
}

function clearSelection() {
  selected.value = null
  clearLink()
}

// --- 范围切换（个人云 / 家庭云）---
// 分段切换控件：roving tabindex + ←/→/Home/End，Enter/Space 由原生 button 触发 click
const tabEls = []
function setTabEl(el, i) { tabEls[i] = el }
function switchScope(next) {
  if (next === scope.value) return
  scope.value = next
  crumbs.value = [rootCrumb(next)]
  // reload() 内会 clearSelection()（清选中 + 直链，并使在途直链请求失效）、清 error、作废旧列表请求
  reload()
}
function onTabKey(e, i) {
  const n = SCOPES.length
  let next = -1
  if (e.key === 'ArrowRight') next = (i + 1) % n
  else if (e.key === 'ArrowLeft') next = (i - 1 + n) % n
  else if (e.key === 'Home') next = 0
  else if (e.key === 'End') next = n - 1
  if (next < 0 || next === i) return
  e.preventDefault()
  switchScope(SCOPES[next].id)
  nextTick(() => tabEls[next]?.focus?.())
}

async function reload() {
  const seq = ++listSeq
  const target = parentId.value
  lastPick = { id: null, at: 0 }
  clearSelection()
  error.value = ''
  entries.value = []
  loading.value = true
  setHeaderSub('')
  try {
    const list = await api.listFiles(target, scope.value)
    if (seq !== listSeq) return
    entries.value = Array.isArray(list) ? list : []
    setHeaderSub(entries.value.length ? `${entries.value.length} 项` : '')
  } catch (e) {
    if (seq !== listSeq) return
    error.value = e?.message || '加载文件列表失败'
  } finally {
    if (seq === listSeq) loading.value = false
  }
}

onMounted(reload)
onBeforeUnmount(() => {
  listSeq++
  linkSeq++
  if (copyTimer) clearTimeout(copyTimer)
  setHeaderSub('')
  clearEscFallback(clearSelection)
})

function open(f) {
  if (!f.is_dir) return
  // 去重：点击配对判定与原生 dblclick 可能同时命中同一次操作，同一目录只入栈一次
  const now = Date.now()
  if (lastOpen.id === f.id && now - lastOpen.at < 600) return
  lastOpen = { id: f.id, at: now }
  crumbs.value.push({ id: f.id, name: f.name })
  reload()
}
function go(i) {
  if (i < 0 || i >= crumbs.value.length) return
  crumbs.value = crumbs.value.slice(0, i + 1)
  reload()
}

function select(f) {
  if (selected.value === f.id) return
  selected.value = f.id
  error.value = ''
  clearLink()
}

// 列表区域统一处理点击：行内点击=选中（快速两次=进入目录）；行外点击=沿用上一次点击行的双击意图
function onPanelClick(e) {
  const t = e.target
  if (!t || !t.closest) return
  const rowEl = t.closest('.row')
  const now = Date.now()
  if (rowEl) {
    const id = rowEl.dataset.id
    const f = entries.value.find(x => x.id === id)
    if (!f) return
    const dbl = lastPick.id === id && now - lastPick.at < 450
    lastPick = dbl ? { id: null, at: 0 } : { id, at: now }
    if (dbl) {
      open(f)
      return
    }
    select(f)
    return
  }
  // 其余交互控件（范围切换/面包屑/刷新/选中条按钮/链接）不参与双击判定
  if (t.closest('button, a, input, [role="menu"]')) return
  // 第二次点击落到被下推后的列头/空白/选中条：仍视作对上一次点击行的双击
  if (lastPick.id && now - lastPick.at < 450) {
    const f = entries.value.find(x => x.id === lastPick.id)
    lastPick = { id: null, at: 0 }
    if (f) open(f)
  }
}

async function downloadSelected() {
  const target = selectedEntry.value
  if (!target || target.is_dir) return
  const seq = ++linkSeq
  directUrl.value = ''
  copied.value = false
  linkLoading.value = true
  error.value = ''
  try {
    const r = await api.downloadUrl(target.id, scope.value)
    if (seq !== linkSeq) return
    directUrl.value = r.url
  } catch (e) {
    if (seq !== linkSeq) return
    error.value = e?.message || '获取直链失败'
  } finally {
    if (seq === linkSeq) linkLoading.value = false
  }
}

function runFileAction(action) {
  const entry = selectedEntry.value
  if (!entry) return
  try {
    action.run({ entry, toast: pushToast, openDrawer, closeDrawer })
  } catch (e) {
    error.value = e?.message || '操作失败'
  }
}

async function copy() {
  try {
    await navigator.clipboard.writeText(directUrl.value)
    copied.value = true
    if (copyTimer) clearTimeout(copyTimer)
    copyTimer = setTimeout(() => { copied.value = false; copyTimer = null }, 1600)
  } catch {
    error.value = '复制失败，请手动选择链接复制'
  }
}

// Esc 兜底：无浮层/抽屉时清除选中
watch(selectedEntry, (entry) => {
  if (entry) setEscFallback(clearSelection)
  else clearEscFallback(clearSelection)
})
</script>

<style scoped>
.files { display: flex; flex-direction: column; position: relative; }

/* 顶部工具条：范围切换 + 面包屑；与内容间距 10 */
.file-bar {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  margin-bottom: 10px;
  flex-shrink: 0;
}

/* 范围切换：L2 内嵌容器（白 .42 + 1px line + r10），选中项 L3 白底 + 微阴影 */
.scope-switch {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 30px;
  padding: 2px;
  flex-shrink: 0;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.42);
}
.scope-tab {
  height: 24px;
  padding: 0 10px;
  border: none;
  border-radius: 8px;
  background: transparent;
  box-shadow: none;
  font-size: 12px;
  font-weight: 500;
  color: var(--ink-3);
  line-height: 1;
  transition: background var(--dur-1, 150ms), color var(--dur-1, 150ms), box-shadow var(--dur-1, 150ms);
}
.scope-tab:hover { background: rgba(255, 255, 255, 0.62); color: var(--ink); }
.scope-tab.on {
  background: #fff;
  color: var(--ink);
  font-weight: 620;
  box-shadow: 0 1px 3px rgba(14, 31, 56, 0.12);
}
.scope-tab.on:hover { background: #fff; }
.scope-tab:focus-visible { box-shadow: 0 0 0 2px rgba(11, 99, 246, 0.35); }

/* 面包屑行：高 28、无边框 */
.crumbs-row {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  min-width: 0;
  min-height: 28px;
  flex-shrink: 1;
}
.crumbs-spacer { flex: 1; min-width: 8px; }
.crumb {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 100%;
  border: none;
  background: transparent;
  padding: 2px 4px;
  border-radius: 7px;
  font-size: 12.5px;
  color: var(--ink-2);
  line-height: 1.4;
  overflow: hidden;
  text-overflow: ellipsis;
}
.crumb:hover { background: rgba(255, 255, 255, 0.5); border-color: transparent; color: var(--ink); }
.crumb.current { color: var(--ink); font-weight: 620; cursor: default; }
.crumb.current:hover { background: transparent; }
.crumb-ellipsis { font-size: 12.5px; color: var(--ink-3); padding: 0 2px; }
.chev { width: 12px; height: 12px; fill: none; stroke: var(--ink-3); stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; flex-shrink: 0; }
.crumb-refresh {
  width: 28px;
  height: 28px;
  padding: 0;
  justify-content: center;
  border-radius: 8px;
  border-color: transparent;
  background: transparent;
}
.crumb-refresh:hover { background: rgba(255, 255, 255, 0.55); }
.crumb-refresh .icon { width: 15px; height: 15px; }

/* ≥769 选中条：L3（白底 + 微阴影），通栏 40px */
.sel-bar {
  display: none;
  margin-bottom: 10px;
  min-height: 40px;
  flex-shrink: 0;
  align-items: center;
  gap: 10px;
  padding: 4px 8px 4px 12px;
  border-radius: 10px;
  background: #fff;
  border: 1px solid var(--line);
  box-shadow: 0 2px 8px rgba(14, 31, 56, 0.05);
}
@media (min-width: 769px) {
  .sel-bar { display: flex; }
}
.sel-name {
  flex: 0 1 auto;
  min-width: 0;
  font-size: 13px;
  font-weight: 550;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sel-size {
  flex-shrink: 0;
  font-size: 12px;
  color: var(--ink-3);
  font-variant-numeric: tabular-nums;
  margin-right: auto;
}
.sel-actions { display: flex; align-items: center; gap: 6px; flex-shrink: 0; }
.sel-actions .primary,
.sel-actions .ghost {
  height: 32px;
  padding: 0 12px;
  border-radius: 9px;
  font-size: 12.5px;
}

/* ≤768 浮动选中条 */
.sel-float {
  display: none;
}

.notice {
  margin-bottom: 10px;
  padding: 9px 12px;
  border-radius: 10px;
  display: flex;
  align-items: flex-start;
  gap: 8px;
  font-size: 12.5px;
  line-height: 1.5;
  background: var(--accent-soft);
  color: var(--accent-strong);
  border: 1px solid rgba(11, 99, 246, 0.14);
}
.notice.error { background: var(--danger-soft); color: var(--danger); border-color: rgba(201, 51, 43, 0.16); }
.notice .icon { margin-top: 1px; }

.content { flex: 1 0 auto; display: flex; flex-direction: column; padding-top: 2px; }

.cols, .row, .sk-row {
  display: grid;
  grid-template-columns: 22px minmax(0, 1fr) 92px 148px;
  align-items: center;
  column-gap: 10px;
}
.cols {
  margin: 0 0 6px;
  padding: 0 12px 8px;
  font-size: 11.5px;
  font-weight: 550;
  color: var(--ink-3);
  letter-spacing: 0.02em;
  border-bottom: 1px solid var(--line);
}
.col-size, .col-time { text-align: right; }

.list { padding: 0 0 4px; }
.row {
  height: 42px;
  padding: 0 12px;
  border-radius: 9px;
  cursor: default;
  user-select: none;
  transition: background var(--dur-1, 150ms);
  outline: none;
}
.row:hover { background: rgba(255, 255, 255, 0.48); }
.row:focus-visible { box-shadow: inset 0 0 0 2px rgba(11, 99, 246, 0.4); }
.row.selected { background: var(--accent-soft); box-shadow: inset 0 0 0 1px rgba(11, 99, 246, 0.14); }
.row.selected .name { font-weight: 550; }

.ficon {
  width: 18px;
  height: 18px;
  fill: none;
  stroke: var(--ink-3);
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.ficon.dir { stroke: var(--accent); fill: var(--accent-soft); }
.row.selected .ficon { stroke: var(--accent); }

.name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13.5px; }
.size, .time { text-align: right; font-size: 12px; color: var(--ink-3); white-space: nowrap; font-variant-numeric: tabular-nums; }

.skeleton { padding: 2px 0; }
.sk-row { height: 42px; padding: 0 12px; }
.sk { display: block; height: 9px; border-radius: 6px; background: rgba(14, 31, 56, 0.09); animation: pulse 1.5s ease-in-out infinite; }
.sk-ic { width: 18px; height: 18px; border-radius: 6px; }
.sk-name { max-width: 100%; }
.sk-meta { width: 48px; justify-self: end; }
.sk-time { width: 92px; justify-self: end; }
@keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.42; } }

.empty {
  flex: 1;
  min-height: 220px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 24px;
  text-align: center;
}
.empty-icon {
  width: 46px;
  height: 46px;
  border-radius: 14px;
  display: grid;
  place-items: center;
  background: rgba(255, 255, 255, 0.5);
  border: 1px solid var(--line);
}
.empty-icon svg { width: 22px; height: 22px; fill: none; stroke: var(--ink-3); stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
.empty-title { margin-top: 12px; font-size: 13.5px; font-weight: 550; }
.empty-sub { margin-top: 4px; font-size: 12px; color: var(--ink-3); }

.link-bar {
  margin-top: 10px;
  padding: 9px 12px;
  display: flex;
  align-items: center;
  gap: 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.55);
  border: 1px solid var(--line);
  box-shadow: 0 4px 16px rgba(14, 31, 56, 0.05);
  flex-shrink: 0;
}
.link-info { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 10px; }
.link-label { flex-shrink: 0; font-size: 11px; letter-spacing: 0.04em; color: var(--ink-3); }
.link-info a {
  min-width: 0;
  font-size: 12px;
  color: var(--accent-strong);
  text-decoration: none;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.link-info a:hover { text-decoration: underline; }
.link-bar button { flex-shrink: 0; font-size: 12px; padding: 5px 10px; border: 1px solid var(--line); background: rgba(255, 255, 255, 0.65); color: var(--ink); }
.link-bar button:hover { background: #fff; }

.foot-hint {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: 12px;
  font-size: 11.5px;
  color: var(--ink-3);
}
.sep-dot { opacity: 0.6; }

@media (max-width: 768px) {
  .cols, .row, .sk-row { grid-template-columns: 22px minmax(0, 1fr) 78px; }
  .col-time, .time, .sk-time { display: none; }
  .list { padding-bottom: 64px; }
  .link-info { flex-direction: column; align-items: flex-start; gap: 2px; }

  .sel-float {
    display: flex;
    align-items: center;
    gap: 10px;
    position: sticky;
    bottom: 10px;
    z-index: 2;
    margin: 8px -4px 0;
    min-height: 48px;
    padding: 0 12px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.92);
    border: 1px solid var(--line);
    box-shadow: 0 10px 30px rgba(24, 44, 84, 0.16);
    animation: sel-float-in var(--dur-1, 150ms) cubic-bezier(0.4, 0, 0.2, 1);
  }
  .sf-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .sf-name { font-size: 12.5px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sf-size { font-size: 12px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .sel-float .primary { height: 32px; padding: 0 12px; border-radius: 9px; font-size: 12.5px; flex-shrink: 0; }
  .sel-float .ghost { height: 32px; padding: 0 10px; border-radius: 9px; font-size: 12.5px; flex-shrink: 0; }
}

@media (max-width: 640px) {
  .hint-2, .sep-dot { display: none; }
  /* 窄屏：范围切换独占一行，面包屑整行可用，避免 390px 横向溢出 */
  .file-bar { flex-wrap: wrap; row-gap: 8px; }
  .crumbs-row { flex: 1 1 100%; }
}

@keyframes sel-float-in {
  from { opacity: 0; transform: translateY(6px); }
  to { opacity: 1; transform: translateY(0); }
}

@media (prefers-reduced-motion: reduce) {
  .sk { animation: none; }
  .sel-float { animation: none; }
}

@media (pointer: coarse) {
  .crumb-refresh { width: 44px; height: 44px; }
  .crumb { padding: 6px 6px; }
  .row { height: 48px; }
  .scope-switch { height: 36px; }
  .scope-tab { height: 30px; padding: 0 12px; }
}
</style>
