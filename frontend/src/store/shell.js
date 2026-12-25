// shell 级共享 UI 状态（不持久化）：
//  - headerMeta.sub：当前视图在 header 里展示的副文（如「12 项」），由视图写入，视图卸载时清空
//  - toolbarState：当前视图注册进 52px 工具栏的控件描述（左区/右区），视图卸载时注销
//  - escStack：浮层（popover 等）注册的 Esc 处理栈，App 的全局 Esc 优先消费栈顶
//  - escFallback：没有任何浮层/抽屉时的兜底 Esc（如「清除选中」）
import { reactive } from 'vue'

export const headerMeta = reactive({ sub: '' })

export function setHeaderSub(text) {
  headerMeta.sub = text ? String(text) : ''
}

// ---------- 工具栏注册（参照 setHeaderSub 的「视图写入 / 卸载清理」模式） ----------
// 描述结构（全部字段可选，函数字段在 App 渲染时求值以保持响应性）：
//   left: [
//     { type: 'title',  title: string | () => string }              // 视图标题（替代默认 h1）
//     { type: 'seg',    ariaLabel, press?, options:[{id,label,text?,icon?,ariaLabel?}],
//                       current: () => id, onSelect(id), onTabKey?(e, i) }
//                       // press=true → role="group"+aria-pressed（视图切换）；
//                       // 否则 role="tablist"+roving tabindex（域切换，tab id 固定 scope-tab-<id>）
//     { type: 'crumbs', items: () => [{key,name,index,current,ellipsis?,title?}], onGo(index) }
//   ]
//   right: [
//     { type: 'button', id, label, icon?: string[](path d), primary?, iconOnly?,
//                       disabled?: () => bool, spinning?: () => bool, extra?, run: () => void }
//                       // extra=true → ≤640 隐藏（溢出策略：只留上传/刷新）
//   ]
export const toolbarState = reactive({ config: null })

let toolbarToken = 0

/** 注册工具栏内容；返回注销函数（视图 onBeforeUnmount 调用，令牌防旧注销误伤新注册） */
export function registerToolbar(config) {
  const token = ++toolbarToken
  toolbarState.config = config || null
  return function unregisterToolbar() {
    if (toolbarToken === token) clearToolbar()
  }
}

/** 清空工具栏注册（App 在视图切换 / 登出时兜底调用） */
export function clearToolbar() {
  toolbarToken++
  toolbarState.config = null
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
