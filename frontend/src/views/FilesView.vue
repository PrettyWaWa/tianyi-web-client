<template>
  <div class="page-body files" @click="onPanelClick" @contextmenu="onContextMenu">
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
          class="crumb-action upload-btn ghost"
          :disabled="loading"
          title="上传文件到当前目录"
          aria-label="上传文件"
          @click="pickUploadFiles"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 16V4m0 0 4 4m-4-4-4 4M4 20h16" />
          </svg>
          <span class="up-text">上传</span>
        </button>
        <input ref="uploadInputRef" type="file" multiple hidden @change="onUploadPick" />

        <button
          type="button"
          class="crumb-action new-folder ghost"
          :disabled="loading"
          title="新建文件夹"
          aria-label="新建文件夹"
          @click="openMkdirDialog"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z" />
            <path d="M12 11v4M10 13h4" />
          </svg>
          <span class="nf-text">新建文件夹</span>
        </button>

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
            @dblclick="open(f)" @keydown="onRowKeydown($event, f)"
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

    <footer class="foot-hint">
      <span>双击文件夹进入</span>
      <span class="sep-dot">·</span>
      <span class="hint-2">右键文件可重命名、移动、复制、删除或获取直链</span>
    </footer>

    <!-- ≤768 浮动选中条：贴底，不占布局流 -->
    <div v-if="selectedEntry" class="sel-float">
      <div class="sf-info">
        <span class="sf-name" :title="selectedEntry.name">{{ selectedEntry.name }}</span>
        <span class="sf-size">{{ selectedEntry.is_dir ? '文件夹' : formatBytes(selectedEntry.size) }}</span>
      </div>
      <MoreMenu
        :actions="menuActions"
        label="更多"
        @run="onMenuAction"
      />
      <button
        type="button"
        class="primary"
        :disabled="!canDownload || linkLoading"
        :title="canDownload ? '获取所选文件的下载直链' : '请先选择一个文件（目录不支持直链）'"
        @click="downloadSelected()"
      >{{ linkLoading ? '获取中…' : '获取直链' }}</button>
    </div>

    <!-- 文件操作弹窗：新建 / 重命名 / 删除确认 / 移动·复制目录选择 -->
    <Teleport to="body">
      <div v-if="dialog" class="modal-backdrop" @mousedown.self="closeDialog">
        <div
          class="modal"
          :class="{ 'link-modal': dialog.type === 'link' }"
          role="dialog"
          aria-modal="true"
          :aria-label="dialogTitle"
          @keydown.tab="trapTab"
        >
          <header class="modal-head">
            <h2 class="modal-title">{{ dialogTitle }}</h2>
            <button type="button" class="modal-x ghost" aria-label="关闭" :disabled="dialogBusy" @click="closeDialog">
              <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6 6l12 12M18 6 6 18" />
              </svg>
            </button>
          </header>

          <!-- 新建文件夹 / 重命名 -->
          <template v-if="dialog.type === 'mkdir' || dialog.type === 'rename'">
            <div class="modal-body">
              <label class="field-label" for="file-op-name">{{ dialog.type === 'mkdir' ? '文件夹名称' : '新名称' }}</label>
              <input
                id="file-op-name"
                ref="nameInputEl"
                v-model="nameInput"
                class="field-input"
                type="text"
                maxlength="255"
                autocomplete="off"
                :placeholder="dialog.type === 'mkdir' ? '输入文件夹名称' : '输入新名称'"
                :disabled="dialogBusy"
                @keydown.enter.prevent="submitDialog"
              />
              <p v-if="dialogError" class="modal-error" role="alert">{{ dialogError }}</p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" :disabled="dialogBusy" @click="closeDialog">取消</button>
              <button type="button" class="primary" :disabled="dialogBusy" @click="submitDialog">
                {{ dialogBusy ? '处理中…' : (dialog.type === 'mkdir' ? '创建' : '保存') }}
              </button>
            </footer>
          </template>

          <!-- 删除确认 -->
          <template v-else-if="dialog.type === 'delete'">
            <div class="modal-body">
              <p class="modal-text">
                确定删除{{ dialog.target.is_dir ? '文件夹' : '文件' }}「<strong>{{ dialog.target.name }}</strong>」{{ dialog.target.is_dir ? '及其中的所有文件' : '' }}吗？
              </p>
              <p class="modal-sub">删除后将移入回收站，可稍后在云盘回收站中恢复。</p>
              <p v-if="dialogError" class="modal-error" role="alert">{{ dialogError }}</p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" :disabled="dialogBusy" @click="closeDialog">取消</button>
              <button type="button" class="danger-solid" :disabled="dialogBusy" @click="submitDialog">
                {{ dialogBusy ? '删除中…' : '删除' }}
              </button>
            </footer>
          </template>

          <!-- 移动到 / 复制到：目录选择 -->
          <template v-else-if="dialog.type === 'transfer'">
            <div class="modal-body transfer-body">
              <nav class="t-path" aria-label="目标目录路径">
                <template v-for="(c, i) in browseCrumbs" :key="`b-${i}-${c.id}`">
                  <svg v-if="i > 0" class="t-chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                  <button
                    type="button"
                    class="t-crumb"
                    :class="{ current: i === browseCrumbs.length - 1 }"
                    :disabled="dialogBusy || i === browseCrumbs.length - 1"
                    @click="browseTo(i)"
                  >{{ c.name }}</button>
                </template>
              </nav>
              <div class="t-list" role="list">
                <div v-if="browseLoading" class="t-empty">正在加载…</div>
                <template v-else>
                  <button
                    v-for="d in browseDirs"
                    :key="d.id"
                    type="button"
                    class="t-row"
                    role="listitem"
                    :disabled="dialogBusy"
                    @click="browseEnter(d)"
                  >
                    <svg class="ficon dir" viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.2c.6 0 1.2.25 1.7.7l1.1 1.1c.2.2.5.3.8.3H18a2.5 2.5 0 0 1 2.5 2.5v6.9A2.5 2.5 0 0 1 18 19H6a2.5 2.5 0 0 1-2.5-2.5z" />
                    </svg>
                    <span class="t-name" :title="d.name">{{ d.name }}</span>
                    <svg class="t-chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                  </button>
                  <div v-if="!browseDirs.length" class="t-empty">此目录下没有子文件夹</div>
                </template>
              </div>
              <p class="modal-sub">
                {{ dialog.mode === 'move' ? '移动到' : '复制到' }}：<strong>{{ browsePathLabel }}</strong>
              </p>
              <p v-if="transferHint" class="modal-hint">{{ transferHint }}</p>
              <p v-if="dialogError" class="modal-error" role="alert">{{ dialogError }}</p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" :disabled="dialogBusy" @click="closeDialog">取消</button>
              <button type="button" class="primary" :disabled="dialogBusy || !transferAllowed" @click="submitDialog">
                {{ dialogBusy ? '处理中…' : (dialog.mode === 'move' ? '移动到这里' : '复制到这里') }}
              </button>
            </footer>
          </template>

          <!-- 下载直链：弹窗展示直链，支持复制与下载 -->
          <template v-else-if="dialog.type === 'link'">
            <div class="modal-body">
              <div class="link-file">
                <svg class="ficon" viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M13.5 3H6.5A2.5 2.5 0 0 0 4 5.5v13A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V9.5zM13.5 3v5a1.5 1.5 0 0 0 1.5 1.5h5" />
                </svg>
                <div class="link-file-meta">
                  <span class="link-file-name" :title="dialog.target.name">{{ dialog.target.name }}</span>
                  <span class="link-file-size">{{ formatBytes(dialog.target.size) }}</span>
                </div>
              </div>

              <div v-if="linkLoading" class="link-state" role="status">
                <span class="link-spin" aria-hidden="true"></span>
                正在获取下载直链…
              </div>

              <template v-else-if="directUrl">
                <label class="field-label" for="link-url">下载直链</label>
                <input
                  id="link-url"
                  ref="linkInputEl"
                  class="field-input link-input"
                  type="text"
                  readonly
                  :value="directUrl"
                  :title="directUrl"
                  @focus="$event.target.select()"
                />
                <p class="modal-sub">直链有有效期，失效后重新获取即可。</p>
              </template>

              <p v-else-if="!dialogError" class="modal-sub">暂未获取到下载直链。</p>

              <p v-if="dialogError" class="modal-error" role="alert">{{ dialogError }}</p>
            </div>
            <footer class="modal-foot">
              <button type="button" class="ghost" @click="closeDialog">关闭</button>
              <template v-if="directUrl && !linkLoading">
                <button type="button" class="ghost" @click="copyLink">{{ copied ? '已复制' : '复制链接' }}</button>
                <a class="link-dl" :href="directUrl" target="_blank" rel="noopener">下载</a>
              </template>
              <button v-else-if="dialogError && !linkLoading" type="button" class="primary" @click="loadLink">重试</button>
            </footer>
          </template>
        </div>
      </div>
    </Teleport>

    <!-- 拖拽上传遮罩：在文件页拖入文件时显示，松开即上传到当前目录 -->
    <Teleport to="body">
      <div v-if="dragOver" class="drop-overlay" aria-hidden="true">
        <div class="drop-card">
          <span class="drop-ic">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 16V4m0 0 4 4m-4-4-4 4M4 20h16" /></svg>
          </span>
          <p class="drop-title">松开以上传</p>
          <p class="drop-sub">上传到 {{ dropTargetLabel }}</p>
        </div>
      </div>
    </Teleport>

    <!-- 右键菜单：文件/文件夹行与空白区域 -->
    <Teleport to="body">
      <div
        v-if="ctxMenu"
        ref="ctxEl"
        class="ctx-menu"
        role="menu"
        :aria-label="ctxMenu.entryId ? '文件操作' : '目录操作'"
        :style="{ left: ctxMenu.x + 'px', top: ctxMenu.y + 'px' }"
        @contextmenu.prevent
        @keydown="onCtxKeydown"
      >
        <template v-for="(a, i) in ctxMenu.items" :key="a.key || `sep-${i}`">
          <div v-if="a.divider" class="ctx-sep" role="separator"></div>
          <button
            v-else
            type="button"
            role="menuitem"
            class="ctx-item"
            :class="{ danger: a.danger }"
            @click="runCtxItem(a)"
          >{{ a.label }}</button>
        </template>
      </div>
    </Teleport>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api } from '../api'
import { formatBytes } from '../utils/format'
import { fileActions, openDrawer, closeDrawer } from '../plugins/registry'
import { toast as pushToast } from '../store/toast'
import { refreshCapacity } from '../store/capacity'
import { uploadStore, addUploadFiles } from '../store/upload'
import { clearEscFallback, pushEsc, setHeaderSub, setEscFallback } from '../store/shell'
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
const linkInputEl = ref(null)
const crumbs = ref([rootCrumb('personal')])

// ---- 文件操作弹窗状态（新建 / 重命名 / 删除 / 移动·复制）----
const dialog = ref(null)
const dialogBusy = ref(false)
const dialogError = ref('')
const nameInput = ref('')
const nameInputEl = ref(null)
let offDialogEsc = null
// 移动/复制：弹窗内独立浏览目标目录
const browseCrumbs = ref([])
const browseEntries = ref([])
const browseLoading = ref(false)
let browseSeq = 0

// ---- 上传：工具条选择文件 + 拖拽到页面任意位置上传到当前目录 ----
const uploadInputRef = ref(null)
const dragOver = ref(false)
let dragDepth = 0
let dragIgnore = false
const dropTargetLabel = computed(() => crumbs.value.map((c) => c.name).join(' / '))
const uploadTarget = () => ({ scope: scope.value, parentId: parentId.value })

function pickUploadFiles() {
  uploadInputRef.value?.click()
}
function onUploadPick(e) {
  addUploadFiles(e.target.files, uploadTarget())
  e.target.value = ''
}

function hasFileDrag(e) {
  const types = e.dataTransfer?.types
  return !!types && Array.from(types).includes('Files')
}
function onWindowDragEnter(e) {
  if (!hasFileDrag(e) || dialog.value) return
  dragDepth += 1
  if (!dragIgnore) dragOver.value = true
}
function onWindowDragOver(e) {
  if (!hasFileDrag(e) || dialog.value) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy'
}
function onWindowDragLeave(e) {
  if (!hasFileDrag(e)) return
  dragDepth = Math.max(0, dragDepth - 1)
  if (dragDepth === 0) {
    dragOver.value = false
    dragIgnore = false
  }
}
function onWindowDrop(e) {
  if (!hasFileDrag(e)) return
  e.preventDefault()
  dragDepth = 0
  const ignored = dragIgnore
  dragOver.value = false
  dragIgnore = false
  if (dialog.value || ignored) return
  const files = [...(e.dataTransfer?.files || [])]
  if (!files.length) {
    if (e.dataTransfer?.items?.length) pushToast('暂不支持拖拽文件夹，请拖入文件', 'warn')
    return
  }
  addUploadFiles(files, uploadTarget())
}
function onDragKey(e) {
  if (e.key === 'Escape' && dragOver.value) {
    dragOver.value = false
    dragIgnore = true
  }
}

const parentId = computed(() => crumbs.value[crumbs.value.length - 1].id)
const selectedEntry = computed(() => entries.value.find(e => e.id === selected.value) || null)
const canDownload = computed(() => !!selectedEntry.value && !selectedEntry.value.is_dir)

const dialogTitle = computed(() => {
  const d = dialog.value
  if (!d) return ''
  if (d.type === 'mkdir') return '新建文件夹'
  if (d.type === 'rename') return '重命名'
  if (d.type === 'delete') return '删除确认'
  if (d.type === 'transfer') return d.mode === 'move' ? '移动到' : '复制到'
  if (d.type === 'link') return '下载直链'
  return ''
})

const browseDirs = computed(() => browseEntries.value.filter(e => e.is_dir))
const browsePathLabel = computed(() => browseCrumbs.value.map(c => c.name).join(' / '))
const transferTarget = computed(() => {
  const list = browseCrumbs.value
  return list.length ? list[list.length - 1] : null
})
const transferBlockedReason = computed(() => {
  const d = dialog.value
  const target = transferTarget.value
  if (!d || d.type !== 'transfer' || !target) return ''
  const entry = d.target
  if (!entry) return ''
  if (target.id === parentId.value) return '目标与当前所在目录相同，请选择其他目录'
  if (entry.is_dir) {
    if (target.id === entry.id) return '不能选择文件夹自身'
    if (browseCrumbs.value.some(c => c.id === entry.id)) return '不能移动到文件夹的子目录中'
  }
  return ''
})
const transferAllowed = computed(() => !!dialog.value && dialog.value.type === 'transfer' && !transferBlockedReason.value)
const transferHint = computed(() => transferBlockedReason.value)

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

// 「更多」菜单：内置常用操作 + 插件贡献操作（删除置底并标红）
const menuActions = computed(() => {
  const entry = selectedEntry.value
  if (!entry) return []
  const plugin = visibleFileActions.value.map(a => ({
    ...a,
    key: `${a.pluginId}:${a.id}`,
    plugin: a
  }))
  return [
    { key: 'builtin:rename', builtin: true, id: 'rename', label: '重命名', run: () => openRenameDialog(entry) },
    { key: 'builtin:move', builtin: true, id: 'move', label: '移动到…', run: () => openTransferDialog('move', entry) },
    { key: 'builtin:copy', builtin: true, id: 'copy', label: '复制到…', run: () => openTransferDialog('copy', entry) },
    ...plugin,
    { key: 'builtin:delete', builtin: true, id: 'delete', label: '删除', danger: true, run: () => openDeleteDialog(entry) }
  ]
})

// ---- 右键菜单（行=文件操作，空白区=目录操作）----
const ctxEl = ref(null)
const ctxMenu = ref(null)
let offCtxEsc = null

function entryMenuItems(entry) {
  const base = menuActions.value
  const items = []
  if (!entry.is_dir) {
    items.push({ key: 'builtin:download', builtin: true, id: 'download', label: '获取直链', run: () => downloadSelected(entry) })
  }
  const del = base.find((a) => a.id === 'delete')
  items.push(...base.filter((a) => a.id !== 'delete'))
  if (del) items.push({ key: 'sep', divider: true }, del)
  return items
}

function blankMenuItems() {
  return [
    { key: 'blank:upload', builtin: true, id: 'upload', label: '上传文件', run: () => pickUploadFiles() },
    { key: 'blank:mkdir', builtin: true, id: 'mkdir', label: '新建文件夹', run: () => openMkdirDialog() },
    { key: 'sep', divider: true },
    { key: 'blank:refresh', builtin: true, id: 'refresh', label: '刷新', run: () => reload() }
  ]
}

function onCtxDocDown(e) {
  if (ctxEl.value && ctxEl.value.contains(e.target)) return
  closeContextMenu()
}

function closeContextMenu() {
  if (!ctxMenu.value) return
  ctxMenu.value = null
  document.removeEventListener('mousedown', onCtxDocDown, true)
  document.removeEventListener('scroll', closeContextMenu, true)
  window.removeEventListener('resize', closeContextMenu)
  window.removeEventListener('blur', closeContextMenu)
  if (offCtxEsc) { offCtxEsc(); offCtxEsc = null }
}

function onContextMenu(e) {
  if (dialog.value) return
  const t = e.target
  if (!t || !t.closest) return
  if (t.closest('input, textarea, [contenteditable="true"]')) return
  const rowEl = t.closest('.row')
  if (rowEl) {
    const entry = entries.value.find((x) => x.id === rowEl.dataset.id)
    if (!entry) return
    e.preventDefault()
    openEntryContextMenu(entry, e.clientX, e.clientY)
    return
  }
  // 仅列表/空白区域（.content）响应；工具条、选中条、链接条保留原生菜单
  if (t.closest('.content')) {
    e.preventDefault()
    openContextMenu(e.clientX, e.clientY, blankMenuItems(), null)
  }
}

function openEntryContextMenu(entry, x, y) {
  if (!entry) return
  select(entry)
  openContextMenu(x, y, entryMenuItems(entry), entry.id)
}

function onRowKeydown(e, f) {
  if (e.key === 'Enter') {
    e.preventDefault()
    open(f)
    return
  }
  // 键盘呼出右键菜单：ContextMenu 键或 Shift+F10（与 Windows 资源管理器一致）
  if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
    e.preventDefault()
    const rect = e.currentTarget?.getBoundingClientRect?.()
    openEntryContextMenu(
      f,
      rect ? Math.round(rect.left + 28) : 24,
      rect ? Math.round(rect.bottom + 4) : 24
    )
  }
}

function openContextMenu(x, y, items, entryId) {
  closeContextMenu()
  if (!items.length) return
  ctxMenu.value = { x, y, items, entryId }
  document.addEventListener('mousedown', onCtxDocDown, true)
  document.addEventListener('scroll', closeContextMenu, true)
  window.addEventListener('resize', closeContextMenu)
  window.addEventListener('blur', closeContextMenu)
  offCtxEsc = pushEsc(() => closeContextMenu())
  nextTick(() => {
    const el = ctxEl.value
    if (!el) return
    // 按实际渲染尺寸做视口边界修正，避免菜单被右/下边缘裁切
    const rect = el.getBoundingClientRect()
    const maxX = window.innerWidth - rect.width - 8
    const maxY = window.innerHeight - rect.height - 8
    ctxMenu.value.x = Math.max(8, Math.min(x, maxX))
    ctxMenu.value.y = Math.max(8, Math.min(y, maxY))
    el.querySelector('.ctx-item')?.focus?.({ preventScroll: true })
  })
}

function onCtxKeydown(e) {
  const items = [...(ctxEl.value?.querySelectorAll('.ctx-item') || [])]
  if (!items.length) return
  const i = items.indexOf(document.activeElement)
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    items[(i + 1) % items.length].focus()
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    items[(i - 1 + items.length) % items.length].focus()
  } else if (e.key === 'Home') {
    e.preventDefault()
    items[0].focus()
  } else if (e.key === 'End') {
    e.preventDefault()
    items[items.length - 1].focus()
  } else if (e.key === 'Tab') {
    closeContextMenu()
  }
}

function runCtxItem(item) {
  if (!item || item.divider) return
  closeContextMenu()
  onMenuAction(item)
}

// 请求序号：只接受最新一次请求的响应，防止快速切换目录/选中文件时旧响应覆盖新状态
let listSeq = 0
let linkSeq = 0
let copyTimer = null
// 双击进入目录的兜底：两次快速点击可能一次落在行、一次落在空白/列头（选中不再改变布局）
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

onMounted(() => {
  reload()
  window.addEventListener('dragenter', onWindowDragEnter)
  window.addEventListener('dragover', onWindowDragOver)
  window.addEventListener('dragleave', onWindowDragLeave)
  window.addEventListener('drop', onWindowDrop)
  window.addEventListener('keydown', onDragKey)
})

// 上传完成时静默刷新当前目录（不打断选中/滚动）；上传目标固定为个人云根目录
let pendingSoftReload = false
async function softReload() {
  if (loading.value) {
    pendingSoftReload = true
    return
  }
  pendingSoftReload = false
  const target = parentId.value
  const curScope = scope.value
  const seq = ++listSeq
  try {
    const list = await api.listFiles(target, curScope)
    if (seq !== listSeq) return
    entries.value = Array.isArray(list) ? list : []
    if (selected.value && !entries.value.some((e) => e.id === selected.value)) clearSelection()
    setHeaderSub(entries.value.length ? `${entries.value.length} 项` : '')
  } catch {
    // 静默失败：保留现有列表，用户手动刷新/切换目录时再取
  }
}
function completionInCurrentDir() {
  const dir = uploadStore.completedDir
  return !!dir && dir.scope === scope.value && dir.parentId === parentId.value
}
watch(
  () => uploadStore.completedSeq,
  () => {
    if (completionInCurrentDir()) softReload()
  }
)
watch(loading, (v) => {
  if (!v && pendingSoftReload) {
    pendingSoftReload = false
    if (completionInCurrentDir()) softReload()
  }
})

onBeforeUnmount(() => {
  listSeq++
  linkSeq++
  browseSeq++
  if (copyTimer) clearTimeout(copyTimer)
  if (offDialogEsc) { offDialogEsc(); offDialogEsc = null }
  setHeaderSub('')
  clearEscFallback(clearSelection)
  window.removeEventListener('dragenter', onWindowDragEnter)
  window.removeEventListener('dragover', onWindowDragOver)
  window.removeEventListener('dragleave', onWindowDragLeave)
  window.removeEventListener('drop', onWindowDrop)
  window.removeEventListener('keydown', onDragKey)
  closeContextMenu()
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
  if (dialog.value) return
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

// 获取直链：打开弹窗并在弹窗内加载（right-click 菜单传入 entry，移动端浮条取选中项）
function downloadSelected(entry) {
  const target = entry || selectedEntry.value
  if (!target || target.is_dir) return
  openDialog({ type: 'link', target })
  loadLink()
}

async function loadLink() {
  const d = dialog.value
  if (!d || d.type !== 'link') return
  const target = d.target
  const seq = ++linkSeq
  directUrl.value = ''
  copied.value = false
  if (copyTimer) { clearTimeout(copyTimer); copyTimer = null }
  dialogError.value = ''
  linkLoading.value = true
  try {
    const r = await api.downloadUrl(target.id, scope.value)
    if (seq !== linkSeq || dialog.value !== d) return
    directUrl.value = r?.url || ''
  } catch (e) {
    if (seq !== linkSeq || dialog.value !== d) return
    dialogError.value = e?.message || '获取直链失败'
  } finally {
    if (seq === linkSeq) linkLoading.value = false
  }
}

function onMenuAction(action) {
  if (!action) return
  if (action.plugin) {
    runFileAction(action.plugin)
    return
  }
  try {
    action.run?.()
  } catch (e) {
    pushToast(e?.message || '操作失败', 'danger')
  }
}

// ---- 弹窗：打开 / 关闭 / 焦点管理 ----
function openDialog(cfg) {
  dialogError.value = ''
  dialogBusy.value = false
  dialog.value = cfg
  if (offDialogEsc) offDialogEsc()
  offDialogEsc = pushEsc(() => closeDialog())
  nextTick(() => {
    if (cfg.type === 'mkdir' || cfg.type === 'rename') {
      nameInputEl.value?.focus?.()
      if (cfg.type === 'rename') nameInputEl.value?.select?.()
    } else {
      document.querySelector('.modal .modal-x')?.focus?.()
    }
  })
}

function closeDialog() {
  if (dialogBusy.value) return
  const wasLink = dialog.value?.type === 'link'
  dialog.value = null
  dialogError.value = ''
  if (offDialogEsc) { offDialogEsc(); offDialogEsc = null }
  browseSeq++
  browseCrumbs.value = []
  browseEntries.value = []
  browseLoading.value = false
  if (wasLink) {
    // 作废在途直链请求并清空弹窗内状态，避免下次打开闪现旧链接
    linkSeq++
    linkLoading.value = false
    copied.value = false
    directUrl.value = ''
    if (copyTimer) { clearTimeout(copyTimer); copyTimer = null }
  }
}

function openMkdirDialog() {
  if (loading.value) return
  nameInput.value = ''
  openDialog({ type: 'mkdir' })
}

function openRenameDialog(entry) {
  if (!entry) return
  nameInput.value = entry.name
  openDialog({ type: 'rename', target: entry })
}

function openDeleteDialog(entry) {
  if (!entry) return
  openDialog({ type: 'delete', target: entry })
}

function openTransferDialog(mode, entry) {
  if (!entry) return
  browseCrumbs.value = crumbs.value.map(c => ({ id: c.id, name: c.name }))
  browseEntries.value = []
  openDialog({ type: 'transfer', mode, target: entry })
  loadBrowse()
}

async function loadBrowse() {
  if (!dialog.value || dialog.value.type !== 'transfer') return
  const seq = ++browseSeq
  const target = transferTarget.value
  browseLoading.value = true
  dialogError.value = ''
  try {
    const list = await api.listFiles(target ? target.id : parentId.value, scope.value)
    if (seq !== browseSeq) return
    browseEntries.value = Array.isArray(list) ? list : []
  } catch (e) {
    if (seq !== browseSeq) return
    browseEntries.value = []
    dialogError.value = e?.message || '加载目录失败'
  } finally {
    if (seq === browseSeq) browseLoading.value = false
  }
}

function browseEnter(dir) {
  if (dialogBusy.value || !dir?.is_dir) return
  browseCrumbs.value.push({ id: dir.id, name: dir.name })
  loadBrowse()
}

function browseTo(i) {
  if (dialogBusy.value || i < 0 || i >= browseCrumbs.value.length) return
  if (i === browseCrumbs.value.length - 1) return
  browseCrumbs.value = browseCrumbs.value.slice(0, i + 1)
  loadBrowse()
}

function trapTab(e) {
  const root = e.currentTarget
  if (!root) return
  const nodes = [...root.querySelectorAll('button:not(:disabled), input:not(:disabled), [href], [tabindex]:not([tabindex="-1"])')]
    .filter(el => el.offsetParent !== null)
  if (!nodes.length) return
  const first = nodes[0]
  const last = nodes[nodes.length - 1]
  if (e.shiftKey && document.activeElement === first) {
    e.preventDefault()
    last.focus()
  } else if (!e.shiftKey && document.activeElement === last) {
    e.preventDefault()
    first.focus()
  }
}

// ---- 弹窗：提交 ----
async function submitDialog() {
  const d = dialog.value
  if (!d || dialogBusy.value) return
  dialogError.value = ''

  if (d.type === 'mkdir' || d.type === 'rename') {
    const name = nameInput.value.trim()
    if (!name) {
      dialogError.value = '请输入名称'
      nameInputEl.value?.focus?.()
      return
    }
    if (name === '.' || name === '..' || /[\\/]/.test(name)) {
      dialogError.value = '名称不能包含 / 或 \\，也不能是 . 或 ..'
      nameInputEl.value?.focus?.()
      return
    }
    if (d.type === 'rename' && name === d.target.name) {
      closeDialog()
      return
    }
    dialogBusy.value = true
    try {
      if (d.type === 'mkdir') {
        await api.mkdir(scope.value, parentId.value, name)
        pushToast('已新建文件夹', 'ok')
      } else {
        await api.rename(scope.value, d.target.id, d.target.is_dir, name)
        pushToast('已重命名', 'ok')
      }
      dialogBusy.value = false
      closeDialog()
      await reload()
    } catch (e) {
      dialogError.value = e?.message || (d.type === 'mkdir' ? '新建文件夹失败' : '重命名失败')
      dialogBusy.value = false
    }
    return
  }

  if (d.type === 'delete') {
    dialogBusy.value = true
    try {
      await api.deleteFiles(scope.value, [{ id: d.target.id, name: d.target.name, is_dir: d.target.is_dir }])
      pushToast('已移入回收站', 'ok')
      dialogBusy.value = false
      closeDialog()
      await reload()
      refreshCapacity().catch(() => {})
    } catch (e) {
      dialogError.value = e?.message || '删除失败'
      dialogBusy.value = false
    }
    return
  }

  if (d.type === 'transfer') {
    if (!transferAllowed.value) return
    const target = transferTarget.value
    if (!target) return
    dialogBusy.value = true
    try {
      await api.transfer(
        scope.value,
        d.mode,
        [{ id: d.target.id, name: d.target.name, is_dir: d.target.is_dir }],
        target.id,
        target.name
      )
      pushToast(d.mode === 'move' ? '已移动' : '已复制', 'ok')
      dialogBusy.value = false
      closeDialog()
      await reload()
      if (d.mode === 'copy') refreshCapacity().catch(() => {})
    } catch (e) {
      dialogError.value = e?.message || (d.mode === 'move' ? '移动失败' : '复制失败')
      dialogBusy.value = false
    }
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

async function copyLink() {
  if (!directUrl.value) return
  try {
    await navigator.clipboard.writeText(directUrl.value)
    copied.value = true
    if (copyTimer) clearTimeout(copyTimer)
    copyTimer = setTimeout(() => { copied.value = false; copyTimer = null }, 1600)
  } catch {
    dialogError.value = '复制失败，请手动选择链接复制'
    await nextTick()
    linkInputEl.value?.focus?.()
    linkInputEl.value?.select?.()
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
.new-folder,
.upload-btn {
  height: 28px;
  padding: 0 8px;
  gap: 4px;
  flex-shrink: 0;
  border-radius: 8px;
  border-color: transparent;
  background: transparent;
  font-size: 12px;
  color: var(--ink-2);
}
.new-folder:hover,
.upload-btn:hover { background: rgba(255, 255, 255, 0.55); color: var(--ink); }
.new-folder .icon,
.upload-btn .icon { width: 15px; height: 15px; }

/* 右键菜单（Teleport 到 body） */
.ctx-menu {
  position: fixed;
  z-index: 9;
  min-width: 168px;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  border-radius: 12px;
  background: #fff;
  border: 1px solid var(--line);
  box-shadow: 0 12px 34px rgba(24, 44, 84, 0.18), 0 2px 6px rgba(14, 31, 56, 0.06);
  animation: ctx-in 130ms cubic-bezier(0.4, 0, 0.2, 1);
}
.ctx-item {
  justify-content: flex-start;
  width: 100%;
  min-height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: 8px;
  background: transparent;
  box-shadow: none;
  font-size: 12.5px;
  color: var(--ink);
}
.ctx-item:hover,
.ctx-item:focus-visible {
  background: var(--accent-soft);
  color: var(--accent-strong);
  border-color: transparent;
  outline: none;
}
.ctx-item.danger { color: var(--danger); }
.ctx-item.danger:hover,
.ctx-item.danger:focus-visible { background: var(--danger-soft); color: var(--danger); }
.ctx-sep { height: 1px; margin: 4px 6px; background: var(--line); }
@keyframes ctx-in {
  from { opacity: 0; transform: translateY(-4px); }
  to { opacity: 1; transform: translateY(0); }
}
@media (pointer: coarse) {
  .ctx-item { min-height: 44px; }
}
@media (prefers-reduced-motion: reduce) {
  .ctx-menu { animation: none; }
}

/* 拖拽上传遮罩（Teleport 到 body） */
.drop-overlay {
  position: fixed;
  inset: 0;
  z-index: 8;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(235, 243, 255, 0.72);
  backdrop-filter: blur(6px);
  -webkit-backdrop-filter: blur(6px);
  pointer-events: none;
}
.drop-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  max-width: min(420px, 86vw);
  padding: 34px 48px 32px;
  border-radius: 22px;
  border: 1.5px dashed rgba(11, 99, 246, 0.5);
  background: rgba(255, 255, 255, 0.9);
  box-shadow: 0 24px 60px rgba(24, 44, 84, 0.18);
  text-align: center;
  animation: drop-pop 180ms cubic-bezier(0.4, 0, 0.2, 1);
}
.drop-ic {
  width: 52px;
  height: 52px;
  border-radius: 16px;
  display: grid;
  place-items: center;
  margin-bottom: 6px;
  background: var(--accent-soft);
  color: var(--accent);
}
.drop-ic svg { width: 24px; height: 24px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.drop-title { font-size: 16px; font-weight: 620; color: var(--ink); }
.drop-sub { font-size: 12.5px; color: var(--ink-2); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
@keyframes drop-pop {
  from { opacity: 0; transform: scale(0.97); }
  to { opacity: 1; transform: scale(1); }
}
@media (prefers-reduced-motion: reduce) {
  .drop-card { animation: none; }
}

/* ≤768 浮动选中条（桌面端操作统一收进右键菜单，不占列表空间） */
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

/* ---- 下载直链弹窗 ---- */
.modal.link-modal { width: min(480px, 100%); }
.link-file {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.55);
  border: 1px solid var(--line);
}
.link-file .ficon { flex-shrink: 0; stroke: var(--accent); }
.link-file-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.link-file-name {
  font-size: 13px;
  font-weight: 550;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.link-file-size { font-size: 12px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
.link-state {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 2px;
  font-size: 12.5px;
  color: var(--ink-2);
}
.link-spin {
  width: 14px;
  height: 14px;
  flex-shrink: 0;
  border-radius: 50%;
  border: 2px solid rgba(11, 99, 246, 0.18);
  border-top-color: var(--accent);
  animation: link-spin 0.7s linear infinite;
}
@keyframes link-spin { to { transform: rotate(360deg); } }
.link-input {
  height: 34px;
  font-size: 12px;
  color: var(--ink-2);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  text-overflow: ellipsis;
}
.link-dl {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 34px;
  padding: 0 16px;
  border-radius: 9px;
  background: var(--accent);
  color: #fff;
  font-size: 13px;
  font-weight: 550;
  text-decoration: none;
  box-shadow: 0 6px 16px rgba(11, 99, 246, 0.24);
  transition: background 0.15s;
}
.link-dl:hover { background: var(--accent-strong); text-decoration: none; }
.link-dl:focus-visible { outline: 2px solid rgba(11, 99, 246, 0.4); outline-offset: 2px; }

/* ---- 文件操作弹窗（新建 / 重命名 / 删除确认 / 移动·复制目录选择）---- */
.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 50;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(14, 31, 56, 0.26);
  backdrop-filter: blur(4px);
  -webkit-backdrop-filter: blur(4px);
  animation: modal-fade 140ms ease-out;
}
.modal {
  width: min(420px, 100%);
  max-height: min(78vh, 640px);
  display: flex;
  flex-direction: column;
  border-radius: 16px;
  background: rgba(255, 255, 255, 0.94);
  border: 1px solid rgba(255, 255, 255, 0.72);
  box-shadow: 0 24px 60px rgba(14, 31, 56, 0.24), 0 2px 8px rgba(14, 31, 56, 0.08);
  backdrop-filter: blur(24px) saturate(1.35);
  -webkit-backdrop-filter: blur(24px) saturate(1.35);
  color: var(--ink);
  animation: modal-in 160ms cubic-bezier(0.4, 0, 0.2, 1);
}
.modal-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 14px 6px 18px;
}
.modal-title { margin: 0; font-size: 14.5px; font-weight: 620; }
.modal-x { width: 28px; height: 28px; padding: 0; justify-content: center; border-radius: 8px; }
.modal-x .icon { width: 15px; height: 15px; }
.modal-body {
  padding: 8px 18px 16px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-height: 0;
  overflow: auto;
}
.field-label { font-size: 12px; color: var(--ink-3); }
.field-input {
  width: 100%;
  height: 36px;
  padding: 0 10px;
  border-radius: 10px;
  background: #fff;
  border: 1px solid var(--line);
  font-size: 13px;
}
.modal-text { margin: 0; font-size: 13.5px; line-height: 1.6; word-break: break-word; }
.modal-sub { margin: 0; font-size: 12px; line-height: 1.55; color: var(--ink-3); word-break: break-word; }
.modal-hint { margin: 0; font-size: 12px; color: var(--danger); line-height: 1.5; }
.modal-error {
  margin: 0;
  padding: 7px 10px;
  border-radius: 8px;
  background: var(--danger-soft);
  color: var(--danger);
  font-size: 12px;
  line-height: 1.5;
}
.modal-foot { display: flex; justify-content: flex-end; gap: 8px; padding: 0 18px 16px; }
.modal-foot button { height: 34px; padding: 0 14px; border-radius: 9px; font-size: 13px; }
button.danger-solid { background: var(--danger); color: #fff; border-color: transparent; }
button.danger-solid:hover { background: #b02a23; border-color: transparent; }
button.danger-solid:disabled { opacity: 0.55; }
.t-path { display: flex; align-items: center; flex-wrap: wrap; gap: 2px; min-height: 24px; }
.t-crumb {
  max-width: 100%;
  border: none;
  background: transparent;
  padding: 2px 4px;
  border-radius: 6px;
  font-size: 12px;
  color: var(--ink-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.t-crumb:hover:not(:disabled) { background: var(--accent-soft); color: var(--accent-strong); border-color: transparent; }
.t-crumb.current { color: var(--ink); font-weight: 600; cursor: default; }
.t-chev {
  width: 11px;
  height: 11px;
  flex-shrink: 0;
  fill: none;
  stroke: var(--ink-3);
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.t-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-height: 150px;
  max-height: 240px;
  overflow: auto;
  padding: 4px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.55);
}
.t-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 36px;
  padding: 0 8px;
  border: none;
  border-radius: 8px;
  background: transparent;
  box-shadow: none;
  text-align: left;
  font-size: 12.5px;
  color: var(--ink);
  flex-shrink: 0;
}
.t-row:hover { background: rgba(255, 255, 255, 0.85); border-color: transparent; }
.t-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.t-empty { padding: 24px 8px; text-align: center; font-size: 12px; color: var(--ink-3); }
@keyframes modal-fade { from { opacity: 0; } to { opacity: 1; } }
@keyframes modal-in { from { opacity: 0; transform: translateY(8px) scale(0.985); } to { opacity: 1; transform: none; } }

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
  .nf-text, .up-text { display: none; }
  .new-folder, .upload-btn { width: 28px; padding: 0; justify-content: center; }
  .modal-backdrop { padding: 12px; align-items: flex-end; }
  .modal { width: 100%; max-height: 82vh; }
}

@keyframes sel-float-in {
  from { opacity: 0; transform: translateY(6px); }
  to { opacity: 1; transform: translateY(0); }
}

@media (prefers-reduced-motion: reduce) {
  .sk { animation: none; }
  .sel-float { animation: none; }
  .modal-backdrop, .modal { animation: none; }
  .link-spin { animation: none; border-top-color: rgba(11, 99, 246, 0.18); }
}

@media (pointer: coarse) {
  .crumb-refresh { width: 44px; height: 44px; }
  .new-folder, .upload-btn { width: 44px; height: 44px; padding: 0; justify-content: center; }
  .crumb { padding: 6px 6px; }
  .row { height: 48px; }
  .scope-switch { height: 36px; }
  .scope-tab { height: 30px; padding: 0 12px; }
  .t-row { height: 44px; }
  .modal-foot button { height: 44px; }
}
</style>
