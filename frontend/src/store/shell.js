// shell 级共享 UI 状态（不持久化）：
//  - headerMeta.sub：当前视图在 header 里展示的副文（如「12 项」），由视图写入，视图卸载时清空
//  - escStack：浮层（popover 等）注册的 Esc 处理栈，App 的全局 Esc 优先消费栈顶
//  - escFallback：没有任何浮层/抽屉时的兜底 Esc（如「清除选中」）
import { reactive } from 'vue'

export const headerMeta = reactive({ sub: '' })

export function setHeaderSub(text) {
  headerMeta.sub = text ? String(text) : ''
}

const escStack = []

/** 压入一个 Esc 处理器（后进先出）；返回注销函数 */
export function pushEsc(handler) {
  if (typeof handler !== 'function') return () => {}
  escStack.push(handler)
  return () => removeEsc(handler)
}

export function removeEsc(handler) {
  const i = escStack.indexOf(handler)
  if (i >= 0) escStack.splice(i, 1)
}

export function hasEscHandler() {
  return escStack.length > 0
}

/** 取出栈顶处理器 */
export function popEscTop() {
  return escStack.length ? escStack[escStack.length - 1] : null
}

let fallbackHandler = null

export function setEscFallback(handler) {
  fallbackHandler = typeof handler === 'function' ? handler : null
}

export function clearEscFallback(handler) {
  if (!handler || fallbackHandler === handler) fallbackHandler = null
}

export function runEscFallback() {
  if (fallbackHandler) fallbackHandler()
}
