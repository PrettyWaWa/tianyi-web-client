// 商店插件：图片预览（Quick Look 式灯箱）
// 规范来源：frontend/design/03-image-preview-visual.md（视觉）+ 04-image-preview-ux.md（交互，含 §5.3 对 03 §8 的唯一修订）
// 实现形态：原生 DOM overlay（无 Teleport/createApp）+ ctx.injectStyle；键盘监听自行挂 document（capture）并在 close 时移除。
export function activate(ctx) {
  const IMG_EXTS = new Set(['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'avif', 'svg'])
  const TIMEOUT_MS = 10000   // 只罩 downloadUrl 取链；img 下载不设超时（04 §5.1/R2）
  const EXIT_MS = 150        // 退场 fade（03 §3，--dur-1）
  const FADE_MS = 75         // 切图 onload 单程淡入（04 §5.3 修订版，不做半程下潜）

  // ---------- 样式（一次性注入；z-index 70 写在本插件类上；豁免色仅为「恒深底」与「底上白色 UI」两类，见 03 §2/§7） ----------
  ctx.injectStyle(`
    .ipv-overlay {
      position: fixed; inset: 0; width: 100vw; height: 100vh;
      z-index: 70;                       /* 灯箱层（03 §2），高于 toast 60 */
      background: rgba(0, 0, 0, 0.9);    /* 豁免色①：恒深黑暗房（03 §3），不接主题令牌 */
      border-radius: 0; overflow: hidden;
      opacity: 0;
      transition: opacity var(--dur-2) var(--ease);
      outline: none;
    }
    .ipv-overlay.ipv-shown { opacity: 1; }
    .ipv-overlay.ipv-closing { opacity: 0; transition: opacity var(--dur-1) var(--ease); }

    /* 舞台：图片本体零装饰（无圆角/阴影/描边，03 §4.1） */
    /* 舞台容器不拦截点击（空白区落回 overlay 根 → backdrop 关闭判定）；图片与错误卡自身可点 */
    .ipv-stage {
      display: flex; align-items: center; justify-content: center;
      width: 100%; height: 100%;
      padding-top: 56px;                 /* 顶栏高度余量（03 §4.1） */
      pointer-events: none;
    }
    .ipv-img, .ipv-error { pointer-events: auto; }
    .ipv-img {
      max-width: 90vw; max-height: 86vh; object-fit: contain;
      transition: opacity ${FADE_MS}ms var(--ease);
      user-select: none; -webkit-user-drag: none;
    }
    .ipv-overlay [hidden] { display: none !important; }

    /* spinner：28px 白系圆环（豁免色②：恒深底上主题令牌不可见；禁 accent，03 §4.2） */
    .ipv-spinner {
      position: absolute; left: 50%; top: 50%; margin: -14px 0 0 -14px;
      width: 28px; height: 28px; border-radius: 50%;
      border: 3px solid rgba(255, 255, 255, 0.15);
      border-top-color: rgba(255, 255, 255, 0.6);
      animation: ipv-spin 0.8s linear infinite;
      pointer-events: none;
    }
    @keyframes ipv-spin { to { transform: rotate(360deg); } }

    /* 顶栏：悬浮非实心条；容器不拦截点击，子元素可点（03 §5） */
    .ipv-topbar {
      position: absolute; top: 0; left: 0; right: 0; height: 56px;
      display: flex; align-items: center; justify-content: space-between;
      padding: 0 var(--sp-5);
      pointer-events: none;
    }
    .ipv-topbar > * { pointer-events: auto; }
    .ipv-meta {
      display: flex; align-items: baseline; gap: var(--sp-2);
      min-width: 0; max-width: 60vw;
      opacity: 0.85; transition: opacity var(--dur-2) var(--ease);
    }
    .ipv-meta:hover { opacity: 1; }
    .ipv-name {
      font-size: var(--fs-2); font-weight: var(--fw-medium);
      color: rgba(255, 255, 255, 0.78);   /* 豁免色②：白 0.78 ≈ --text-2 等效对比度 */
      white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    }
    .ipv-count {
      flex-shrink: 0; max-width: 30vw;
      font-size: var(--fs-2); font-weight: var(--fw-regular);
      color: rgba(255, 255, 255, 0.55);   /* 豁免色②：白 0.55 ≈ --text-3 等效，仅非关键计数 */
      white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    }
    .ipv-close {
      width: 32px; height: 32px; padding: 0; justify-content: center;
      display: inline-flex; align-items: center;
      background: transparent; color: #fff;
      border: 1px solid rgba(255, 255, 255, 0.25); border-radius: 50%;
      cursor: pointer;
      opacity: 0.85;
      transition: background var(--dur-1) var(--ease), opacity var(--dur-2) var(--ease);
    }
    .ipv-close:hover { background: rgba(255, 255, 255, 0.12); opacity: 1; }
    .ipv-close:active { background: rgba(255, 255, 255, 0.2); }

    /* 导航钮：44px 白系圆形（豁免色②）；越界 disabled 不隐藏、单图整对隐藏（03 §6 / 04 §4.1） */
    .ipv-nav {
      position: absolute; top: 50%; transform: translateY(-50%);
      width: 44px; height: 44px; padding: 0; justify-content: center;
      display: inline-flex; align-items: center;
      background: rgba(255, 255, 255, 0.1); color: rgba(255, 255, 255, 0.9);
      border: none; border-radius: 50%; cursor: pointer;
      opacity: 0.85;
      transition: background var(--dur-1) var(--ease), opacity var(--dur-2) var(--ease);
    }
    .ipv-nav:hover { background: rgba(255, 255, 255, 0.2); opacity: 1; }
    .ipv-nav:active { background: rgba(255, 255, 255, 0.3); }
    .ipv-nav:disabled { opacity: 0.25; cursor: default; background: rgba(255, 255, 255, 0.1); }
    .ipv-nav:disabled:hover { background: rgba(255, 255, 255, 0.1); }
    .ipv-prev { left: var(--sp-5); }
    .ipv-next { right: var(--sp-5); }
    .ipv-nav .icon { width: 20px; height: 20px; }
    .ipv-close .icon { width: 16px; height: 16px; }
    .ipv-overlay.ipv-single .ipv-nav { display: none; }
    .ipv-overlay.ipv-single .ipv-count { display: none; }

    /* 焦点环：overlay 白控件恒定白环（04 §6.3 补充裁决）；错误卡重试钮走主题 --focus-ring（global.css button:focus-visible） */
    .ipv-close:focus-visible,
    .ipv-nav:focus-visible {
      outline: none;
      box-shadow: 0 0 0 3.5px rgba(255, 255, 255, 0.45);  /* 豁免色② */
    }

    /* 错误卡：主题令牌内的面板语义（03 §4.3），不豁免 */
    .ipv-error {
      position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%);
      width: 320px; max-width: calc(100vw - 32px);
      background: var(--surface);
      border-radius: var(--radius-xl);
      box-shadow: var(--shadow-window);
      padding: var(--sp-6);
      display: flex; flex-direction: column; align-items: center;
      text-align: center;
    }
    .ipv-error-icon {
      width: 40px; height: 40px; border-radius: 50%;
      background: var(--fill-2); color: var(--text-3);
      display: flex; align-items: center; justify-content: center;
      margin-bottom: var(--sp-3);
    }
    .ipv-error-icon .icon { width: 20px; height: 20px; }
    .ipv-error-title {
      font-size: var(--fs-4); font-weight: var(--fw-semibold);
      color: var(--text-1); line-height: 1.45;
    }
    .ipv-error-sub {
      margin-top: var(--sp-1);
      font-size: var(--fs-3); font-weight: var(--fw-regular);
      color: var(--text-2); line-height: 1.45;
    }
    .ipv-retry {
      margin-top: var(--sp-4);
      height: 32px; padding: 0 14px; font-size: var(--fs-2);
      justify-content: center;
    }

    /* 触摸：关闭钮 44px / 重试钮 36px（镜像 global.css coarse 规则，03 §9）；≤768px 布局（04 §7.2） */
    @media (pointer: coarse) {
      .ipv-close { width: 44px; height: 44px; }
      .ipv-retry { height: 36px; }
    }
    @media (max-width: 768px) {
      .ipv-prev { left: 8px; }
      .ipv-next { right: 8px; }
      .ipv-meta { max-width: calc(40vw + 30vw); }
      .ipv-name { max-width: 40vw; }
    }
  `)

  // ---------- 会话（每次打开一个独立状态对象；防重复打开裁决：已有会话先同步 close 再全新打开，旧会话的异步尾巴被 session 身份守卫隔离） ----------
  let session = null

  const extOf = (e) => {
    if (e && typeof e.ext === 'string' && e.ext) return e.ext.toLowerCase()
    const name = e && typeof e.name === 'string' ? e.name : ''
    const i = name.lastIndexOf('.')
    return i >= 0 ? name.slice(i + 1).toLowerCase() : ''
  }

  // ---------- 关闭（顺序固定，04 §2.2：移除监听 → abort → 焦点还原 → fade 退场 → remove） ----------
  function close() {
    const s = session
    if (!s || s.closed) return
    s.closed = true
    document.removeEventListener('keydown', onKey, true)
    s.overlay.removeEventListener('click', onOverlayClick)
    if (s.ctrl) {
      try { s.ctrl.abort() } catch { /* ignore */ }
      s.ctrl = null
    }
    const el = s.restoreFocusEl
    s.restoreFocusEl = null
    if (el && el.isConnected && typeof el.focus === 'function') {
      try { el.focus({ preventScroll: true }) } catch { /* ignore */ }
    }
    const node = s.overlay
    session = null
    node.classList.remove('ipv-shown')
    node.classList.add('ipv-closing')
    let removed = false
    const remove = () => {
      if (removed) return
      removed = true
      clearTimeout(fallback)
      node.removeEventListener('transitionend', remove)
      node.remove()
    }
    // transitionend 兜底（reduced-motion / display:none 祖先下可能不触发，04 §2.2/R4）
    const fallback = setTimeout(remove, EXIT_MS + 60)
    node.addEventListener('transitionend', remove)
  }

  // ---------- 键盘：document capture + stopPropagation（R1：Esc 不下放到应用层 Esc 栈） ----------
  function onKey(e) {
    const s = session
    if (!s || s.closed) return
    if (e.ctrlKey || e.metaKey || e.altKey) return
    if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      close()
      return
    }
    if (e.key === 'Tab') {
      const focusables = Array.from(s.overlay.querySelectorAll('button:not([disabled])'))
      if (!focusables.length) { e.preventDefault(); e.stopPropagation(); return }
      const first = focusables[0]
      const last = focusables[focusables.length - 1]
      const active = document.activeElement
      if (!s.overlay.contains(active)) {
        // 焦点曾因错误卡隐藏等原因逸出（落 body）时拉回圈定环内
        e.preventDefault()
        first.focus()
      } else if (e.shiftKey && (active === first || active === s.overlay)) {
        e.preventDefault()
        last.focus()
      } else if (!e.shiftKey && active === last) {
        e.preventDefault()
        first.focus()
      }
      e.stopPropagation()
      return
    }
    if (s.album.length > 1 && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault()
      e.stopPropagation()
      goTo(s.index + (e.key === 'ArrowLeft' ? -1 : 1))
    }
  }

  function onOverlayClick(e) {
    // backdrop 关闭判定：仅 overlay 根自身（图片/顶栏/导航钮/错误卡均不冒泡到该判定，04 §2.1）
    if (e.target === session?.overlay) close()
  }

  // ---------- 导航状态机（04 §4.3：切换中合并为最终目标） ----------
  function goTo(target) {
    const s = session
    if (!s || s.closed || s.album.length < 2) return
    const t = Math.max(0, Math.min(s.album.length - 1, target))
    if (s.switching) {
      s.pendingTarget = t
      return
    }
    if (t === s.index) return
    loadIndex(t)
  }

  function loadImage(img, url) {
    return new Promise((resolve, reject) => {
      img.onload = () => resolve()
      img.onerror = () => reject(new Error('图片加载失败'))
      img.src = url
    })
  }

  async function loadIndex(i) {
    const s = session
    if (!s || s.closed) return
    if (s.ctrl) {
      try { s.ctrl.abort() } catch { /* ignore */ }
      s.ctrl = null
    }
    s.switching = true
    s.index = i
    const entry = s.album[i]
    updateChrome(s, entry, i)
    // 切图不白屏（04 §5.3 修订版）：旧图原地保持 opacity:1，仅升起 spinner
    s.spinnerEl.hidden = false
    s.errorCardEl.hidden = true
    s.ctrl = new AbortController()
    const ctrl = s.ctrl  // 定时器闭包捕获本代 ctrl，避免旧会话尾巴误伤新会话
    const timer = setTimeout(() => {
      try { ctrl.abort() } catch { /* ignore */ }
    }, TIMEOUT_MS)
    try {
      const res = await ctx.api.downloadUrl(entry.id, s.scope, { signal: ctrl.signal })
      if (s.closed || session !== s) return
      const url = res && res.url
      if (!url) throw new Error('未取得有效直链')
      await loadImage(s.imgEl, url)
      if (s.closed || session !== s) return
      s.spinnerEl.hidden = true
      revealImage(s.imgEl)
      // 焦点若因错误卡隐藏而逸出到 body，拉回容器保证键盘路径可用
      if (!s.overlay.contains(document.activeElement)) s.overlay.focus({ preventScroll: true })
      // aria-live 播报在 onload 更新（04 §6.2）：结果才是信息，「正在加载」是噪音
      if (s.album.length > 1) {
        s.countEl.textContent = `${entry.name}，第 ${i + 1} 张，共 ${s.album.length} 张`
      }
    } catch {
      if (s.closed || session !== s) return
      // 错误卡替换 spinner（互斥）；旧图（若有）保持原地（04 §5.2/§5.3）
      s.spinnerEl.hidden = true
      s.errorCardEl.hidden = false
      s.retryBtn.focus({ preventScroll: true })
    } finally {
      clearTimeout(timer)
      if (s.ctrl === ctrl) s.ctrl = null
      s.switching = false
      // onload 或 onerror 都吸收 pending 目标（04 §4.3：完成即发起下一次切换）
      if (!s.closed && session === s && s.pendingTarget !== null) {
        const t = s.pendingTarget
        s.pendingTarget = null
        if (t !== s.index) loadIndex(t)
      }
    }
  }

  // onload 单程淡入（04 §5.3）：关 transition → 置 0 → 强制 reflow → 开 transition → 淡入
  function revealImage(img) {
    img.style.transition = 'none'
    img.style.opacity = '0'
    void img.getBoundingClientRect()
    img.style.transition = ''
    img.style.opacity = '1'
  }

  function updateChrome(s, entry, i) {
    const total = s.album.length
    s.nameEl.textContent = entry.name
    s.imgEl.alt = entry.name
    if (total > 1) s.countEl.textContent = `${i + 1} / ${total}`
    s.prevBtn.disabled = i <= 0
    s.nextBtn.disabled = i >= total - 1
    s.overlay.classList.toggle('ipv-single', total < 2)
  }

  // ---------- 打开链路（04 §1.3 / §8.1） ----------
  async function run({ entry, scope: sc, entries: list }) {
    if (!entry) return
    // 防重复打开：已有会话先走完整 close（fade 退场由其节点自行完成，不阻塞新实例）
    if (session) close()
    const s = {
      overlay: null, imgEl: null, spinnerEl: null, errorCardEl: null,
      nameEl: null, countEl: null, prevBtn: null, nextBtn: null, retryBtn: null,
      album: [], index: 0, scope: 'personal',
      switching: false, pendingTarget: null,
      restoreFocusEl: null, ctrl: null, closed: false
    }
    // 1. 同步记录焦点还原目标（早于菜单销毁，04 §2.3/R5）
    s.restoreFocusEl = document.activeElement
    // 2. 相册 = entries 浅拷贝快照过滤（保持显示顺序，不订阅变更，04 §1.2/§1.4）
    s.scope = typeof sc === 'string' && sc ? sc : 'personal'
    const snapshot = Array.isArray(list) ? Array.from(list) : []
    let alb = snapshot.filter((e) => e && !e.is_dir && IMG_EXTS.has(extOf(e)))
    let start = alb.findIndex((e) => e && e.id === entry.id)
    if (start < 0) {
      // 兜底单图模式：entries 空 / 不含当前文件 → 只看这一张（04 §1.2）
      alb = [entry]
      start = 0
    }
    s.album = alb
    s.index = start
    session = s
    // 3. 构建 overlay DOM（DOM 顺序 = Tab 序：顶栏关闭钮 → 舞台重试钮 → 导航×2，04 §8.1）
    s.overlay = document.createElement('div')
    s.overlay.className = 'ipv-overlay'
    s.overlay.setAttribute('role', 'dialog')
    s.overlay.setAttribute('aria-modal', 'true')
    s.overlay.setAttribute('aria-label', '图片预览')
    s.overlay.tabIndex = -1

    const topbar = document.createElement('div')
    topbar.className = 'ipv-topbar'
    const meta = document.createElement('div')
    meta.className = 'ipv-meta'
    s.nameEl = document.createElement('span')
    s.nameEl.className = 'ipv-name'
    s.countEl = document.createElement('span')
    s.countEl.className = 'ipv-count'
    s.countEl.setAttribute('aria-live', 'polite')  // 计数节点即播报源（04 §6.2）
    meta.append(s.nameEl, s.countEl)
    const closeBtn = document.createElement('button')
    closeBtn.type = 'button'
    closeBtn.className = 'ipv-close'
    closeBtn.setAttribute('aria-label', '关闭预览')
    closeBtn.innerHTML = '<svg class="icon" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>'
    closeBtn.addEventListener('click', close)
    topbar.append(meta, closeBtn)

    const stage = document.createElement('div')
    stage.className = 'ipv-stage'
    s.imgEl = document.createElement('img')
    s.imgEl.className = 'ipv-img'
    s.imgEl.decoding = 'async'
    s.imgEl.alt = ''
    s.spinnerEl = document.createElement('div')
    s.spinnerEl.className = 'ipv-spinner'
    s.spinnerEl.setAttribute('aria-hidden', 'true')
    s.errorCardEl = document.createElement('div')
    s.errorCardEl.className = 'ipv-error'
    s.errorCardEl.hidden = true
    const iconWrap = document.createElement('div')
    iconWrap.className = 'ipv-error-icon'
    iconWrap.innerHTML = '<svg class="icon" viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>'
    const errTitle = document.createElement('p')
    errTitle.className = 'ipv-error-title'
    errTitle.textContent = '图片加载失败'
    const errSub = document.createElement('p')
    errSub.className = 'ipv-error-sub'
    errSub.textContent = '直链可能已过期，请重试或稍后再看'
    s.retryBtn = document.createElement('button')
    s.retryBtn.type = 'button'
    s.retryBtn.className = 'ipv-retry primary'
    s.retryBtn.textContent = '重试'
    s.retryBtn.addEventListener('click', () => {
      // 重试 = 以当前 index 重跑整段取链流程；不重建 overlay、不重置相册、不动 index（04 §5.2）
      const cur = session
      if (cur === s && !s.closed && !s.switching) loadIndex(s.index)
    })
    s.errorCardEl.append(iconWrap, errTitle, errSub, s.retryBtn)
    stage.append(s.imgEl, s.spinnerEl, s.errorCardEl)

    s.prevBtn = document.createElement('button')
    s.prevBtn.type = 'button'
    s.prevBtn.className = 'ipv-nav ipv-prev'
    s.prevBtn.setAttribute('aria-label', '上一张图片')
    s.prevBtn.innerHTML = '<svg class="icon" viewBox="0 0 24 24"><path d="M15 6l-6 6 6 6"/></svg>'
    s.prevBtn.addEventListener('click', () => goTo(s.index - 1))
    s.nextBtn = document.createElement('button')
    s.nextBtn.type = 'button'
    s.nextBtn.className = 'ipv-nav ipv-next'
    s.nextBtn.setAttribute('aria-label', '下一张图片')
    s.nextBtn.innerHTML = '<svg class="icon" viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></svg>'
    s.nextBtn.addEventListener('click', () => goTo(s.index + 1))

    s.overlay.append(topbar, stage, s.prevBtn, s.nextBtn)
    s.overlay.addEventListener('click', onOverlayClick)
    // 4. 挂 document capture 键盘监听（04 §2.2）→ 挂载 → 焦点落容器（§3.2）→ 同帧发起首张取数
    document.addEventListener('keydown', onKey, true)
    document.body.appendChild(s.overlay)
    void s.overlay.getBoundingClientRect()  // 强制 reflow，让 220ms 入场 fade 生效
    s.overlay.classList.add('ipv-shown')
    s.overlay.focus({ preventScroll: true })
    updateChrome(s, s.album[s.index], s.index)
    loadIndex(s.index)
  }

  // 停用/卸载兜底：灯箱开着时必须走完整 close（04 §2.2 监听器清单）
  ctx.onDispose(() => {
    if (session) close()
  })

  return ctx.registerFileAction({
    id: 'image-preview',
    label: '预览图片',
    when: (entry) => !!entry && !entry.is_dir && IMG_EXTS.has(extOf(entry)),
    run
  })
}
