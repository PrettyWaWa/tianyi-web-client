<template>
  <button
    type="button"
    class="cap-card"
    :aria-label="`${sentence}，查看容量详情`"
    :title="sentence"
    @click="emit('open', $event)"
  >
    <span class="cap-head">
      <span class="cap-title">{{ titleText }}</span>
      <span class="cap-pct">{{ pctText }}</span>
    </span>
    <span class="meter" aria-hidden="true">
      <i v-if="pct !== null" :class="level" :style="{ width: pct + '%' }"></i>
    </span>
    <span class="cap-sub">{{ pct === null ? '容量未知' : `已用 ${formatBytes(used)} / ${formatBytes(total)}` }}</span>
  </button>
</template>

<script setup>
import { computed } from 'vue'
import { primaryScope, primaryPct, scopeLevel } from '../store/capacity'
import { formatBytes, usageSentence } from '../utils/format'

const emit = defineEmits(['open'])

// 展示域：已融合=合计；未融合=个人云池（无则家庭云），与环形/胶囊同源
const scope = computed(() => primaryScope.value)
const pct = computed(() => primaryPct.value)
const level = computed(() => scopeLevel(scope.value))
const used = computed(() => (scope.value ? scope.value.used : null))
const total = computed(() => (scope.value ? scope.value.total : null))
const label = computed(() => (scope.value ? scope.value.label : ''))
const titleText = computed(() => (label.value ? `存储空间 · ${label.value}` : '存储空间'))
const pctText = computed(() => (pct.value === null ? '—' : `${pct.value}%`))
const sentence = computed(() => usageSentence(pct.value, used.value, total.value, label.value))
</script>

<style scoped>
.cap-card {
  width: 184px;
  max-width: 100%;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 11px 12px 12px;
  border-radius: 12px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, 0.42);
  box-shadow: none;
  text-align: left;
  transition: background var(--dur-1, 150ms), border-color var(--dur-1, 150ms);
}
.cap-card:hover {
  background: rgba(255, 255, 255, 0.62);
  border-color: var(--line-2);
}
.cap-head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.cap-title { font-size: 11.5px; color: var(--ink-3); letter-spacing: 0.02em; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cap-pct { font-size: 12px; font-weight: 600; color: var(--ink); font-variant-numeric: tabular-nums; }
.cap-sub {
  font-size: 11.5px;
  color: var(--ink-2);
  line-height: 1.35;
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-card .meter { width: 100%; }
</style>
