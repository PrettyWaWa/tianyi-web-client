<template>
  <div class="toast-host" role="status" aria-live="polite">
    <div v-for="t in toasts" :key="t.id" class="toast" :class="t.level">
      <span class="toast-dot" aria-hidden="true"></span>
      <span class="toast-msg">{{ t.message }}</span>
    </div>
  </div>
</template>

<script setup>
import { toasts } from '../store/toast'
</script>

<style scoped>
/* z 60：高于弹窗（50），修复弹窗退场遮罩盖住 Toast 的旧 bug（规范 §6.1） */
.toast-host {
  position: fixed;
  left: 50%;
  bottom: 26px;
  transform: translateX(-50%);
  z-index: 60;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  max-width: min(92vw, 420px);
  pointer-events: none;
}
/* .glass 小条：圆角 10px、--shadow-2、--fs-2、左侧 8px 语义圆点（01 §4.7 / 02 §6.4） */
.toast {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 14px;
  border-radius: var(--radius-m);
  background: var(--glass-bg);
  border: 1px solid var(--glass-brd);
  backdrop-filter: blur(20px) saturate(1.2);
  -webkit-backdrop-filter: blur(20px) saturate(1.2);
  box-shadow: var(--shadow-2);
  font-size: var(--fs-2);
  line-height: 1.45;
  color: var(--text-1);
  overflow-wrap: anywhere;
  animation: toast-in var(--dur-1) var(--ease);
}
.toast-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--accent);
  flex-shrink: 0;
}
.toast.ok .toast-dot { background: var(--ok); }
.toast.warn .toast-dot { background: var(--warn); }
.toast.danger .toast-dot { background: var(--danger); }

@keyframes toast-in {
  from { opacity: 0; transform: translateY(4px); }
  to { opacity: 1; transform: translateY(0); }
}

@media (prefers-reduced-motion: reduce) {
  .toast { animation: none; }
}
</style>
