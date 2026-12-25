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
/* §2.4：CapacityCard = .l2 语义（surface-2 底 + 1px separator + radius-l）+ .meter */
.cap-card {
  width: 184px;
  max-width: 100%;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 11px 12px 12px;
  border-radius: var(--radius-l);
  border: 1px solid var(--separator);
  background: var(--surface-2);
  box-shadow: none;
  text-align: left;
  transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease),
    box-shadow var(--dur-1) var(--ease);
}
.cap-card:hover {
  background: var(--surface);
  border-color: var(--separator-strong);
  box-shadow: var(--shadow-1);
}
.cap-head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.cap-title { font-size: var(--fs-1); color: var(--text-3); letter-spacing: 0.02em; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cap-pct { font-size: var(--fs-2); font-weight: var(--fw-semibold); color: var(--text-1); font-variant-numeric: tabular-nums; }
.cap-sub {
  font-size: var(--fs-1);
  color: var(--text-2);
  line-height: 1.35;
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cap-card .meter { width: 100%; }
</style>
