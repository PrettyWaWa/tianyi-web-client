// 极简 toast 队列：全局单例，自动 2.6s 移除。由 AppToast.vue 渲染。
import { reactive } from 'vue'

const LIFETIME = 2600
const LEVELS = new Set(['info', 'ok', 'warn', 'danger'])

let seq = 0
const timers = new Map()

export const toasts = reactive([])

/**
 * 推入一条 toast。
 * @param {string} message
 * @param {'info'|'ok'|'warn'|'danger'} [level]
 * @returns {number} toast id（message 为空时返回 0）
 */
export function toast(message, level = 'info') {
  const text = String(message ?? '').trim()
  if (!text) return 0
  const id = ++seq
  toasts.push({ id, message: text, level: LEVELS.has(level) ? level : 'info' })
  const timer = setTimeout(() => {
    timers.delete(id)
    removeToast(id)
  }, LIFETIME)
  timers.set(id, timer)
  return id
}

export function removeToast(id) {
  const timer = timers.get(id)
  if (timer) {
    clearTimeout(timer)
    timers.delete(id)
  }
  const i = toasts.findIndex(t => t.id === id)
  if (i >= 0) toasts.splice(i, 1)
}

/** 清空全部 toast 与定时器（退出登录 / 卸载时调用，避免残留回调） */
export function clearToasts() {
  for (const timer of timers.values()) clearTimeout(timer)
  timers.clear()
  toasts.splice(0, toasts.length)
}
