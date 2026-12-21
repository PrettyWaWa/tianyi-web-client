<template>
  <div class="files glass">
    <div class="toolbar">
      <div class="crumbs">
        <button v-for="(c, i) in crumbs" :key="c.id" class="crumb" @click="go(i)">
          {{ c.name }}<span v-if="i < crumbs.length - 1" class="sep">/</span>
        </button>
      </div>
      <div class="tools">
        <button @click="reload" title="刷新">
          <svg class="icon" viewBox="0 0 24 24"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4"/></svg>
        </button>
        <button
          @click="downloadSelected"
          :disabled="!canDownload || linkLoading"
          :title="canDownload ? '获取直链' : '请选择一个文件（目录不支持直链）'"
        >
          <svg class="icon" viewBox="0 0 24 24"><path d="M12 4v12m0 0 4-4m-4 4-4-4M4 20h16"/></svg>
          {{ linkLoading ? '获取中…' : '直链' }}
        </button>
      </div>
    </div>

    <div v-if="error" class="banner error">{{ error }}</div>
    <div v-else-if="auth.message && !auth.logged_in" class="banner">{{ auth.message }}</div>

    <div class="list" v-if="!loading && entries.length">
      <div
        v-for="f in entries" :key="f.id"
        class="row" :class="{ selected: selected === f.id }"
        @dblclick="open(f)" @click="select(f)"
      >
        <svg class="icon ficon" viewBox="0 0 24 24">
          <path v-if="f.is_dir" d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>
          <template v-else>
            <path d="M6 3h8l4 4v14a0 0 0 0 1 0 0H6a0 0 0 0 1 0 0z" style="display:none"/>
            <path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/>
            <path d="M14 3v5h5"/>
          </template>
        </svg>
        <span class="name">{{ f.name }}</span>
        <span class="meta">{{ f.is_dir ? '' : formatSize(f.size) }}</span>
        <span class="meta time">{{ f.modified }}</span>
      </div>
    </div>
    <div v-else-if="loading" class="empty">加载中…</div>
    <div v-else-if="!error" class="empty">此文件夹为空</div>

    <div v-if="directUrl" class="direct glass">
      <span>直链：</span>
      <a :href="directUrl" target="_blank" rel="noopener">{{ directUrl }}</a>
      <button @click="copy">复制</button>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { api } from '../api'

const props = defineProps({ auth: Object })
const entries = ref([])
const error = ref('')
const loading = ref(false)
const selected = ref(null)
const directUrl = ref('')
const linkLoading = ref(false)
const crumbs = ref([{ id: -11, name: '个人云' }])

const parentId = computed(() => crumbs.value[crumbs.value.length - 1].id)
const selectedEntry = computed(() => entries.value.find(e => e.id === selected.value) || null)
const canDownload = computed(() => !!selectedEntry.value && !selectedEntry.value.is_dir)

// 请求序号：只接受最新一次请求的响应，防止快速切换目录/选中文件时旧响应覆盖新状态
let listSeq = 0
let linkSeq = 0

function clearLink() {
  linkSeq++
  directUrl.value = ''
  linkLoading.value = false
}

function clearSelection() {
  selected.value = null
  clearLink()
}

async function reload() {
  const seq = ++listSeq
  const target = parentId.value
  clearSelection()
  error.value = ''
  entries.value = []
  loading.value = true
  try {
    const list = await api.listFiles(target)
    if (seq !== listSeq) return
    entries.value = Array.isArray(list) ? list : []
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
})

function open(f) {
  if (!f.is_dir) return
  crumbs.value.push({ id: f.id, name: f.name })
  reload()
}
function go(i) {
  crumbs.value = crumbs.value.slice(0, i + 1)
  reload()
}

function select(f) {
  if (selected.value === f.id) return
  selected.value = f.id
  error.value = ''
  clearLink()
}

async function downloadSelected() {
  const target = selectedEntry.value
  if (!target || target.is_dir) return
  const seq = ++linkSeq
  directUrl.value = ''
  linkLoading.value = true
  error.value = ''
  try {
    const r = await api.downloadUrl(target.id)
    if (seq !== linkSeq) return
    directUrl.value = r.url
  } catch (e) {
    if (seq !== linkSeq) return
    error.value = e?.message || '获取直链失败'
  } finally {
    if (seq === linkSeq) linkLoading.value = false
  }
}
async function copy() {
  navigator.clipboard?.writeText(directUrl.value)
}

function formatSize(n) {
  if (n >= 1 << 30) return (n / (1 << 30)).toFixed(1) + ' GB'
  if (n >= 1 << 20) return (n / (1 << 20)).toFixed(1) + ' MB'
  if (n >= 1 << 10) return (n / (1 << 10)).toFixed(1) + ' KB'
  return n + ' B'
}
</script>

<style scoped>
.files { flex: 1; display: flex; flex-direction: column; overflow: hidden; }
.toolbar { display: flex; align-items: center; justify-content: space-between; padding: 12px 16px; border-bottom: 1px solid var(--glass-border); }
.crumbs { display: flex; align-items: center; flex-wrap: wrap; }
.crumb { border: none; background: transparent; padding: 4px 6px; color: var(--fg-dim); }
.crumb:last-child { color: var(--fg); }
.sep { margin-left: 6px; color: var(--fg-dim); }
.tools { display: flex; gap: 8px; }
.banner { margin: 12px 16px 0; padding: 10px 14px; border-radius: 12px; background: rgba(255,255,255,0.08); font-size: 13px; color: var(--fg-dim); }
.banner.error { background: rgba(255,106,106,0.16); color: #ffb3b3; }
.list { flex: 1; overflow-y: auto; padding: 8px 10px; }
.row { display: flex; align-items: center; gap: 10px; padding: 9px 12px; border-radius: 12px; cursor: pointer; }
.row:hover { background: rgba(255,255,255,0.08); }
.row.selected { background: var(--accent-soft); }
.ficon { width: 18px; height: 18px; flex-shrink: 0; color: var(--accent); }
.name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13.5px; }
.meta { font-size: 12px; color: var(--fg-dim); flex-shrink: 0; }
.meta.time { width: 150px; text-align: right; }
.empty { flex: 1; display: flex; align-items: center; justify-content: center; color: var(--fg-dim); font-size: 13px; }
.direct { margin: 10px 16px 14px; padding: 10px 14px; font-size: 12.5px; display: flex; align-items: center; gap: 8px; overflow: hidden; }
.direct a { color: var(--accent); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-decoration: none; }
</style>
