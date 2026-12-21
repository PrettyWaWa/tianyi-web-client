<template>
  <div class="toast-host" role="status" aria-live="polite">
    <div v-for="t in toasts" :key="t.id" class="toast" :class="t.level">{{ t.message }}</div>
  </div>
</template>

<script setup>
import { toasts } from '../store/toast'
</script>

<style scoped>
.toast-host {
  position: fixed;
  left: 50%;
  bottom: 26px;
  transform: translateX(-50%);
  z-index: 6;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  max-width: min(92vw, 420px);
  pointer-events: none;
}
.toast {
  padding: 9px 16px;
  border-radius: 999px;
  background: #fff;
  border: 1px solid var(--line);
  box-shadow: 0 6px 20px rgba(14, 31, 56, 0.1);
  font-size: 12.5px;
  line-height: 1.45;
  color: var(--ink);
  text-align: center;
  overflow-wrap: anywhere;
  animation: toast-in var(--dur-2, 220ms) cubic-bezier(0.4, 0, 0.2, 1);
}
.toast.ok { color: var(--ok); }
.toast.warn { color: var(--warn); }
.toast.danger { color: var(--danger); }

@keyframes toast-in {
  from { opacity: 0; transform: translateY(8px); }
  to { opacity: 1; transform: translateY(0); }
}

@media (prefers-reduced-motion: reduce) {
  .toast { animation: none; }
}
</style>
