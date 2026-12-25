<template>
  <div class="cap-panel">
    <header class="ph">
      <h2 ref="titleEl" class="ph-title" tabindex="-1">容量详情</h2>
      <div class="ph-actions">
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
        <button
          v-if="!drawerDocked"
          type="button"
          class="icon-btn ghost"
          aria-label="关闭容量详情"
          title="关闭"
          @click="emit('close')"
        >
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" />
          </svg>
        </button>
      </div>
    </header>

    <!-- 已融合（或无数据）：单一容量池，合计展示 -->
    <template v-if="!isSplit">
      <section class="hero">
        <p class="hero-num">
          <span class="num">{{ pct === null ? '—' : pct }}</span>
          <span v-if="pct !== null" class="unit">%</span>
        </p>
        <div
          v-if="pct !== null"
          class="meter lg"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="pct"
          :aria-valuetext="sentence"
          aria-label="存储空间使用率"
        >
          <i :class="level" :style="{ width: pct + '%' }"></i>
        </div>
        <p class="hero-sub">{{ heroSub }}</p>
      </section>

      <div class="l2 rows">
        <div class="row">
          <span class="label">总容量</span>
          <span class="value">{{ formatBytes(total) }}</span>
        </div>
        <div class="row">
          <span class="label">已用</span>
          <span class="value">{{ formatBytes(used) }}</span>
        </div>
        <div class="row">
          <span class="label">可用</span>
          <span class="value">{{ formatBytes(free) }}</span>
        </div>
      </div>
    </template>

    <!-- 未融合：个人云 / 家庭云是两个独立容量池，不展示合计三行（避免误以为可混用） -->
    <div v-else class="scopes">
      <section v-if="personal" class="hero">
        <p class="scope-name">个人云</p>
        <p class="hero-num">
          <span class="num">{{ personalPct === null ? '—' : personalPct }}</span>
          <span v-if="personalPct !== null" class="unit">%</span>
        </p>
        <div
          v-if="personalPct !== null"
          class="meter lg"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="personalPct"
          :aria-valuetext="personalSentence"
          aria-label="个人云存储空间使用率"
        >
          <i :class="personalLevel" :style="{ width: personalPct + '%' }"></i>
        </div>
        <p class="hero-sub">{{ personalSub }}</p>
      </section>

      <section v-if="family" class="l2 scope-card">
        <div class="scope-card-in">
          <p class="scope-head">
            <span class="scope-name">家庭云</span>
            <span class="scope-pct">{{ familyPct === null ? '—' : familyPct + '%' }}</span>
          </p>
          <div
            v-if="familyPct !== null"
            class="meter"
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="familyPct"
            :aria-valuetext="familySentence"
            aria-label="家庭云存储空间使用率"
          >
            <i :class="familyLevel" :style="{ width: familyPct + '%' }"></i>
          </div>
          <p class="scope-sub">{{ familySub }}</p>
        </div>
      </section>
    </div>

    <p class="updated">更新时间 {{ updatedText }}</p>

    <div v-if="status === 'error'" class="err" role="alert">
      <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="9" />
        <path d="M12 7.5v5.5M12 16.5h.01" />
      </svg>
      <span class="err-text">{{ capacityStore.error || '获取容量失败' }}</span>
      <button type="button" class="ghost sm" :disabled="loading" @click="refresh">重试</button>
    </div>
  </div>
</template>

<script setup>
import { computed, inject, nextTick, onMounted, ref } from 'vue'
import { capacityStore, ensureCapacity, refreshCapacity, pct, level, scopePct, scopeLevel } from '../store/capacity'
import { formatBytes, formatDateTime, usageSentence } from '../utils/format'

const emit = defineEmits(['close'])

// ≥1280 并列停靠时，关闭由 shell 的抽屉开关承担，避免与 header 开关并排重复
const drawerDocked = inject('drawerDocked', ref(false))

const titleEl = ref(null)
const status = computed(() => capacityStore.status)
const loading = computed(() => status.value === 'loading')
const total = computed(() => (capacityStore.data ? capacityStore.data.total : null))
const used = computed(() => (capacityStore.data ? capacityStore.data.used : null))
const free = computed(() => (capacityStore.data ? capacityStore.data.free : null))
const updatedText = computed(() => formatDateTime(capacityStore.data?.updated_at))
// 与环形 aria-label 同源的完整播报句
const sentence = computed(() => usageSentence(pct.value, used.value, total.value))

const heroSub = computed(() => {
  if (pct.value !== null) {
    return `已用 ${formatBytes(used.value)} / ${formatBytes(total.value)}`
  }
  if (status.value === 'loading') return '正在读取容量信息…'
  if (status.value === 'error') return '容量读取失败'
  return '容量未知'
})

// --- 未融合账户：个人云 / 家庭云 两个独立容量池 ---
const personal = computed(() => capacityStore.data?.personal || null)
const family = computed(() => capacityStore.data?.family || null)
// 仅当明确未融合且确有分域数据时走分域展示；否则（已融合 / empty / 未知）走合计单池
const isSplit = computed(
  () => capacityStore.data?.merged === false && !!(personal.value || family.value)
)

function scopeSub(bucket, value) {
  if (value === null || !bucket) {
    if (status.value === 'loading') return '正在读取容量信息…'
    if (status.value === 'error') return '容量读取失败'
    return '容量未知'
  }
  return `已用 ${formatBytes(bucket.used)} / 共 ${formatBytes(bucket.total)}`
}

const personalPct = computed(() => scopePct(personal.value))
const personalLevel = computed(() => scopeLevel(personal.value))
const personalSub = computed(() => scopeSub(personal.value, personalPct.value))
const personalSentence = computed(() =>
  usageSentence(personalPct.value, personal.value?.used, personal.value?.total, '个人云')
)

const familyPct = computed(() => scopePct(family.value))
const familyLevel = computed(() => scopeLevel(family.value))
const familySub = computed(() => scopeSub(family.value, familyPct.value))
const familySentence = computed(() =>
  usageSentence(familyPct.value, family.value?.used, family.value?.total, '家庭云')
)

function refresh() {
  if (loading.value) return
  refreshCapacity()
}

onMounted(() => {
  ensureCapacity()
  // 抽屉打开后焦点落在面板标题
  nextTick(() => titleEl.value?.focus?.())
})
</script>

<style scoped>
.cap-panel {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 16px 18px 22px;
  min-width: 0;
}

.ph { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.ph-title {
  font-size: var(--fs-4);
  font-weight: var(--fw-semibold);
  letter-spacing: 0.01em;
  outline: none;
  border-radius: var(--radius-s);
}
.ph-title:focus-visible { box-shadow: var(--focus-ring); }
.ph-actions { display: flex; align-items: center; gap: 4px; }

.hero { display: flex; flex-direction: column; gap: 10px; }
.hero-num { display: flex; align-items: baseline; gap: 3px; line-height: 1; }
.hero-num .num { font-size: var(--fs-6); font-weight: var(--fw-semibold); letter-spacing: 0.01em; font-variant-numeric: tabular-nums; }
.hero-num .unit { font-size: var(--fs-2); font-weight: var(--fw-semibold); color: var(--text-2); }
.hero .meter.lg { height: 8px; }
.hero-sub { font-size: var(--fs-1); color: var(--text-2); font-variant-numeric: tabular-nums; }

.rows { display: flex; flex-direction: column; }
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 42px;
  padding: 9px 14px;
  border-bottom: 1px solid var(--separator);
  font-size: var(--fs-3);
}
.row:last-child { border-bottom: none; }
.label { color: var(--text-2); flex-shrink: 0; }
.value { color: var(--text-1); font-variant-numeric: tabular-nums; text-align: right; }

.updated { font-size: var(--fs-1); color: var(--text-3); font-variant-numeric: tabular-nums; }

/* 未融合账户：分域展示 */
.scopes { display: flex; flex-direction: column; gap: 16px; }
.scope-name {
  font-size: var(--fs-2);
  font-weight: var(--fw-semibold);
  color: var(--text-2);
  letter-spacing: 0.02em;
  line-height: 1.2;
}
.scope-card-in {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 14px 13px;
}
.scope-head { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; }
.scope-pct {
  font-size: var(--fs-2);
  font-weight: var(--fw-semibold);
  color: var(--text-1);
  font-variant-numeric: tabular-nums;
}
.scope-sub {
  font-size: var(--fs-1);
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
}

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

.spin { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }

@media (max-width: 640px) {
  .cap-panel { padding: 14px 14px 20px; }
}

@media (prefers-reduced-motion: reduce) {
  .spin { animation: none; }
}
</style>
