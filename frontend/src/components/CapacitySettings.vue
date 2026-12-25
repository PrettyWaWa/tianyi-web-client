<template>
  <div class="l2 rows cap-settings">
    <!-- 已融合（或无数据）：合计三行 -->
    <template v-if="!isSplit">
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
    </template>

    <!-- 未融合：两个独立容量池，按域展示（不显示合计三行） -->
    <template v-else>
      <div v-if="personal" class="row">
        <span class="label">个人云</span>
        <span class="value">{{ bucketUsage(personal) }}</span>
      </div>
      <div v-if="family" class="row">
        <span class="label">家庭云</span>
        <span class="value">{{ bucketUsage(family) }}</span>
      </div>
    </template>

    <div class="row">
      <span class="label">更新时间</span>
      <span class="val-wrap">
        <span class="value">{{ updatedText }}</span>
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
    <div v-if="status === 'error'" class="row err-row" role="alert">
      <span class="err-text">{{ capacityStore.error || '获取容量失败' }}</span>
      <button type="button" class="ghost sm" :disabled="loading" @click="refresh">重试</button>
    </div>
  </div>
</template>

<script setup>
import { computed, onMounted } from 'vue'
import { capacityStore, ensureCapacity, refreshCapacity } from '../store/capacity'
import { bucketUsage, formatBytes, formatDateTime } from '../utils/format'

const status = computed(() => capacityStore.status)
const loading = computed(() => status.value === 'loading')
const total = computed(() => (capacityStore.data ? capacityStore.data.total : null))
const used = computed(() => (capacityStore.data ? capacityStore.data.used : null))
const free = computed(() => (capacityStore.data ? capacityStore.data.free : null))
// 未融合账户：个人云 / 家庭云 两个独立容量池
const personal = computed(() => capacityStore.data?.personal || null)
const family = computed(() => capacityStore.data?.family || null)
const isSplit = computed(
  () => capacityStore.data?.merged === false && !!(personal.value || family.value)
)
const updatedText = computed(() => formatDateTime(capacityStore.data?.updated_at))

function refresh() {
  if (loading.value) return
  refreshCapacity()
}

onMounted(() => {
  ensureCapacity()
})
</script>

<style scoped>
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
.value { color: var(--text-1); font-variant-numeric: tabular-nums; text-align: right; overflow-wrap: anywhere; }
.val-wrap { display: flex; align-items: center; gap: 6px; min-width: 0; }
.err-row { color: var(--danger); font-size: var(--fs-2); }
.err-text { flex: 1; min-width: 0; overflow-wrap: anywhere; }

.spin { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }

@media (prefers-reduced-motion: reduce) {
  .spin { animation: none; }
}
</style>
