<template>
  <div class="page-body cap-page">
    <p class="lede">查看总容量、使用分布与各域明细</p>

    <!-- 加载骨架：圆环底 + 3 条 12px 行 -->
    <div v-if="status === 'loading' && !data" class="l2 cap-skel" role="status" aria-label="正在加载容量数据">
      <div class="ring-skel" aria-hidden="true"></div>
      <div class="skel-lines" aria-hidden="true">
        <div v-for="i in 3" :key="i" class="skel-line"></div>
      </div>
    </div>

    <!-- 总览区 -->
    <div v-else-if="data" class="l2 overview" :class="{ stale: status === 'error' }">
      <div class="ring-box">
        <svg class="ring" viewBox="0 0 120 120" role="img" :aria-label="sentence">
          <circle class="ring-track" cx="60" cy="60" r="51" />
          <circle
            v-if="pct !== null"
            class="ring-fill"
            :class="level"
            cx="60"
            cy="60"
            r="51"
            :stroke-dasharray="RING_C"
            :stroke-dashoffset="ringOffset"
            transform="rotate(-90 60 60)"
          />
        </svg>
        <div class="ring-center">
          <span class="ring-pct">{{ pct === null ? '—' : pct + '%' }}</span>
          <span class="ring-sub">已使用</span>
        </div>
      </div>

      <div class="ov-rows">
        <template v-if="!isSplit">
          <div class="ov-row">
            <span class="ov-label">已用</span>
            <span class="ov-value">{{ formatBytes(used) }}</span>
          </div>
          <div class="ov-row">
            <span class="ov-label">可用</span>
            <span class="ov-value">{{ formatBytes(free) }}</span>
          </div>
          <div class="ov-row">
            <span class="ov-label">总容量</span>
            <span class="ov-value">{{ formatBytes(total) }}</span>
          </div>
        </template>
        <template v-else>
          <div v-if="personal" class="ov-row">
            <span class="ov-label">个人云</span>
            <span class="ov-value">{{ bucketUsage(personal) }}</span>
          </div>
          <div v-if="family" class="ov-row">
            <span class="ov-label">家庭云</span>
            <span class="ov-value">{{ bucketUsage(family) }}</span>
          </div>
        </template>

        <div class="ov-row">
          <span class="ov-label">更新时间</span>
          <span class="ov-valwrap">
            <span class="ov-value">{{ updatedText }}</span>
            <button
              type="button"
              class="icon-btn ghost"
              :disabled="loading"
              aria-label="刷新容量"
              title="刷新容量"
              @click="refresh"
            >
              <svg class="icon" :class="{ spin: loading }" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4" />
              </svg>
            </button>
          </span>
        </div>

        <div v-if="status === 'error'" class="ov-err" role="alert">
          <span class="err-text">刷新失败，正在重试：{{ errorText }}</span>
          <button type="button" class="ghost sm" :disabled="loading" @click="refresh">重试</button>
        </div>
      </div>
    </div>

    <!-- 出错且无历史数据 -->
    <div v-else-if="status === 'error'" class="err-box" role="alert">
      <span class="err-text">{{ errorText }}</span>
      <button type="button" class="ghost sm" :disabled="loading" @click="refresh">重试</button>
    </div>

    <!-- 分域卡（仅未融合账户） -->
    <div v-if="isSplit" class="scope-grid">
      <div v-for="s in splitScopes" :key="s.key" class="l2 scope-card">
        <div class="sc-head">
          <span class="sc-icon" aria-hidden="true">
            <svg class="icon" viewBox="0 0 24 24"><path v-for="(d, i) in s.icon" :key="i" :d="d" /></svg>
          </span>
          <span class="sc-name">{{ s.label }}</span>
        </div>
        <svg class="sc-ring" viewBox="0 0 64 64" role="img" :aria-label="s.sentence">
          <circle class="sc-track" cx="32" cy="32" r="28" />
          <circle
            v-if="s.pct !== null"
            class="sc-fill"
            :class="s.level"
            cx="32"
            cy="32"
            r="28"
            :stroke-dasharray="SC_C"
            :stroke-dashoffset="s.offset"
            transform="rotate(-90 32 32)"
          />
        </svg>
        <div
          class="meter"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="s.pct ?? 0"
          :aria-valuetext="s.sentence"
          :aria-label="`${s.label}存储空间使用率`"
        >
          <i :class="s.level" :style="{ width: (s.pct ?? 0) + '%' }"></i>
        </div>
        <p class="sc-usage">{{ bucketUsage(s.data) }}</p>
      </div>
    </div>

    <!-- 使用分布条（仅未融合账户） -->
    <div v-if="isSplit" class="dist">
      <div class="dist-bar" role="img" aria-label="使用分布">
        <i class="seg p" :style="{ width: dist.personal + '%' }"></i>
        <i class="seg f" :style="{ width: dist.family + '%' }"></i>
      </div>
      <div class="dist-legend">
        <span class="lg-item">
          <span class="lg-dot p" aria-hidden="true"></span>
          个人云 {{ formatBytes(personal?.used) }}
        </span>
        <span class="lg-item">
          <span class="lg-dot f" aria-hidden="true"></span>
          家庭云 {{ formatBytes(family?.used) }}
        </span>
      </div>
    </div>

    <!-- 页尾：详细设置 -->
    <div class="sec-title">详细设置</div>
    <CapacitySettings />
  </div>
</template>

<script setup>
import { computed, onMounted } from 'vue'
import { capacityStore, ensureCapacity, refreshCapacity, scopePct, scopeLevel } from '../store/capacity'
import { bucketUsage, formatBytes, formatDateTime, usageSentence } from '../utils/format'
import { setHeaderSub } from '../store/shell'
import CapacitySettings from './CapacitySettings.vue'

const CLOUD_ICON = ['M7.2 18a4.3 4.3 0 0 1-.5-8.57A5.8 5.8 0 0 1 18 10.2a4 4 0 0 1 0 7.8H7.2Z']
const HOME_ICON = ['M4 11 12 4.5 20 11M6.5 9.5V19h11V9.5']

const RING_C = 2 * Math.PI * 51
const SC_C = 2 * Math.PI * 28

const status = computed(() => capacityStore.status)
const data = computed(() => capacityStore.data)
const loading = computed(() => status.value === 'loading')
const errorText = computed(() => capacityStore.error || '获取容量失败')

const total = computed(() => (data.value ? data.value.total : null))
const used = computed(() => (data.value ? data.value.used : null))
const free = computed(() => (data.value ? data.value.free : null))
const personal = computed(() => data.value?.personal || null)
const family = computed(() => data.value?.family || null)
// 仅当明确未融合且确有分域数据时展示分域卡 / 分布条
const isSplit = computed(
  () => data.value?.merged === false && !!(personal.value || family.value)
)

const pct = computed(() => (data.value ? scopePct(data.value) : null))
const level = computed(() => scopeLevel(data.value))
const updatedText = computed(() => formatDateTime(data.value?.updated_at))
const sentence = computed(() => usageSentence(pct.value, used.value, total.value))

const ringOffset = computed(() => {
  if (pct.value === null) return RING_C
  const p = Math.max(0, Math.min(100, pct.value))
  return RING_C * (1 - p / 100)
})

function mkScope(key, label, icon, bucket) {
  const p = scopePct(bucket)
  return {
    key,
    label,
    icon,
    data: bucket,
    pct: p,
    level: scopeLevel(bucket),
    offset: p === null ? SC_C : SC_C * (1 - Math.max(0, Math.min(100, p)) / 100),
    sentence: usageSentence(p, bucket.used, bucket.total, label)
  }
}
const splitScopes = computed(() => {
  const out = []
  if (personal.value) out.push(mkScope('personal', '个人云', CLOUD_ICON, personal.value))
  if (family.value) out.push(mkScope('family', '家庭云', HOME_ICON, family.value))
  return out
})

// 分布条：按两域已用字节的占比分段
const dist = computed(() => {
  const pu = personal.value?.used || 0
  const fu = family.value?.used || 0
  const sum = pu + fu
  if (sum <= 0) return { personal: 0, family: 0 }
  return { personal: (pu / sum) * 100, family: (fu / sum) * 100 }
})

function refresh() {
  if (loading.value) return
  refreshCapacity() // store 内 3s 冷却 + 在途去重，重复连点自动忽略
}

onMounted(() => {
  setHeaderSub('个人云与家庭云容量一览')
  ensureCapacity()
})
</script>

<style scoped>
.cap-page { display: block; }
.lede { font-size: 12.5px; line-height: 1.55; color: var(--ink-2); margin-bottom: 14px; }

/* ---------- 总览区 ---------- */
.overview {
  display: flex;
  align-items: center;
  gap: 22px;
  padding: 18px;
  transition: opacity var(--dur-1, 150ms);
}
.overview.stale { opacity: 0.55; }

.ring-box { position: relative; flex-shrink: 0; width: 120px; height: 120px; }
.ring { width: 120px; height: 120px; display: block; }
.ring-track { fill: none; stroke: rgba(14, 31, 56, 0.1); stroke-width: 10; }
.ring-fill {
  fill: none;
  stroke: var(--accent);
  stroke-width: 10;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--dur-3, 240ms) var(--ease, cubic-bezier(0.4, 0, 0.2, 1)), stroke var(--dur-1, 150ms);
}
.ring-fill.warn { stroke: var(--warn); }
.ring-fill.danger { stroke: var(--danger); }
.ring-center {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 1px;
}
.ring-pct { font-size: 26px; font-weight: 620; font-variant-numeric: tabular-nums; line-height: 1.1; color: var(--ink); }
.ring-sub { font-size: 11.5px; color: var(--ink-3); }

.ov-rows { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.ov-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 48px;
  padding: 8px 0;
  border-bottom: 1px solid var(--line);
  font-size: 13px;
}
.ov-row:last-child { border-bottom: none; }
.ov-label { color: var(--ink-2); flex-shrink: 0; }
.ov-value { color: var(--ink); font-variant-numeric: tabular-nums; text-align: right; overflow-wrap: anywhere; }
.ov-valwrap { display: flex; align-items: center; gap: 6px; min-width: 0; }
.ov-err {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
  padding: 8px 10px;
  border-radius: 10px;
  background: var(--danger-soft);
  border: 1px solid rgba(201, 51, 43, 0.16);
  color: var(--danger);
  font-size: 12px;
  line-height: 1.5;
}
.err-text { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.ov-err button { flex-shrink: 0; }

/* ---------- 分域卡 ---------- */
.scope-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  margin-top: 12px;
}
.scope-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  padding: 14px;
}
.sc-head { display: flex; align-items: center; gap: 8px; }
.sc-icon {
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  border-radius: 9px;
  display: grid;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent);
}
.sc-icon .icon { width: 15px; height: 15px; }
.sc-name { font-size: 13.5px; font-weight: 580; color: var(--ink); }
.sc-ring { width: 64px; height: 64px; display: block; }
.sc-track { fill: none; stroke: rgba(14, 31, 56, 0.1); stroke-width: 8; }
.sc-fill {
  fill: none;
  stroke: var(--accent);
  stroke-width: 8;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--dur-3, 240ms) var(--ease, cubic-bezier(0.4, 0, 0.2, 1)), stroke var(--dur-1, 150ms);
}
.sc-fill.warn { stroke: var(--warn); }
.sc-fill.danger { stroke: var(--danger); }
.scope-card .meter { width: 100%; }
.sc-usage { font-size: 12.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; }

/* ---------- 使用分布条 ---------- */
.dist { margin-top: 14px; }
.dist-bar {
  display: flex;
  height: 8px;
  border-radius: 999px;
  background: rgba(14, 31, 56, 0.09);
  overflow: hidden;
}
.seg { display: block; height: 100%; transition: width var(--dur-3, 240ms) var(--ease, cubic-bezier(0.4, 0, 0.2, 1)); }
.seg.p { background: var(--accent); }
.seg.f { background: var(--accent-strong); }
.dist-legend {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 8px;
  font-size: 11.5px;
  color: var(--ink-2);
}
.lg-item { display: inline-flex; align-items: center; gap: 6px; font-variant-numeric: tabular-nums; }
.lg-dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
.lg-dot.p { background: var(--accent); }
.lg-dot.f { background: var(--accent-strong); }

/* ---------- 页尾详细设置 ---------- */
.sec-title {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 18px 0 8px;
  font-size: 13px;
  font-weight: 620;
  color: var(--ink-2);
}
.sec-title::before {
  content: '';
  width: 3px;
  height: 13px;
  border-radius: 2px;
  background: var(--accent);
  flex-shrink: 0;
}

/* ---------- 骨架 ---------- */
.cap-skel {
  display: flex;
  align-items: center;
  gap: 22px;
  padding: 18px;
}
.ring-skel {
  width: 120px;
  height: 120px;
  flex-shrink: 0;
  border-radius: 50%;
  border: 10px solid rgba(14, 31, 56, 0.07);
}
.skel-lines { flex: 1; display: flex; flex-direction: column; gap: 12px; }
.skel-line {
  height: 12px;
  border-radius: 6px;
  background: linear-gradient(90deg, rgba(14, 31, 56, 0.06) 25%, rgba(14, 31, 56, 0.12) 37%, rgba(14, 31, 56, 0.06) 63%);
  background-size: 400% 100%;
  animation: cap-shimmer 1.2s ease-in-out infinite;
}
@keyframes cap-shimmer {
  from { background-position: 100% 0; }
  to { background-position: 0 0; }
}

.spin { animation: cap-spin 0.9s linear infinite; }
@keyframes cap-spin { to { transform: rotate(360deg); } }

/* ---------- 响应式 ---------- */
@media (max-width: 720px) {
  .overview { flex-direction: column; align-items: stretch; gap: 14px; }
  .ring-box { align-self: center; }
  .scope-grid { grid-template-columns: 1fr; }
}

@media (prefers-reduced-motion: reduce) {
  .ring-fill,
  .sc-fill,
  .seg { transition: none; }
  .skel-line { animation: none; }
  .spin { animation: none; }
  .overview { transition: none; }
}
</style>
