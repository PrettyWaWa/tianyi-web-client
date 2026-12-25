<template>
  <div ref="rootEl" class="page-body music-page">
    <p class="lede">浏览云盘曲库并在线试听，音频直连天翼云盘</p>

    <!-- 状态条 -->
    <div v-if="lib" class="l2 status-bar">
      <span class="dot" :class="phase" aria-hidden="true"></span>
      <span v-if="phase === 'scanning'" class="mini-spin" aria-hidden="true"></span>
      <span class="status-text">{{ statusText }}</span>
      <span class="status-counts">{{ countsText }}</span>
      <span class="status-spacer"></span>
      <button type="button" class="ghost sm" :disabled="!canRescan" @click="rescan">重新扫描</button>
    </div>

    <!-- 搜索（仅就绪态，本地过滤当前层级） -->
    <label v-if="phase === 'ready'" class="search-row">
      <svg class="search-ic" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="11" cy="11" r="6.5" />
        <path d="m16 16 4 4" />
      </svg>
      <input
        v-model="searchInput"
        type="search"
        placeholder="搜索歌手、专辑或曲目"
        aria-label="搜索歌手、专辑或曲目"
        autocomplete="off"
        @keydown.escape.prevent="clearSearch"
      />
    </label>

    <!-- 加载 / 扫描骨架：5 行 48px shimmer -->
    <div v-if="phase === 'loading' || phase === 'scanning'" class="l2 skel-list" role="status">
      <div v-for="i in 5" :key="i" class="skel-row" aria-hidden="true"></div>
    </div>
    <p v-if="phase === 'scanning'" class="scan-hint" role="status">正在扫描音乐库，完成后即可浏览曲库</p>

    <!-- 未启用：dashed 空态卡 -->
    <div v-else-if="phase === 'disabled'" class="empty-card">
      <span class="empty-ic" aria-hidden="true">
        <svg viewBox="0 0 24 24"><path v-for="(d, i) in NOTE_ICON" :key="i" :d="d" /></svg>
      </span>
      <div class="empty-body">
        <p class="empty-title">音乐服务器未启用</p>
        <p class="empty-sub">在下方「详细设置」中启用 Emby 兼容接口后即可在线试听</p>
      </div>
      <button type="button" class="ghost sm" @click="goSettings">去设置</button>
    </div>

    <!-- 出错 -->
    <div v-else-if="phase === 'error'" class="err-box" role="alert">
      <span class="err-text">{{ errorText }}</span>
      <button type="button" class="ghost sm" @click="load(false)">重试</button>
    </div>

    <!-- 就绪但曲库为空 -->
    <div v-else-if="phase === 'empty'" class="empty-card">
      <span class="empty-ic" aria-hidden="true">
        <svg viewBox="0 0 24 24"><path v-for="(d, i) in NOTE_ICON" :key="i" :d="d" /></svg>
      </span>
      <div class="empty-body">
        <p class="empty-title">曲库还是空的</p>
        <p class="empty-sub">音乐库中还没有扫描到曲目，扫描完成后即可浏览</p>
      </div>
      <button type="button" class="primary sm" :disabled="!canRescan" @click="rescan">重新扫描</button>
    </div>

    <!-- 就绪：三层钻取 -->
    <template v-else-if="phase === 'ready'">
      <!-- 面包屑 + 返回上级（层 2/3） -->
      <div v-if="level > 1" class="crumb-row">
        <button type="button" class="ghost sm back-btn" aria-label="返回上级" @click="goBack">
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M14.5 6 8.5 12l6 6" /></svg>
          返回上级
        </button>
        <nav class="crumbs" aria-label="曲库位置">
          <ol>
            <li><button type="button" class="crumb-link" @click="jumpLevel(1)">歌手</button></li>
            <li :aria-current="level === 2 ? 'page' : undefined">
              <button v-if="level === 3" type="button" class="crumb-link" @click="jumpLevel(2)">{{ selectedArtist?.name }}</button>
              <span v-else class="crumb-cur">{{ selectedArtist?.name }}</span>
            </li>
            <li v-if="level === 3" aria-current="page"><span class="crumb-cur">{{ selectedAlbum?.name }}</span></li>
          </ol>
        </nav>
      </div>

      <!-- 层 1：歌手列表 -->
      <div v-if="level === 1" class="l2 rows">
        <button v-for="a in visibleArtists" :key="a.id" type="button" class="arow" @click="openArtist(a)">
          <span class="arow-name">{{ a.name }}</span>
          <span class="arow-meta">{{ a.track_count || 0 }} 首</span>
          <svg class="icon chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
        </button>
        <p v-if="!visibleArtists.length" class="none-tip">没有匹配的歌手</p>
      </div>

      <!-- 层 2：专辑卡片（两列，≤720 单列） -->
      <div v-else-if="level === 2" class="album-grid">
        <button v-for="al in visibleAlbums" :key="al.id" type="button" class="l2 acard" @click="openAlbum(al)">
          <span class="cover" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path v-for="(d, i) in NOTE_ICON" :key="i" :d="d" /></svg>
          </span>
          <span class="acard-body">
            <span class="acard-name">{{ al.name }}</span>
            <span class="acard-meta">{{ al.track_count || 0 }} 首</span>
          </span>
        </button>
        <p v-if="!visibleAlbums.length" class="none-tip span-2">没有匹配的专辑</p>
      </div>

      <!-- 层 3：曲目列表 -->
      <div v-else class="l2 rows">
        <div
          v-for="t in visibleTracks"
          :key="t.id"
          class="trow"
          role="button"
          tabindex="0"
          :class="{ current: isCurrentTrack(t) }"
          :aria-label="`播放 ${t.title}，${t.artist}，${t.album}`"
          :aria-current="isCurrentTrack(t) ? 'true' : undefined"
          @click="playRow(t)"
          @keydown.enter.prevent="playRow(t)"
          @keydown.space.prevent="playRow(t)"
        >
          <span class="t-lead" aria-hidden="true">
            <span v-if="isCurrentTrack(t) && playState === 'playing'" class="eq"><i></i><i></i><i></i></span>
            <svg v-else class="t-play" viewBox="0 0 24 24"><path d="M8 5.5v13l11-6.5Z" /></svg>
          </span>
          <span class="t-meta">
            <span class="t-title">{{ t.title }}</span>
            <span class="t-sub">{{ t.artist }} · {{ t.album }}</span>
          </span>
          <span class="t-dur">
            {{ isCurrentTrack(t) && playState === 'loading' ? '准备中' : sizeText(t) }}
          </span>
          <button
            type="button"
            class="icon-btn ghost t-dl"
            :aria-label="`下载 ${t.title}`"
            title="下载"
            @click.stop="downloadTrack(t)"
          >
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4v10M7.5 10.5 12 15l4.5-4.5M5 19h14" />
            </svg>
          </button>
        </div>
        <p v-if="!visibleTracks.length" class="none-tip">没有匹配的曲目</p>
      </div>
    </template>

    <!-- 页尾：详细设置 -->
    <div ref="settingsAnchorEl" class="sec-title">详细设置</div>
    <MusicServerSettings />

    <!-- 播放列表面板 + 吸底控制条 -->
    <div v-if="currentTrack" class="bar-zone">
      <div v-if="panelOpen" ref="queueEl" class="queue-pop" role="dialog" aria-label="播放列表">
        <p class="queue-head">播放列表（{{ playQueue.length }}）</p>
        <ul v-if="playQueue.length" class="queue-list">
          <li v-for="(t, i) in playQueue" :key="t.id + ':' + i">
            <button
              type="button"
              class="queue-item"
              :class="{ cur: i === queueIndex }"
              @click="playFromQueue(i)"
            >
              <span class="q-idx">{{ i + 1 }}</span>
              <span class="q-meta">
                <span class="q-title">{{ t.title }}</span>
                <span class="q-artist">{{ t.artist }}</span>
              </span>
              <span v-if="i === queueIndex && playState === 'playing'" class="eq q-eq" aria-hidden="true">
                <i></i><i></i><i></i>
              </span>
            </button>
          </li>
        </ul>
        <p v-else class="queue-empty">播放列表为空</p>
      </div>

      <div class="bar" role="group" aria-label="播放器控制条">
        <span class="bar-cover" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path v-for="(d, i) in NOTE_ICON" :key="i" :d="d" /></svg>
        </span>
        <span class="bar-meta">
          <span class="bar-title">{{ currentTrack.title }}</span>
          <span class="bar-artist">{{ currentTrack.artist }}</span>
        </span>
        <button
          type="button"
          class="icon-btn ghost bar-skip"
          :disabled="prevDisabled"
          aria-label="上一首"
          @click="playFromQueue(queueIndex - 1)"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 5.5v13M18 7v10L9 12Z" /></svg>
        </button>
        <button
          type="button"
          class="play-toggle"
          :aria-label="playState === 'playing' || playState === 'loading' ? '暂停' : '播放'"
          @click="togglePlay"
        >
          <span v-if="playState === 'loading'" class="mini-spin light" aria-hidden="true"></span>
          <svg v-else class="pt-icon" viewBox="0 0 24 24" aria-hidden="true">
            <path :d="playState === 'playing' ? PAUSE_PATH : PLAY_PATH" />
          </svg>
        </button>
        <button
          type="button"
          class="icon-btn ghost bar-skip"
          :disabled="nextDisabled"
          aria-label="下一首"
          @click="playFromQueue(queueIndex + 1)"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M17.5 5.5v13M6 7v10L15 12Z" /></svg>
        </button>

        <div
          ref="seekEl"
          class="seek"
          :class="{ disabled: !canSeek }"
          role="slider"
          tabindex="0"
          aria-label="播放进度"
          :aria-valuemin="0"
          :aria-valuemax="Math.round(duration)"
          :aria-valuenow="Math.round(posSeconds)"
          :aria-valuetext="seekText"
          @pointerdown="onSeekDown"
          @pointermove="onSeekMove"
          @pointerup="onSeekUp"
          @pointercancel="onSeekCancel"
          @keydown="onSeekKey"
        >
          <div class="seek-track">
            <div class="seek-fill" :style="{ width: fillPct + '%' }"><span class="thumb"></span></div>
          </div>
        </div>

        <span class="time cur">{{ formatTime(posSeconds) }}</span>
        <span class="time total">/ {{ formatTime(duration) }}</span>

        <button
          ref="queueBtnEl"
          type="button"
          class="icon-btn ghost"
          aria-label="播放列表"
          :aria-expanded="panelOpen"
          aria-controls="music-queue-pop"
          @click="togglePanel"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 6h11M4 12h11M4 18h7M16.5 12.5v6l4.5-3Z" />
          </svg>
        </button>
      </div>
    </div>

    <audio
      ref="audioEl"
      preload="none"
      @timeupdate="onTimeUpdate"
      @durationchange="onDurChange"
      @playing="onPlayingEv"
      @pause="onPauseEv"
      @ended="onEnded"
      @error="onAudioErr"
    ></audio>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api } from '../api'
import { formatBytes } from '../utils/format'
import { toast as pushToast } from '../store/toast'
import { pushEsc, setHeaderSub } from '../store/shell'
import MusicServerSettings from './MusicServerSettings.vue'

const NOTE_ICON = [
  'M9 18V5l12-2v13',
  'M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0',
  'M15 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0'
]
const PLAY_PATH = 'M8 5.5v13l11-6.5Z'
const PAUSE_PATH = 'M8 5.5h2.8v13H8ZM13.2 5.5H16v13h-2.8Z'
const STATUSES = ['idle', 'scanning', 'ready', 'error']

// ---------- 曲库数据 ----------
const lib = ref(null)
const loadError = ref('')

function normalizeLibrary(raw) {
  const r = raw && typeof raw === 'object' ? raw : {}
  const c = r.counts && typeof r.counts === 'object' ? r.counts : {}
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : [])
  return {
    enabled: !!r.enabled,
    status: STATUSES.includes(r.status) ? r.status : 'idle',
    error: typeof r.error === 'string' ? r.error : '',
    scope: r.scope === 'family' ? 'family' : 'personal',
    counts: {
      artists: Number(c.artists) || 0,
      albums: Number(c.albums) || 0,
      tracks: Number(c.tracks) || 0
    },
    artists: arr(r.artists),
    albums: arr(r.albums),
    tracks: arr(r.tracks)
  }
}

const phase = computed(() => {
  if (loadError.value) return 'error'
  if (!lib.value) return 'loading'
  if (!lib.value.enabled) return 'disabled'
  const s = lib.value.status
  if (s === 'scanning') return 'scanning'
  if (s === 'error') return 'error'
  if (!lib.value.artists.length) return 'empty'
  return 'ready'
})

const statusText = computed(() => ({
  loading: '加载中',
  disabled: '未启用',
  scanning: '扫描中',
  error: '出错',
  empty: '就绪',
  ready: '就绪'
})[phase.value] || '—')

const errorText = computed(() => {
  if (loadError.value) return loadError.value
  return lib.value?.error || '获取音乐库失败'
})

const countsText = computed(() => {
  const c = lib.value ? lib.value.counts : { artists: 0, albums: 0, tracks: 0 }
  return `${c.artists} 位歌手 · ${c.albums} 张专辑 · ${c.tracks} 首曲目`
})

const canRescan = computed(() => !!(lib.value && lib.value.enabled && lib.value.status !== 'scanning'))

async function load(silent = false) {
  if (!silent) loadError.value = ''
  try {
    lib.value = normalizeLibrary(await api.musicLibrary())
  } catch (e) {
    if (!silent) loadError.value = e?.message ? String(e.message) : '读取音乐库失败'
    // 静默轮询失败时保持现状，下一轮继续
  }
}

async function rescan() {
  if (!canRescan.value) return
  try {
    await api.musicRescan()
    if (lib.value) {
      lib.value.status = 'scanning'
      lib.value.error = ''
    }
    // phase 变为 scanning 后由 watch 启动轮询
  } catch (e) {
    pushToast(e?.message ? `触发扫描失败：${e.message}` : '触发扫描失败', 'warn')
  }
}

// 扫描中每 2s 轮询曲库
let pollTimer = null
watch(
  phase,
  (p) => {
    if (p === 'scanning' && pollTimer === null) {
      pollTimer = setInterval(() => load(true), 2000)
    } else if (p !== 'scanning' && pollTimer !== null) {
      clearInterval(pollTimer)
      pollTimer = null
    }
  },
  { immediate: true }
)

// ---------- 搜索（200ms 防抖，切层清空） ----------
const searchInput = ref('')
const search = ref('')
let searchTimer = null
watch(searchInput, (v) => {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(() => {
    search.value = v
  }, 200)
})
function clearSearch() {
  clearTimeout(searchTimer)
  searchInput.value = ''
  search.value = ''
}

// ---------- 三层钻取状态机 ----------
const level = ref(1)
const selectedArtist = ref(null)
const selectedAlbum = ref(null)
const rootEl = ref(null)

const q = computed(() => search.value.trim().toLowerCase())

const visibleArtists = computed(() => {
  const list = lib.value ? lib.value.artists : []
  if (!q.value) return list
  return list.filter((a) => String(a.name || '').toLowerCase().includes(q.value))
})

const artistAlbums = computed(() => {
  const a = selectedArtist.value
  const all = lib.value ? lib.value.albums : []
  if (!a) return []
  return all.filter(
    (al) =>
      (al.artist_id != null && String(al.artist_id) === String(a.id)) ||
      (al.artist_id == null && al.artist === a.name)
  )
})
const visibleAlbums = computed(() => {
  if (!q.value) return artistAlbums.value
  return artistAlbums.value.filter(
    (al) =>
      String(al.name || '').toLowerCase().includes(q.value) ||
      String(al.artist || '').toLowerCase().includes(q.value)
  )
})

const albumTracks = computed(() => {
  const al = selectedAlbum.value
  const all = lib.value ? lib.value.tracks : []
  if (!al) return []
  const matched = all.filter(
    (t) =>
      (t.album_id != null && String(t.album_id) === String(al.id)) ||
      (t.album_id == null && t.album === al.name)
  )
  return matched
    .slice()
    .sort((x, y) => (Number(x.track_number) || 0) - (Number(y.track_number) || 0))
})
const visibleTracks = computed(() => {
  if (!q.value) return albumTracks.value
  return albumTracks.value.filter(
    (t) =>
      String(t.title || '').toLowerCase().includes(q.value) ||
      String(t.artist || '').toLowerCase().includes(q.value)
  )
})

function openArtist(a) {
  selectedArtist.value = a
  selectedAlbum.value = null
  level.value = 2
  clearSearch()
}
function openAlbum(al) {
  selectedAlbum.value = al
  level.value = 3
  clearSearch()
}
function jumpLevel(n) {
  if (n === level.value) return
  if (n <= 1) {
    selectedArtist.value = null
    selectedAlbum.value = null
    level.value = 1
  } else if (n === 2) {
    selectedAlbum.value = null
    level.value = 2
  }
  clearSearch()
}
function goBack() {
  jumpLevel(level.value - 1)
}

// 层级变化：清空搜索 + 滚动容器归零
watch(level, () => {
  nextTick(() => {
    if (rootEl.value) rootEl.value.scrollTop = 0
  })
})

function goSettings() {
  settingsAnchorEl.value?.scrollIntoView({
    behavior: prefersReducedMotion() ? 'auto' : 'smooth',
    block: 'start'
  })
}
function prefersReducedMotion() {
  return typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches
}
function sizeText(t) {
  return formatBytes(t.size)
}

// ---------- 播放器 ----------
const audioEl = ref(null)
const currentTrack = ref(null)
const playQueue = ref([])
const queueIndex = ref(-1)
const playState = ref('idle') // idle | loading | playing | paused
const posSeconds = ref(0)
const duration = ref(0)

let audio = null
let fetchCtrl = null
let abortedByUser = false
let unmounted = false

const isCurrentTrack = (t) => !!currentTrack.value && currentTrack.value.id === t.id
const canSeek = computed(() => Number.isFinite(duration.value) && duration.value > 0)
const prevDisabled = computed(() => queueIndex.value <= 0)
const nextDisabled = computed(
  () => queueIndex.value < 0 || queueIndex.value >= playQueue.value.length - 1
)

function resetPlayState() {
  playState.value = 'idle'
  posSeconds.value = 0
}

function abortFetch(silent) {
  if (!fetchCtrl) return
  abortedByUser = !!silent
  try {
    fetchCtrl.abort()
  } catch {
    /* ignore */
  }
  fetchCtrl = null
}

/** 从播放队列第 i 首开始：取直链（10s 超时）→ audio.src → play */
async function loadAndPlay(index) {
  const t = playQueue.value[index]
  if (!t || !audio) return
  if (playState.value === 'loading') abortFetch(true)
  audio.pause()
  queueIndex.value = index
  currentTrack.value = t
  playState.value = 'loading'
  posSeconds.value = 0
  duration.value = 0

  fetchCtrl = new AbortController()
  const ctrl = fetchCtrl
  const timer = setTimeout(() => {
    try {
      ctrl.abort()
    } catch {
      /* ignore */
    }
  }, 10000)

  let url = ''
  try {
    const res = await api.downloadUrl(t.file_id, t.scope || 'personal', { signal: ctrl.signal })
    url = res?.url || ''
  } catch (e) {
    clearTimeout(timer)
    if (unmounted || currentTrack.value !== t) return
    if (!abortedByUser) pushToast('获取播放地址失败', 'warn')
    resetPlayState()
    return
  }
  clearTimeout(timer)
  if (unmounted || currentTrack.value !== t) return
  if (!url) {
    pushToast('获取播放地址失败', 'warn')
    resetPlayState()
    return
  }
  audio.src = url
  try {
    await audio.play()
    // 开始播放前用户已暂停/取消：立即停住，不进入播放态
    if (!unmounted && currentTrack.value === t && playState.value !== 'loading' && playState.value !== 'playing') {
      audio.pause()
    }
  } catch {
    /* @error 事件统一提示 */
  }
}

/** 点击曲目行：当前行切换播放/暂停，否则快照当前过滤列表为队列并播放 */
function playRow(t) {
  if (isCurrentTrack(t)) {
    togglePlay()
    return
  }
  playQueue.value = visibleTracks.value.slice()
  const idx = playQueue.value.indexOf(t)
  loadAndPlay(idx >= 0 ? idx : 0)
}

function playFromQueue(i) {
  if (i < 0 || i >= playQueue.value.length) return
  loadAndPlay(i)
}

function togglePlay() {
  if (!currentTrack.value || !audio) return
  if (playState.value === 'loading') {
    // 获取直链中途暂停 = abort，行回退
    abortFetch(true)
    resetPlayState()
    return
  }
  if (playState.value === 'playing') {
    audio.pause()
    return
  }
  if (playState.value === 'paused') {
    audio.play().catch(() => {})
    return
  }
  // idle：重新取直链播放（再点该行即重试）
  loadAndPlay(Math.max(0, queueIndex.value))
}

function onEnded() {
  const next = queueIndex.value + 1
  if (next < playQueue.value.length) loadAndPlay(next)
  else resetPlayState() // 队列末尾停止，不循环
}

function onAudioErr() {
  if (unmounted || !currentTrack.value) return
  if (playState.value === 'idle') return
  // 清播放态，不自动重试
  resetPlayState()
  pushToast('播放失败，直链可能已过期', 'warn')
}

function onTimeUpdate() {
  if (seeking.value || !audio) return
  posSeconds.value = Number.isFinite(audio.currentTime) ? audio.currentTime : 0
}
function onDurChange() {
  if (!audio) return
  duration.value = Number.isFinite(audio.duration) && audio.duration > 0 ? audio.duration : 0
}
function onPlayingEv() {
  // 仅在「加载中 / 暂停中」时确认进入播放态，避免开始播放瞬间的暂停竞态
  if (playState.value === 'loading' || playState.value === 'paused') playState.value = 'playing'
}
function onPauseEv() {
  if (playState.value === 'playing') playState.value = 'paused'
}

// ---------- 下载 ----------
async function downloadTrack(t) {
  try {
    const res = await api.downloadUrl(t.file_id, t.scope || 'personal')
    const url = res?.url
    if (!url) throw new Error('未取得下载地址')
    window.open(url, '_blank', 'noopener')
  } catch (e) {
    pushToast(e?.message ? `获取下载地址失败：${e.message}` : '获取下载地址失败', 'warn')
  }
}

// ---------- 进度条（拖拽中只更新 UI，松手才 seek） ----------
const seekEl = ref(null)
const seeking = ref(false)
const dragPct = ref(0)

const fillPct = computed(() => {
  if (seeking.value) return dragPct.value * 100
  if (!canSeek.value) return 0
  return Math.max(0, Math.min(100, (posSeconds.value / duration.value) * 100))
})

function formatTime(s) {
  if (!Number.isFinite(s) || s < 0) return '0:00'
  const m = Math.floor(s / 60)
  const sec = Math.floor(s % 60)
  return `${m}:${sec < 10 ? '0' + sec : sec}`
}
const seekText = computed(() => `${formatTime(posSeconds.value)}，共 ${formatTime(duration.value)}`)

function dragFromEvent(e) {
  const el = seekEl.value
  if (!el) return
  const rect = el.getBoundingClientRect()
  dragPct.value = rect.width > 0 ? Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)) : 0
}
function onSeekDown(e) {
  if (!canSeek.value) return
  seeking.value = true
  try {
    e.currentTarget.setPointerCapture(e.pointerId)
  } catch {
    /* ignore */
  }
  dragFromEvent(e)
}
function onSeekMove(e) {
  if (seeking.value) dragFromEvent(e)
}
function seekTo(pct) {
  if (!canSeek.value || !audio) return
  const t = Math.max(0, Math.min(duration.value, pct * duration.value))
  audio.currentTime = t
  posSeconds.value = t
}
function onSeekUp() {
  if (!seeking.value) return
  seeking.value = false
  seekTo(dragPct.value)
}
function onSeekCancel() {
  seeking.value = false
}
function onSeekKey(e) {
  if (!canSeek.value) return
  const d = duration.value
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    seekTo((posSeconds.value - 5) / d)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    seekTo((posSeconds.value + 5) / d)
  } else if (e.key === 'Home') {
    e.preventDefault()
    seekTo(0)
  } else if (e.key === 'End') {
    e.preventDefault()
    seekTo(1)
  }
}

// ---------- 播放列表面板 ----------
const panelOpen = ref(false)
const queueEl = ref(null)
const queueBtnEl = ref(null)
let offEscQueue = null

function togglePanel() {
  panelOpen.value = !panelOpen.value
}
function closePanel() {
  panelOpen.value = false
}
function onDocPointer(e) {
  if (!panelOpen.value) return
  const t = e.target
  if (queueEl.value && queueEl.value.contains(t)) return
  if (queueBtnEl.value && queueBtnEl.value.contains(t)) return
  closePanel()
}
watch(panelOpen, (open) => {
  if (open) {
    document.addEventListener('pointerdown', onDocPointer)
    offEscQueue = pushEsc(closePanel)
  } else {
    document.removeEventListener('pointerdown', onDocPointer)
    if (offEscQueue) {
      offEscQueue()
      offEscQueue = null
    }
  }
})

// ---------- 生命周期 ----------
const settingsAnchorEl = ref(null)

onMounted(() => {
  audio = audioEl.value
  setHeaderSub('在线试听云盘音乐')
  load(false)
})

onBeforeUnmount(() => {
  unmounted = true
  // 离开 #music：暂停播放、中止在途直链请求、清理定时器与监听
  if (pollTimer !== null) {
    clearInterval(pollTimer)
    pollTimer = null
  }
  clearTimeout(searchTimer)
  if (offEscQueue) {
    offEscQueue()
    offEscQueue = null
  }
  document.removeEventListener('pointerdown', onDocPointer)
  if (fetchCtrl) {
    try {
      fetchCtrl.abort()
    } catch {
      /* ignore */
    }
    fetchCtrl = null
  }
  if (audio) {
    audio.pause()
    audio.removeAttribute('src')
    audio.load()
    audio = null
  }
  setHeaderSub('')
})
</script>

<style scoped>
.music-page { padding-bottom: 88px; }
.lede { font-size: var(--fs-2); line-height: 1.55; color: var(--text-2); margin-bottom: 14px; }

/* ---------- 状态条 ---------- */
.status-bar {
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 48px;
  padding: 9px 14px;
  margin-bottom: 10px;
  font-size: var(--fs-2);
}
.dot {
  width: 8px;
  height: 8px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--text-3);
}
.dot.scanning { background: var(--accent); animation: dot-pulse 1.2s ease-in-out infinite; }
.dot.ready { background: var(--ok); }
.dot.error { background: var(--danger); }
@keyframes dot-pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.45; }
}
.status-text { font-weight: var(--fw-medium); color: var(--text-1); flex-shrink: 0; }
.status-counts { color: var(--text-3); font-variant-numeric: tabular-nums; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.status-spacer { flex: 1; }

.mini-spin {
  width: 11px;
  height: 11px;
  flex-shrink: 0;
  border-radius: 50%;
  border: 2px solid var(--accent-soft);
  border-top-color: var(--accent);
  animation: mp-spin 0.7s linear infinite;
}
.mini-spin.light {
  width: 16px;
  height: 16px;
  border-color: rgba(255, 255, 255, 0.4);
  border-top-color: #fff;
}
@keyframes mp-spin { to { transform: rotate(360deg); } }

/* ---------- 搜索（页内保留，§3.3） ---------- */
.search-row {
  position: relative;
  display: flex;
  align-items: center;
  margin-bottom: 12px;
}
.search-ic {
  position: absolute;
  left: 10px;
  width: 15px;
  height: 15px;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
  pointer-events: none;
}
.search-row input {
  width: 100%;
  height: 34px;
  padding: 0 10px 0 32px;
  font-size: var(--fs-2);
  border-radius: var(--radius-m);
}

/* ---------- 骨架：§5.2 统一 shimmer（--fill-2 底 + --fill-1 高光带） ---------- */
.skel-list { display: flex; flex-direction: column; }
.skel-row {
  height: 48px;
  border-bottom: 1px solid var(--separator);
  background: linear-gradient(90deg, var(--fill-2) 25%, var(--fill-1) 37%, var(--fill-2) 63%);
  background-size: 400% 100%;
  animation: shimmer 1.2s ease-in-out infinite;
}
.skel-row:last-child { border-bottom: none; }
@keyframes shimmer {
  from { background-position: 100% 0; }
  to { background-position: 0 0; }
}
.scan-hint { margin-top: 10px; font-size: var(--fs-2); color: var(--text-3); }

/* ---------- 空态 / 出错 ---------- */
.empty-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 22px 18px;
  border: 1px dashed var(--separator-strong);
  border-radius: var(--radius-l);
  background: var(--surface-2);
}
.empty-ic {
  width: 40px;
  height: 40px;
  flex-shrink: 0;
  border-radius: var(--radius-l);
  display: grid;
  place-items: center;
  background: var(--bg-3);
  border: 1px solid var(--separator);
}
.empty-ic svg {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: var(--text-3);
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.empty-body { flex: 1; min-width: 0; }
.empty-title { font-size: var(--fs-3); font-weight: var(--fw-medium); color: var(--text-2); }
.empty-sub { margin-top: 3px; font-size: var(--fs-2); color: var(--text-3); }

.err-box {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-m);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--fs-2);
  line-height: 1.5;
}
.err-text { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.err-box button { flex-shrink: 0; }

/* ---------- 面包屑（页内钻取，不进壳层工具栏） ---------- */
.crumb-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 36px;
  margin-bottom: 8px;
}
.back-btn { flex-shrink: 0; }
.back-btn .icon { width: 13px; height: 13px; }
.crumbs { min-width: 0; overflow: hidden; }
.crumbs ol {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-2);
  white-space: nowrap;
}
.crumbs li { display: flex; align-items: center; min-width: 0; }
.crumbs li + li::before {
  content: '/';
  color: var(--text-3);
  margin-right: 4px;
  flex-shrink: 0;
}
.crumb-link {
  border: none;
  background: transparent;
  box-shadow: none;
  padding: 2px 4px;
  border-radius: var(--radius-s);
  height: auto;
  font-size: var(--fs-2);
  color: var(--accent);
}
.crumb-link:hover { background: var(--accent-soft); color: var(--accent); }
.crumb-cur {
  color: var(--text-1);
  font-weight: var(--fw-medium);
  padding: 2px 4px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* ---------- 层 1：歌手行 ---------- */
.rows { display: flex; flex-direction: column; }
.arow {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  min-height: 48px;
  padding: 11px 16px;
  border: none;
  border-bottom: 1px solid var(--separator);
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  font-size: var(--fs-3);
  color: var(--text-1);
  text-align: left;
}
.arow:hover { background: var(--fill-1); color: var(--text-1); }
.arow:last-of-type { border-bottom: none; }
.arow-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.arow-meta { flex-shrink: 0; font-size: var(--fs-1); color: var(--text-3); font-variant-numeric: tabular-nums; }
.chev { width: 15px; height: 15px; color: var(--text-3); }

.none-tip {
  padding: 16px;
  font-size: var(--fs-2);
  color: var(--text-3);
}
.span-2 { grid-column: 1 / -1; }

/* ---------- 层 2：专辑卡片 ---------- */
.album-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}
.acard {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 14px;
  text-align: left;
  justify-content: flex-start;
}
.acard:hover { background: var(--fill-1); border-color: var(--separator-strong); color: var(--text-1); }
/* 封面占位：深色下用 --bg-3 系底避免刺眼（§8.7） */
.cover {
  width: 64px;
  height: 64px;
  flex-shrink: 0;
  border-radius: var(--radius-m);
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.cover svg {
  width: 24px;
  height: 24px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.acard-body { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.acard-name {
  font-size: var(--fs-3);
  font-weight: var(--fw-medium);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.acard-meta { font-size: var(--fs-1); color: var(--text-3); font-variant-numeric: tabular-nums; }

/* ---------- 层 3：曲目行 ---------- */
.trow {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 48px;
  padding: 8px 10px 8px 14px;
  border-bottom: 1px solid var(--separator);
  cursor: pointer;
  transition: background var(--dur-1) var(--ease);
}
.trow:last-of-type { border-bottom: none; }
.trow:hover { background: var(--fill-1); }
.trow.current { background: var(--fill-selected); }
.trow.current:hover { background: var(--fill-selected); }
.trow.current .t-title { color: var(--accent-strong); font-weight: var(--fw-medium); }
.trow:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; border-radius: var(--radius-s); }

.t-lead {
  width: 32px;
  height: 32px;
  flex-shrink: 0;
  display: grid;
  place-items: center;
}
.t-play {
  width: 16px;
  height: 16px;
  fill: var(--text-3);
  stroke: none;
}
.trow:hover .t-play { fill: var(--text-1); }

.eq {
  display: inline-flex;
  align-items: flex-end;
  gap: 2px;
  height: 14px;
}
.eq i {
  width: 3px;
  height: 14px;
  border-radius: 1.5px;
  background: var(--accent);
  transform-origin: bottom;
  animation: eq 0.9s ease-in-out infinite alternate;
}
.eq i:nth-child(2) { animation-delay: 0.15s; }
.eq i:nth-child(3) { animation-delay: 0.3s; }
@keyframes eq {
  from { transform: scaleY(0.35); }
  to { transform: scaleY(1); }
}

.t-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.t-title {
  font-size: var(--fs-3);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.t-sub {
  font-size: var(--fs-2);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.t-dur {
  flex-shrink: 0;
  font-size: var(--fs-1);
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
  min-width: 52px;
  text-align: right;
}
.t-dl { flex-shrink: 0; }

/* ---------- 页尾详细设置 ---------- */
.sec-title {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 18px 0 8px;
  font-size: var(--fs-3);
  font-weight: var(--fw-semibold);
  color: var(--text-2);
}
.sec-title::before {
  content: '';
  width: 3px;
  height: 13px;
  border-radius: 2px;
  background: var(--accent);
  flex-shrink: 0;
}

/* ---------- 吸底控制条 + 播放列表面板 ----------
   §9.3 满宽专项：负 margin 拉伸至 .page-body padding 内缘（28px / ≤768 16px），
   保留圆角 + sticky bottom 8px 悬浮，不做全贴边直角；不用 backdrop-filter（.glass 嵌套红线）。 */
.bar-zone {
  position: sticky;
  bottom: 8px;
  z-index: 5;
  margin-top: 16px;
}
.bar {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 64px;
  padding: 0 16px;
  margin: 0 -28px;
  border: 1px solid var(--separator);
  border-radius: 14px;
  background: var(--surface);
  box-shadow: var(--shadow-2);
}
.bar-cover {
  width: 40px;
  height: 40px;
  flex-shrink: 0;
  border-radius: var(--radius-s);
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.bar-cover svg {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.bar-meta {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-right: 4px;
}
.bar-title {
  font-size: var(--fs-3);
  font-weight: var(--fw-medium);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bar-artist {
  font-size: var(--fs-2);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bar-skip { flex-shrink: 0; }

.play-toggle {
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  padding: 0;
  justify-content: center;
  border-radius: 50%;
  border: none;
  background: var(--accent);
  color: #fff;
}
.play-toggle:hover { background: var(--accent-strong); }
.play-toggle:focus-visible { box-shadow: var(--focus-ring); }
.pt-icon { width: 18px; height: 18px; fill: currentColor; stroke: none; }

.seek {
  flex: 1;
  min-width: 60px;
  height: 32px;
  display: flex;
  align-items: center;
  cursor: pointer;
  touch-action: none;
}
.seek.disabled { cursor: default; }
.seek:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: var(--radius-s); }
.seek-track {
  position: relative;
  width: 100%;
  height: 4px;
  border-radius: 999px;
  background: var(--fill-2);
  overflow: visible;
}
.seek-fill {
  position: relative;
  height: 100%;
  min-width: 0;
  border-radius: 999px;
  background: var(--accent);
}
.thumb {
  position: absolute;
  right: -6px;
  top: 50%;
  width: 12px;
  height: 12px;
  transform: translateY(-50%);
  border-radius: 50%;
  background: var(--surface);
  border: 1px solid var(--separator-strong);
  box-shadow: var(--shadow-1);
  transition: transform var(--dur-1) var(--ease);
  pointer-events: none;
}
.seek:hover .thumb { transform: translateY(-50%) scale(1.15); }

.time {
  flex-shrink: 0;
  font-size: var(--fs-1);
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.time.cur { min-width: 34px; text-align: right; }

/* 播放列表面板：与吸底条同宽、锚定其上方 */
.queue-pop {
  position: absolute;
  bottom: 78px;
  left: -28px;
  right: -28px;
  max-height: 280px;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--separator);
  border-radius: 14px;
  background: var(--surface);
  box-shadow: var(--shadow-2);
  overflow: hidden;
}
.queue-head {
  padding: 10px 14px 8px;
  font-size: var(--fs-2);
  font-weight: var(--fw-semibold);
  color: var(--text-2);
  border-bottom: 1px solid var(--separator);
  flex-shrink: 0;
}
.queue-list {
  list-style: none;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  min-height: 0;
}
.queue-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  min-height: 40px;
  padding: 6px 12px;
  border: none;
  border-bottom: 1px solid var(--separator);
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  font-size: var(--fs-2);
  text-align: left;
}
.queue-item:last-child { border-bottom: none; }
.queue-item:hover { background: var(--fill-1); color: var(--text-1); }
.queue-item.cur { color: var(--accent-strong); background: var(--fill-selected); }
.queue-item.cur .q-title { color: var(--accent-strong); font-weight: var(--fw-medium); }
.q-idx {
  flex-shrink: 0;
  width: 22px;
  font-size: var(--fs-1);
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
  text-align: right;
}
.q-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.q-title { color: var(--text-1); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.q-artist { font-size: var(--fs-1); color: var(--text-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.q-eq { flex-shrink: 0; height: 12px; }
.q-eq i { height: 12px; }
.queue-empty { padding: 14px; font-size: var(--fs-2); color: var(--text-3); }

/* ---------- 响应式（720 档并入 768，§7.1） ---------- */
@media (max-width: 768px) {
  .album-grid { grid-template-columns: 1fr; }
  .cover { width: 56px; height: 56px; }
  .bar-cover { width: 36px; height: 36px; }
  .bar-cover svg { width: 17px; height: 17px; }
  .time.total { display: none; }
  .bar { gap: 6px; padding: 0 12px; margin: 0 -16px; }
  .queue-pop { left: -16px; right: -16px; }
}

@media (pointer: coarse) {
  .trow { min-height: 48px; }
  .t-play { display: block; }
  .t-dl { width: 44px; height: 44px; }
  .t-lead { width: 44px; height: 44px; }
  .bar-skip { width: 44px; height: 44px; }
  .play-toggle { width: 44px; height: 44px; }
  .seek { height: 44px; }
  .queue-item { min-height: 44px; }
}

@media (prefers-reduced-motion: reduce) {
  .dot.scanning { animation: none; }
  /* §5.2/§8.3：shimmer 依赖初始帧动画，reduce 下补静态 --fill-2 块 */
  .skel-row { animation: none; background: var(--fill-2); }
  .mini-spin { animation: none; }
  .eq i { animation: none; transform: scaleY(0.7); }
  .thumb { transition: none; }
  .trow { transition: none; }
}
</style>
