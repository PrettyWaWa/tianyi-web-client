<template>
  <div v-if="!ready" class="boot">
    <div class="boot-card glass">{{ auth.message || '正在连接…' }}</div>
  </div>

  <!-- 未登录：只停留在登录界面，不展示任何示例/模拟数据，也不请求文件/容量 -->
  <LoginView v-else-if="!auth.logged_in" :auth="auth" @refresh="loadAuth" />

  <div v-else class="shell glass">
    <AppSidebar
      :view="view"
      :collapsed="collapsed"
      :expanded="sideExpanded"
      :mobile-open="mobileNav"
      @navigate="navigate"
      @toggle-collapse="collapsed = !collapsed"
      @close-mobile="closeMobileNav(true)"
      @open-capacity="openCapacityFrom"
    />

    <!-- 覆盖层遮罩：不盖 header，保证再点开关可关 -->
    <div v-if="mobileNav" class="nav-scrim" aria-hidden="true" @click="closeMobileNav(false)"></div>

    <div class="main-col">
      <header class="top">
        <div class="top-left">
          <button
            v-if="isNarrow"
            ref="navToggleEl"
            type="button"
            class="icon-btn ghost nav-toggle"
            aria-label="打开导航"
            title="导航"
            aria-controls="side-nav"
            :aria-expanded="mobileNav"
            @click="toggleMobileNav"
          >
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 6h16M4 12h16M4 18h16" />
            </svg>
          </button>
          <h1 class="view-title">{{ currentTitle }}</h1>
          <span v-if="headerMeta.sub" class="view-sub">· {{ headerMeta.sub }}</span>
        </div>

        <div class="top-spacer"></div>

        <div class="top-right">
          <button
            v-for="a in headerActions"
            :key="a.pluginId + ':' + a.id"
            type="button"
            :class="a.icon.length ? 'icon-btn ghost' : 'ghost sm'"
            :aria-label="a.label"
            :title="a.label"
            @click="runHeaderAction(a)"
          >
            <svg v-if="a.icon.length" class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path v-for="(d, i) in a.icon" :key="i" :d="d" />
            </svg>
            <span v-else>{{ a.label }}</span>
          </button>

          <!-- 侧栏处于「≥1024 且展开」时不显示，避免与存储卡重复 -->
          <CapacityPill v-if="showPill" @open="openCapacityFrom" />

          <button
            type="button"
            class="icon-btn ghost"
            aria-label="容量详情面板"
            title="容量详情"
            aria-controls="app-drawer"
            :aria-expanded="drawerOpen"
            @click="toggleDrawer"
          >
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 5.5h16v13H4zM15 5.5v13" />
            </svg>
          </button>
        </div>
      </header>

      <div class="view-host">
        <component
          :is="currentComponent"
          v-bind="viewProps"
          @refresh="loadAuth"
          @close="closeDrawerAndRestore"
        />
      </div>
    </div>

    <div v-if="drawerOpen && !isWide" class="scrim" aria-hidden="true" @click="closeDrawerAndRestore"></div>

    <aside
      v-if="drawerOpen && activePanel"
      id="app-drawer"
      class="drawer"
      :class="{ docked: isWide }"
      :role="isWide ? 'complementary' : 'dialog'"
      :aria-modal="isWide ? undefined : 'true'"
      :aria-label="activePanel.title"
    >
      <component :is="activePanel.component" @close="closeDrawerAndRestore" />
    </aside>
  </div>

  <UploadTray />
  <AppToast />
</template>

<script setup>
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue'
import { api } from './api'
import FilesView from './views/FilesView.vue'
import LoginView from './views/LoginView.vue'
import SettingsView from './views/SettingsView.vue'
import PluginCenterView from './views/PluginCenterView.vue'
import AppSidebar from './components/AppSidebar.vue'
import AppToast from './components/AppToast.vue'
import UploadTray from './components/UploadTray.vue'
import CapacityPill from './components/CapacityPill.vue'
import {
  installBuiltinPlugins,
  views as pluginViews,
  drawerPanels,
  headerActions,
  drawer as drawerState,
  openDrawer,
  closeDrawer
} from './plugins/registry'
import { ensureCapacity, resetCapacity } from './store/capacity'
import { resetUploadQueue } from './store/upload'
import { clearToasts, toast as pushToast } from './store/toast'
import { headerMeta, popEscTop, runEscFallback, setHeaderSub } from './store/shell'

// 内置插件（幂等）：须在读取初始 hash 之前完成，保证插件视图可被识别
installBuiltinPlugins()

const CORE_COMPONENTS = {
  files: markRaw(FilesView),
  settings: markRaw(SettingsView),
  plugins: markRaw(PluginCenterView)
}
const CORE_TITLES = { files: '文件', settings: '设置', plugins: '插件中心' }

const collapsed = ref(true)
const mobileNav = ref(false)
const isNarrow = ref(false)   // <1024：侧栏/抽屉走覆盖层，header 出导航开关
const isWide = ref(false)     // >=1280：抽屉并列停靠
// 告知面板组件处于并列停靠态（由 shell 的抽屉开关承担关闭，面板不再重复渲染关闭按钮）
provide('drawerDocked', isWide)
const ready = ref(false)
const lastTrigger = ref(null)
const navToggleEl = ref(null)

const auth = ref({
  logged_in: false,
  driver: '',
  message: '',
  driver_name: '',
  driver_transport: '',
  backend_url: '',
  login_storage: ''
})

const validKeys = computed(() => [...Object.keys(CORE_COMPONENTS), ...Object.keys(pluginViews)])
const view = ref(validKeys.value.includes(location.hash.slice(1)) ? location.hash.slice(1) : 'files')

const currentComponent = computed(
  () => CORE_COMPONENTS[view.value] || pluginViews[view.value]?.component || CORE_COMPONENTS.files
)
const currentTitle = computed(
  () => CORE_TITLES[view.value] || pluginViews[view.value]?.title || CORE_TITLES.files
)
const viewProps = computed(() => (view.value === 'files' || view.value === 'settings' ? { auth: auth.value } : {}))

// ≤1023 侧栏是覆盖式导航，始终展示完整标签；≥1024 受 collapsed 控制
const sideExpanded = computed(() => !collapsed.value || isNarrow.value)
// 容量胶囊：侧栏不在「≥1024 且展开」内联态时显示（收起显示、<1024 常显、展开隐藏）
const showPill = computed(() => collapsed.value || isNarrow.value)

const activePanel = computed(() => (drawerState.panelId ? drawerPanels[drawerState.panelId] || null : null))
const drawerOpen = computed(() => drawerState.open && !!activePanel.value)

async function loadAuth() {
  try {
    auth.value = await api.authStatus()
  } catch (e) {
    auth.value = {
      ...auth.value,
      logged_in: false,
      message: e?.message ? `无法连接后端服务：${e.message}` : '无法连接后端服务'
    }
  } finally {
    ready.value = true
  }
}

function navigate(key) {
  mobileNav.value = false
  if (validKeys.value.includes(key)) view.value = key
}

function onHashChange() {
  const key = location.hash.slice(1)
  if (validKeys.value.includes(key)) {
    if (key !== view.value) view.value = key
    return
  }
  if (key !== 'files') history.replaceState(null, '', '#files')
  if (view.value !== 'files') view.value = 'files'
}

function syncViewport() {
  const w = window.innerWidth
  isNarrow.value = w < 1024
  isWide.value = w >= 1280
}

// ---------- 覆盖层互斥 ----------
function closeMobileNav(restoreFocus) {
  if (!mobileNav.value) return
  mobileNav.value = false
  if (restoreFocus) nextTick(() => navToggleEl.value?.focus?.())
}

function toggleMobileNav() {
  if (mobileNav.value) {
    closeMobileNav(true)
    return
  }
  if (drawerState.open) closeDrawer() // 与抽屉互斥
  mobileNav.value = true
}

// ---------- 抽屉 ----------
function openCapacityFrom(ev) {
  lastTrigger.value = (ev && ev.currentTarget) || null
  if (!drawerPanels.capacity) {
    pushToast('容量面板由「存储容量」插件提供，请先在插件中心启用', 'info')
    return
  }
  mobileNav.value = false // 与覆盖式导航互斥
  openDrawer('capacity')
}

function toggleDrawer(ev) {
  if (drawerOpen.value) closeDrawerAndRestore()
  else openCapacityFrom(ev)
}

function closeDrawerAndRestore() {
  const el = lastTrigger.value || navToggleEl.value
  lastTrigger.value = null
  closeDrawer()
  if (!el) return
  nextTick(() => {
    if (typeof el.focus === 'function') el.focus()
  })
}

function runHeaderAction(action) {
  try {
    action.run({ toast: pushToast, openDrawer, closeDrawer, api })
  } catch (e) {
    pushToast(e?.message ? `操作失败：${e.message}` : '操作失败', 'danger')
  }
}

// ---------- Esc：popover → 导航覆盖层/抽屉 → 清除选中 ----------
function onKeydown(e) {
  if (e.key !== 'Escape') return
  const top = popEscTop()
  if (top) {
    e.preventDefault()
    top()
    return
  }
  if (mobileNav.value) {
    closeMobileNav(true)
    return
  }
  if (drawerState.open) {
    closeDrawerAndRestore()
    return
  }
  runEscFallback()
}

watch(
  view,
  (v) => {
    setHeaderSub('')
    if (location.hash.slice(1) !== v) history.replaceState(null, '', `#${v}`)
  },
  // 首屏同样规范化 hash：无效 hash（如已移除的 #upload）或空 hash 一律回落 #files
  { immediate: true }
)

// 插件视图被停用 / 视图 key 失效 → 回文件页
watch(validKeys, (keys) => {
  if (!keys.includes(view.value)) view.value = 'files'
})

// 离开窄屏时收起覆盖式导航
watch(isNarrow, (n) => {
  if (!n) mobileNav.value = false
})

// 抽屉被任意入口（含插件 ctx）打开时，关掉覆盖式导航
watch(() => drawerState.open, (open) => {
  if (open) mobileNav.value = false
})

// 登录态：登录后拉一次容量；退出登录清空容量/抽屉/toast，不再请求
watch(
  () => auth.value.logged_in,
  (loggedIn) => {
    if (loggedIn) {
      ensureCapacity()
      return
    }
    resetCapacity()
    resetUploadQueue()
    clearToasts()
    setHeaderSub('')
    drawerState.open = false
    mobileNav.value = false
  },
  { immediate: true }
)

// 面板被插件停用移除时兜底关闭
watch(activePanel, (panel) => {
  if (!panel && drawerState.open) drawerState.open = false
})

// 阻止浏览器在任意位置默认打开被拖入的文件（由文件页自行处理上传）
function hasFileDrag(e) {
  const types = e.dataTransfer?.types
  return !!types && Array.from(types).includes('Files')
}
function blockFileDrop(e) {
  if (hasFileDrag(e)) e.preventDefault()
}

onMounted(() => {
  syncViewport()
  window.addEventListener('resize', syncViewport)
  window.addEventListener('hashchange', onHashChange)
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('dragover', blockFileDrop)
  window.addEventListener('drop', blockFileDrop)
  loadAuth()
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', syncViewport)
  window.removeEventListener('hashchange', onHashChange)
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('dragover', blockFileDrop)
  window.removeEventListener('drop', blockFileDrop)
})
</script>

<style scoped>
.boot { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; padding: 24px; }
.boot-card { padding: 16px 22px; font-size: 13px; color: var(--ink-2); }

.shell {
  position: fixed;
  inset: 14px;
  display: flex;
  overflow: hidden;
  border-radius: 22px;
}

.main-col { flex: 1; min-width: 0; display: flex; flex-direction: column; }

/* header：z 2（与内联侧栏同层） */
.top {
  position: relative;
  z-index: 2;
  height: 52px;
  flex-shrink: 0;
  padding: 0 18px;
  display: flex;
  align-items: center;
  gap: 10px;
  border-bottom: 1px solid var(--line);
}
.top-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  max-width: 40%;
}
.view-title {
  font-size: 15px;
  font-weight: 620;
  letter-spacing: 0.01em;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.view-sub {
  flex-shrink: 0;
  font-size: 12px;
  color: var(--ink-3);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.top-spacer { flex: 1; }
.top-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
.nav-toggle { display: inline-flex; }

.view-host {
  position: relative;
  z-index: 1;
  flex: 1;
  min-height: 0;
  min-width: 0;
  display: flex;
  overflow: hidden;
}

/* 抽屉：1024/1279 与更窄均为覆盖层（top 对齐 header 下沿），≥1280 并列停靠 */
.drawer {
  position: absolute;
  top: 52px;
  right: 0;
  bottom: 0;
  width: min(340px, 100%);
  z-index: 4;
  overflow-y: auto;
  /* 覆盖态压在内容之上，且 ≤1023 时内容仍是可读列表：白 .93 + blur 饱和，避免透字；停靠态仍用规范 .38 无 blur */
  background: rgba(255, 255, 255, 0.93);
  backdrop-filter: blur(24px) saturate(1.4);
  -webkit-backdrop-filter: blur(24px) saturate(1.4);
  border-left: 1px solid var(--line);
  animation: drawer-in var(--dur-3, 240ms) cubic-bezier(0.4, 0, 0.2, 1);
}

.scrim {
  position: absolute;
  inset: 52px 0 0 0;
  z-index: 3;
  background: rgba(14, 31, 56, 0.26);
  animation: scrim-in 160ms linear;
}
.nav-scrim {
  position: absolute;
  inset: 52px 0 0 0;
  z-index: 3;
  background: rgba(14, 31, 56, 0.26);
  animation: scrim-in 160ms linear;
}

@keyframes drawer-in {
  from { opacity: 0; transform: translateX(12px); }
  to { opacity: 1; transform: translateX(0); }
}
@keyframes scrim-in {
  from { opacity: 0; }
  to { opacity: 1; }
}

@media (min-width: 1280px) {
  .drawer.docked {
    position: relative;
    inset: auto;
    width: 360px;
    flex-shrink: 0;
    z-index: auto;
    background: rgba(255, 255, 255, 0.38);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    animation: none;
  }
}

@media (max-width: 768px) {
  .view-sub { display: none; }
  .top { padding: 0 12px; gap: 8px; }
}

@media (max-width: 640px) {
  .shell { inset: 8px; border-radius: 18px; }
  .top { padding: 0 12px; }
  /* 相对 .shell 的 100%，抽屉左缘与 shell 对齐，不因 100vw 超出被裁切 */
  .drawer { width: 100%; }
}

@media (pointer: coarse) {
  .top-right { gap: 6px; }
}

@media (prefers-reduced-motion: reduce) {
  .drawer,
  .scrim,
  .nav-scrim { animation: none; }
}
</style>
