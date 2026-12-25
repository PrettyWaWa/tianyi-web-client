<template>
  <div class="music-settings">
    <!-- 载入 / 操作错误 -->
    <div v-if="loadError" class="err standalone" role="alert">
      <span class="err-text">{{ loadError }}</span>
      <button type="button" class="ghost sm" :disabled="loading" @click="load">重试</button>
    </div>
    <div v-else-if="error" class="err standalone" role="alert">
      <span class="err-text">{{ error }}</span>
    </div>

    <!-- 状态卡 -->
    <div class="l2 rows">
      <div class="row">
        <span class="label">Emby 接口</span>
        <span class="value" :class="{ ok: settings && settings.enabled }">
          {{ settings ? (settings.enabled ? '已启用' : '已停用') : '—' }}
        </span>
      </div>
      <div class="row">
        <span class="label">运行状态</span>
        <span class="value" :class="stateClass">{{ stateText }}</span>
      </div>
      <div class="row">
        <span class="label">音乐库统计</span>
        <span class="value num">{{ countsText }}</span>
      </div>
      <div class="row">
        <span class="label">上次扫描</span>
        <span class="value">{{ scannedAtText }}</span>
      </div>
      <div v-if="settings && settings.status === 'error' && settings.error" class="row err-row" role="alert">
        <span class="err-text">{{ settings.error }}</span>
      </div>
    </div>

    <!-- 开关 + 登录凭据 -->
    <div class="l2 rows">
      <div class="row">
        <span class="label">启用 Emby 兼容接口</span>
        <button
          type="button"
          role="switch"
          class="switch"
          :class="{ on: settings && settings.enabled }"
          :aria-checked="settings ? settings.enabled : false"
          :aria-label="settings && settings.enabled ? '停用 Emby 兼容接口' : '启用 Emby 兼容接口'"
          :disabled="saving || loading"
          @click="toggleEnabled"
        >{{ settings && settings.enabled ? '已启用' : '未启用' }}</button>
      </div>
      <div class="row field">
        <span class="label">用户名</span>
        <input
          v-model="usernameDraft"
          type="text"
          autocomplete="off"
          spellcheck="false"
          aria-label="Emby 用户名"
        />
      </div>
      <div class="row field">
        <span class="label">密码</span>
        <input
          v-model="passwordDraft"
          type="password"
          autocomplete="new-password"
          placeholder="留空表示不修改"
          aria-label="Emby 密码（留空表示不修改）"
        />
      </div>
      <div class="row">
        <span class="cred-hint">{{ settings && settings.has_password ? '已设置密码' : '尚未设置密码' }}</span>
        <button
          type="button"
          class="ghost sm"
          :disabled="saving || loading"
          @click="saveCredentials"
        >{{ saving ? '保存中…' : '保存凭据' }}</button>
      </div>
    </div>

    <!-- 音乐库目录 -->
    <div class="l2 rows">
      <div class="row">
        <span class="label">音乐库目录</span>
        <span class="value">{{ folderText }}</span>
      </div>
      <div class="row">
        <span class="label">所属范围</span>
        <span class="value">{{ scopeText }}</span>
      </div>
      <div class="row">
        <span class="row-actions">
          <button
            type="button"
            class="ghost sm"
            :aria-expanded="browserOpen"
            aria-controls="music-dir-browser"
            @click="toggleBrowser"
          >{{ browserOpen ? '收起目录选择' : '更换目录' }}</button>
          <button
            type="button"
            class="ghost sm"
            :disabled="!settings || !settings.enabled || settings.status === 'scanning'"
            :title="rescanTitle"
            @click="rescan"
          >{{ settings && settings.status === 'scanning' ? '扫描中…' : '重新扫描' }}</button>
        </span>
      </div>
    </div>

    <!-- 目录浏览（内嵌折叠面板，非 modal） -->
    <div v-if="browserOpen" id="music-dir-browser" class="l2 browser">
      <div class="browser-bar">
        <button
          type="button"
          class="ghost sm"
          :disabled="!canGoUp || browserLoading"
          aria-label="返回上级目录"
          @click="goUp"
        >返回上级</button>
        <span class="browser-path" :title="browserPathText">{{ browserPathText }}</span>
      </div>
      <div v-if="browserLoading" class="browser-tip">正在读取目录…</div>
      <div v-else-if="browserError" class="browser-tip err" role="alert">{{ browserError }}</div>
      <ul v-else-if="browserDirs.length" class="browser-list" role="list">
        <li v-for="d in browserDirs" :key="d.id" class="browser-item" role="listitem">
          <button type="button" class="dir-name" :title="d.name" @click="enterDir(d)">
            <svg class="dicon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z" />
            </svg>
            <span class="dir-label">{{ d.name }}</span>
          </button>
          <button
            type="button"
            class="ghost sm"
            :disabled="saving"
            :aria-label="`将 ${d.name} 设为音乐库根目录`"
            @click="chooseDir(d)"
          >设为库根目录</button>
        </li>
      </ul>
      <div v-else class="browser-tip">这个目录下没有子文件夹</div>
    </div>

    <!-- 连接信息 -->
    <div class="l2 rows">
      <div class="row">
        <span class="label">Emby 地址</span>
        <span class="value mono">{{ serverUrl }}</span>
      </div>
      <div v-if="isLocalOnly" class="row note-row">当前仅本机可访问；手机等局域网设备需在 config.json 中将 host 改为 0.0.0.0 并重启服务</div>
      <div class="row note-row">在 Symfonium / Finamp / Emby 官方 App 中手动添加服务器，填入上述地址和上面设置的用户名密码即可，播放时音频直连天翼云盘</div>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { api } from '../api'
import { formatDateTime } from '../utils/format'
import { toast as pushToast } from '../store/toast'

// ---------- 状态 ----------
const settings = ref(null)      // 规范化后的 /api/music/settings
const loading = ref(false)
const loadError = ref('')
const error = ref('')           // 保存 / 扫描等操作错误
const saving = ref(false)
const usernameDraft = ref('')
const passwordDraft = ref('')

// 目录浏览器
const browserOpen = ref(false)
const browserLoading = ref(false)
const browserError = ref('')
const browserDirs = ref([])
const browserTrail = ref([])    // [{ id, name }]，从 scope 根到当前目录

let pollTimer = null
const POLL_INTERVAL = 2000

// ---------- 规范化 ----------
const STATUSES = ['idle', 'scanning', 'ready', 'error']

function applySettings(raw) {
  const r = raw && typeof raw === 'object' ? raw : {}
  const c = r.counts && typeof r.counts === 'object' ? r.counts : {}
  settings.value = {
    enabled: !!r.enabled,
    username: typeof r.username === 'string' ? r.username : '',
    has_password: !!r.has_password,
    scope: r.scope === 'family' ? 'family' : 'personal',
    folder_id: typeof r.folder_id === 'string' ? r.folder_id : '',
    folder_name: typeof r.folder_name === 'string' ? r.folder_name : '',
    listen_host: typeof r.listen_host === 'string' ? r.listen_host : '',
    port: Number.isFinite(Number(r.port)) && Number(r.port) > 0 ? Number(r.port) : null,
    status: STATUSES.includes(r.status) ? r.status : 'idle',
    error: typeof r.error === 'string' ? r.error : '',
    scanned_at: typeof r.scanned_at === 'string' && r.scanned_at ? r.scanned_at : null,
    counts: {
      artists: Number(c.artists) || 0,
      albums: Number(c.albums) || 0,
      tracks: Number(c.tracks) || 0
    }
  }
}

function normCounts(c) {
  const o = c && typeof c === 'object' ? c : {}
  return {
    artists: Number(o.artists) || 0,
    albums: Number(o.albums) || 0,
    tracks: Number(o.tracks) || 0
  }
}

// ---------- 展示 ----------
const stateText = computed(() => {
  const s = settings.value
  if (!s) return '—'
  if (!s.enabled) return '未启用'
  if (s.status === 'scanning') return '扫描中'
  if (s.status === 'ready') return '就绪'
  if (s.status === 'error') return '出错'
  return '待机'
})

const stateClass = computed(() => {
  const s = settings.value
  if (!s || !s.enabled) return ''
  if (s.status === 'error') return 'danger'
  if (s.status === 'ready') return 'ok'
  if (s.status === 'scanning') return 'accent'
  return ''
})

const countsText = computed(() => {
  const c = settings.value ? settings.value.counts : { artists: 0, albums: 0, tracks: 0 }
  return `${c.artists} 位歌手 · ${c.albums} 张专辑 · ${c.tracks} 首曲目`
})

const scannedAtText = computed(() => formatDateTime(settings.value ? settings.value.scanned_at : null))

const scopeText = computed(() => (settings.value && settings.value.scope === 'family' ? '家庭云' : '个人云'))

const folderText = computed(() => {
  const s = settings.value
  if (!s) return '—'
  if (s.folder_name) return s.folder_name
  if (s.folder_id) return `目录 ${s.folder_id}`
  return '未选择'
})

const serverUrl = computed(() => {
  const s = settings.value
  if (!s || !s.listen_host || !s.port) return '—'
  return `http://${s.listen_host}:${s.port}`
})

const isLocalOnly = computed(() => {
  const h = settings.value ? settings.value.listen_host : ''
  return h === '127.0.0.1' || h === 'localhost'
})

const rescanTitle = computed(() => {
  const s = settings.value
  if (!s || !s.enabled) return '请先启用 Emby 兼容接口'
  if (s.status === 'scanning') return '正在扫描音乐库'
  return '重新扫描音乐库'
})

// ---------- 读取 / 轮询 ----------
async function load() {
  loading.value = true
  loadError.value = ''
  try {
    applySettings(await api.musicSettings())
    usernameDraft.value = settings.value.username
    syncPolling()
  } catch (e) {
    loadError.value = (e && e.message) ? String(e.message) : '读取音乐服务器设置失败'
  } finally {
    loading.value = false
  }
}

function syncPolling() {
  const s = settings.value
  const scanning = !!(s && s.enabled && s.status === 'scanning')
  if (scanning && pollTimer === null) {
    pollTimer = setInterval(pollStatus, POLL_INTERVAL)
  } else if (!scanning && pollTimer !== null) {
    clearInterval(pollTimer)
    pollTimer = null
  }
}

async function pollStatus() {
  if (pollTimer === null) return
  try {
    const st = await api.musicStatus()
    if (settings.value && st && typeof st === 'object') {
      settings.value.status = STATUSES.includes(st.status) ? st.status : settings.value.status
      settings.value.error = typeof st.error === 'string' ? st.error : ''
      settings.value.scanned_at = typeof st.scanned_at === 'string' && st.scanned_at ? st.scanned_at : settings.value.scanned_at
      settings.value.counts = normCounts(st.counts)
    }
  } catch {
    /* 单次轮询失败静默，下一轮继续 */
  }
  syncPolling()
}

// ---------- 保存 ----------
async function save(patch) {
  const s = settings.value
  if (!s || saving.value) return false
  saving.value = true
  error.value = ''
  try {
    // password 传空串表示保持不变；只覆盖传入的字段
    const payload = {
      enabled: s.enabled,
      username: s.username,
      password: '',
      scope: s.scope,
      folder_id: s.folder_id,
      folder_name: s.folder_name,
      ...patch
    }
    applySettings(await api.saveMusicSettings(payload))
    usernameDraft.value = settings.value.username
    syncPolling()
    return true
  } catch (e) {
    error.value = (e && e.message) ? String(e.message) : '保存音乐服务器设置失败'
    return false
  } finally {
    saving.value = false
  }
}

async function toggleEnabled() {
  const s = settings.value
  if (!s) return
  const next = !s.enabled
  if (await save({ enabled: next })) {
    pushToast(next ? '已启用 Emby 兼容接口' : '已停用 Emby 兼容接口', next ? 'ok' : 'info')
  }
}

async function saveCredentials() {
  if (!settings.value) return
  const ok = await save({ username: usernameDraft.value.trim(), password: passwordDraft.value })
  if (ok) {
    passwordDraft.value = ''
    pushToast('凭据已保存', 'ok')
  }
}

// ---------- 目录浏览 ----------
function rootId() {
  return settings.value && settings.value.scope === 'family' ? '' : '-11'
}

function toggleBrowser() {
  browserOpen.value = !browserOpen.value
  if (browserOpen.value) {
    browserTrail.value = [{ id: rootId(), name: scopeText.value }]
    loadBrowser()
  }
}

const canGoUp = computed(() => browserTrail.value.length > 1)
const browserPathText = computed(() => browserTrail.value.map(x => x.name).join(' / '))

async function loadBrowser() {
  const cur = browserTrail.value[browserTrail.value.length - 1]
  if (!cur) return
  browserLoading.value = true
  browserError.value = ''
  try {
    const list = await api.listFiles(cur.id, settings.value ? settings.value.scope : 'personal')
    browserDirs.value = (Array.isArray(list) ? list : []).filter(x => x && x.is_dir)
  } catch (e) {
    browserDirs.value = []
    browserError.value = (e && e.message) ? String(e.message) : '读取目录失败'
  } finally {
    browserLoading.value = false
  }
}

function enterDir(d) {
  if (browserLoading.value) return
  browserTrail.value.push({ id: d.id, name: d.name })
  loadBrowser()
}

function goUp() {
  if (!canGoUp.value || browserLoading.value) return
  browserTrail.value.pop()
  loadBrowser()
}

async function chooseDir(d) {
  if (!settings.value || saving.value) return
  const ok = await save({ scope: settings.value.scope, folder_id: d.id, folder_name: d.name })
  if (ok) {
    pushToast(`音乐库目录已设为「${d.name}」，可点击重新扫描`, 'ok')
    browserOpen.value = false
  }
}

// ---------- 重新扫描 ----------
async function rescan() {
  const s = settings.value
  if (!s || !s.enabled || s.status === 'scanning') return
  error.value = ''
  try {
    await api.musicRescan()
    s.status = 'scanning'
    s.error = ''
    syncPolling()
    pushToast('已开始扫描音乐库', 'ok')
  } catch (e) {
    error.value = (e && e.message) ? String(e.message) : '触发扫描失败'
  }
}

onMounted(load)
onBeforeUnmount(() => {
  if (pollTimer !== null) {
    clearInterval(pollTimer)
    pollTimer = null
  }
})
</script>

<style scoped>
.music-settings { display: flex; flex-direction: column; gap: 12px; }

.rows { display: flex; flex-direction: column; }
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 48px;
  padding: 11px 16px;
  border-bottom: 1px solid var(--separator);
  font-size: var(--fs-3);
}
.row:last-child { border-bottom: none; }
.label { color: var(--text-2); flex-shrink: 0; }
.value { color: var(--text-1); text-align: right; overflow-wrap: anywhere; }
.value.num { font-variant-numeric: tabular-nums; }
.value.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: var(--fs-2);
  color: var(--text-2);
}
/* 语义色做文字：浅底用 *-text 变体（§8.4） */
.value.ok { color: var(--ok-text); }
.value.danger { color: var(--danger); }
.value.accent { color: var(--accent); }

/* 说明性小字行 */
.note-row {
  align-items: flex-start;
  min-height: 0;
  padding: 10px 16px;
  font-size: var(--fs-2);
  line-height: 1.6;
  color: var(--text-2);
  text-align: left;
}

/* 开关（与插件中心一致：role="switch"） */
.switch {
  height: 26px;
  padding: 0 12px;
  border-radius: 999px;
  font-size: var(--fs-2);
  font-weight: var(--fw-medium);
  background: var(--fill-2);
  border: 1px solid transparent;
  color: var(--text-2);
  box-shadow: none;
}
.switch:hover { background: var(--fill-3); border-color: transparent; color: var(--text-1); }
.switch.on {
  background: var(--accent-soft);
  border-color: transparent;
  color: var(--accent-strong);
}
.switch.on:hover { background: var(--accent-soft-2); }
.switch:disabled { opacity: 0.55; }

/* 凭据输入行 */
.field input {
  flex: 0 1 240px;
  width: auto;
  max-width: 62%;
  padding: 7px 10px;
  font-size: var(--fs-2);
  border-radius: var(--radius-s);
}
.cred-hint { font-size: var(--fs-2); color: var(--text-3); }
.row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 8px; flex: 1; }

/* 目录浏览（内嵌折叠面板） */
.browser { display: flex; flex-direction: column; }
.browser-bar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 14px;
  border-bottom: 1px solid var(--separator);
}
.browser-path {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-2);
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: right;
}
.browser-tip { padding: 14px 16px; font-size: var(--fs-2); color: var(--text-3); }
.browser-tip.err { color: var(--danger); }
.browser-list {
  list-style: none;
  margin: 0;
  padding: 0;
  max-height: 264px;
  overflow-y: auto;
}
.browser-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-height: 44px;
  padding: 4px 10px 4px 14px;
  border-bottom: 1px solid var(--separator);
}
.browser-item:last-child { border-bottom: none; }
.dir-name {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  padding: 5px 6px;
  border-radius: var(--radius-s);
  font-size: var(--fs-3);
  color: var(--text-1);
  text-align: left;
  box-shadow: none;
}
.dir-name:hover { background: var(--fill-1); border-color: transparent; }
.dicon {
  width: 16px;
  height: 16px;
  flex-shrink: 0;
  fill: var(--accent-soft);
  stroke: var(--accent);
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.dir-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.browser-item .ghost { flex-shrink: 0; }

/* 错误展示 */
.err {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border-radius: var(--radius-m);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-2);
  line-height: 1.5;
}
.err-text { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.err button { flex-shrink: 0; }
.err-row { color: var(--danger); font-size: var(--fs-2); }

/* 触摸设备 */
@media (pointer: coarse) {
  .switch { height: 36px; padding: 0 14px; }
  .browser-item { min-height: 52px; }
}

/* 窄屏 */
@media (max-width: 640px) {
  .row.field { flex-wrap: wrap; }
  .field input { flex: 1 1 100%; max-width: 100%; }
  .row-actions { justify-content: stretch; }
  .row-actions .ghost { flex: 1; justify-content: center; }
}
</style>
