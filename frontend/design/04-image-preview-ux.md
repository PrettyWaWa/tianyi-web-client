# 04 交互规范 · 图片预览插件（Quick Look 式灯箱，Phase 2）

> 配套文件：`03-image-preview-visual.md`（视觉裁决，本文全部沿用）、`01-visual-spec.md` + `global.css`（令牌基线）。
> 本文面向 Phase 3（插件实现）：插件为原生 DOM + `ctx.injectStyle`，无 Vue Teleport，无 Esc 栈接入（`pushEsc` 不可用），所有键盘监听由插件自行 document 级挂载并在关闭时移除。
> 与 03 有且仅有一处修订（见 §5.3，切图半程 fade），已标注裁决理由，Phase 3 按本文执行。

---

## 0. 术语与上下文假设

- **触发上下文**：`runFileAction`（FilesView.vue:1193）现有签名 `{ entry, toast, openDrawer, closeDrawer }`，本插件需求扩展为 `{ entry, toast, openDrawer, closeDrawer, scope, entries }`。`scope` = `'personal' | 'family'`；`entries` = 当前视图目录条目列表（FileEntry 数组，snake_case：`id / parent_id / name / is_dir / size / modified / ext`），**顺序 = 当前视图显示顺序**（FilesView 渲染顺序，不重排）。
- **菜单位置**：插件动作出现在右键菜单的插件分组（现状 `entryMenuItems` 行为，位于「下载」之后、内置操作区），语义 = 对当前右键的这一个文件生效。菜单项点击后右键菜单按现状自行关闭，灯箱在其上层打开——无需插件干预。
- **toast 挂起**：灯箱 z-index 70 > toast 60，灯箱打开期间一律不用 toast；加载/失败反馈全部在灯箱内呈现（03 §2 已裁决）。插件代码中不调用 `toast` 即可，无需「补发队列」机制。

---

## 1. 打开链路

### 1.1 入口与资格

- 菜单项文案：**「预览图片」**。
- `when(entry)` 资格判断：`!entry.is_dir` 且扩展名命中图片白名单。扩展名取 `entry.name` 最后一个 `.` 之后的小写串（`entry.ext` 若存在则优先用 `entry.ext`，仍需 lowercase 归一）。
- 白名单：`jpg, jpeg, png, gif, webp, bmp, avif, svg`。

### 1.2 相册构成（多图模式）

```
album = entries.filter(e => !e.is_dir && extOf(e) ∈ 白名单)   // 保持 entries 原顺序
start = album.findIndex(e => e.id === entry.id)
```

- `start >= 0` → 多图模式，从 `start` 起播，计数「start+1 / album.length」。
- **兜底（单图模式）**：`entries` 为空 / 未提供 / 不含当前文件（`start < 0`）→ 相册 = `[entry]`，只显示该文件：无导航钮（03 §6 整对隐藏）、无计数（03 §5 单图隐藏计数）。当前文件**不在图片白名单**时理论上不触发本插件（when 拦截），若仍被调用则照常单图加载，失败走 §5 错误卡。

### 1.3 打开时序（一次右键到可交互）

1. `run()` 被调用，**同步**记录 `restoreFocusEl = document.activeElement`（见 §2.3）。
2. 构建相册、创建 overlay DOM（`position: fixed` 隐形挂载即全屏，无 Teleport，直接 `document.body.appendChild`）。
3. 同帧 `.focus()` 灯箱容器（`tabindex="-1"`，见 §3.2）——保证 ←/→ 立即生效。
4. overlay fade 入场 220ms（03 §3），同时立即发起第一张的 `downloadUrl` 请求（§5.1），舞台上显示 spinner（03 §4.2）。**入场动画不阻塞取数**。
5. v1 不预加载相邻图片（预加载记入 §9 P2）。

### 1.4 高风险标注

- `entries` 若被调用方传了响应式代理（Vue reactive 数组），插件侧只做一次性快照（展开为普通数组），**不订阅变更**——灯箱打开期间目录刷新不影响已打开的相册（关掉重开才是正确路径，符合 Quick Look 心智）。

---

## 2. 关闭规则

### 2.1 三条等价路径

| 路径 | 判定 |
|---|---|
| Esc | document 级 keydown（capture），见 §3.1 |
| 点 backdrop | click 落点在 overlay 根节点自身（图片、顶栏子元素、导航钮、错误卡均不冒泡到该判定）；03 §3「点击遮罩非按钮区域均视为空白」的落地实现 = overlay 根监听 click，`e.target === overlay` 才关 |
| 关闭钮 | 顶栏右侧 32px 圆形 ghost（03 §5） |

三条路径调用同一个 `close()`，效果完全一致：无确认、无二次提示、可逆（重开即恢复）。

### 2.2 关闭时序与监听器清单

`close()` 职责（顺序固定）：

1. 移除 document 级监听器（下表全部）；
2. 中止进行中的 `AbortController`（§5.1）；
3. 还原焦点（§2.3）；
4. overlay fade 退场 150ms（03 §3），`transitionend`（或 150ms 兜底 setTimeout，防 transitionend 丢失）后 `removeChild` 并置空引用。

**打开期间插件挂载的 document 级监听器清单**（全部在打开时注册、close 第 1 步与 `ctx.onDispose` 兜底移除——插件被停用/卸载时若灯箱仍开着，必须同样走完整 close 流程）：

| 监听 | 阶段 | 职责 |
|---|---|---|
| `keydown` | **capture（`true`）** | Esc 关闭、←/→ 导航、Tab 焦点圈定（§3）；对已处理按键 `stopPropagation()`，防止同一按键再次触发应用层 Esc 栈（FilesView 的 `setEscFallback(clearSelection)` 等在灯箱打开期间不应消费） |
| `click` | bubble（挂在 overlay 根，非 document） | backdrop 关闭判定 |

> 裁决：keydown 用 **capture + stopPropagation** 而非普通 bubble 监听。理由：插件无法接入 `pushEsc`（App.vue 的 Esc 栈对插件不可见），若用 bubble 监听，App 的 Esc 处理器可能先于/同时于插件触发，出现「关灯箱的同时清除了文件选中」的双重消费。capture 阶段截获是插件在无栈接入能力下的唯一干净方案。

### 2.3 焦点还原

- 打开前（§1.3 第 1 步）记录 `document.activeElement`。
- 关闭时：若该元素仍在 DOM 且可聚焦（`typeof el.focus === 'function'`，且未 `disabled`/未从文档移除）→ `el.focus({ preventScroll: true })`；否则**放弃还原**（不猜测替代目标）。
- 已知局限（接受并记录）：鼠标右键通常不移动焦点，`activeElement` 多为 `body` 或此前键盘聚焦的行。为 `body` 时还原是自然 no-op；键盘用户（Tab 到文件行后按 Menu 键/Shift+F10 触发菜单）可正确还原到所在行。将「FilesView 在 run 上下文补传 `triggerEl`」列为后续增强（§8 风险表 R6），v1 不阻塞。

---

## 3. 键盘

### 3.1 键位表

| 键 | 行为 |
|---|---|
| `Esc` | 关闭灯箱（capture 截获，§2.2） |
| `←` / `→` | 上一张 / 下一张；越界（首张按 ←、末张按 →）**无任何动作**，与按钮 disabled 同步（§4.1） |
| `Tab` / `Shift+Tab` | 焦点圈定在灯箱内循环（§3.3） |
| 其他键 | 不截获（不 stopPropagation），保持系统默认 |

单图模式：←/→ 直接不注册语义（导航钮已隐藏），仅 Esc/Tab 有效。

### 3.2 打开瞬间的焦点落点（裁决）

焦点落**灯箱容器**：overlay 根节点 `tabindex="-1"` + 打开时同步 `.focus()`。

- 理由：容器聚焦保证 ←/→ 无需先 Tab 即生效；同时 Tab 序列的起点在容器，第一个 Tab 落到顶栏关闭钮，循环顺序可预期（§3.3）。
- 不落关闭钮/导航钮：会把「关闭」暗示为首选动作，且单图模式下导航钮不存在导致首 Tab 目标不确定。
- 焦点落在 `tabindex="-1"` 容器上**不显示**焦点环（只有 `:focus-visible` 才显示，容器不匹配），无视觉噪音。

### 3.3 Tab 圈定（焦点陷阱）

- 可聚焦集合 = overlay 内所有未 `disabled` 的 `button`（关闭钮、导航钮×2、错误卡重试钮[仅失败态存在]），按 DOM 顺序。
- Tab 在末尾→回头一个，Shift+Tab 反向；用 keydown capture 实现（§2.2 的同一监听器内处理）。
- disabled 按钮天然不可聚焦，集合动态计算即可，无需额外 aria-hidden。
- 灯箱是全屏模态（z 70 恒深黑遮罩），圈定语义等同 `aria-modal=true`（§6.1），无需再管 overlay 之外的内容。

---

## 4. 导航语义

### 4.1 边界禁用，不循环

- 首/末张时对应钮 `disabled`：`opacity: 0.25 + cursor: default`，**不隐藏**（03 §6 已裁决，与音乐队列「越界禁用」一致）。键盘同步无动作。
- 单图模式整对隐藏（03 §6），与「越界禁用」是两种状态，不得混用。

### 4.2 计数

- 「n / total」随切图实时更新（顶栏，03 §5）。
- 同一节点即 `aria-live="polite"` 播报源（§6.2），DOM 复用不重建。

### 4.3 快速连按 ←/→ 的节流（裁决：切图中合并为最终目标）

状态机（单个 `switching` 标志 + 一个 `pendingTarget` 变量）：

- 空闲态收到导航 → 进入 `switching`，目标 = 请求 index。
- `switching` 期间再收到导航 → **不发起新请求**，仅覆写 `pendingTarget = 新目标 index`（连按 N 次只保留最终落点，不逐张排队）。
- 当前切换完成（onload 或 onerror）→ 若 `pendingTarget !== null` 且 ≠ 当前 index：立即以它发起下一次切换并清空；否则回空闲态。
- 合并窗口的显式时长不需要定时器——「切换进行中」本身就是窗口（一张图加载完自动吸收 pending），无需 150ms 定时器。150ms 淡入淡出期间到达的请求同样落入 pending。
- 越界检查在「接受请求」时做：pending 目标也要 clamp 在 [0, total-1]。

> 理由：逐张排队会造成「连按 5 次闪过 5 张」的网络放大（5 次直链请求 + 5 次解码）；最终目标合并是 Photos/macOS 预览的实际观感。定时器方案在慢网络下窗口不可控，状态机方案窗口与实际加载时长天然对齐。

---

## 5. 加载 / 失败态

### 5.1 直链获取：10s 超时

```js
const ctrl = new AbortController()
const timer = setTimeout(() => ctrl.abort(), 10000)
const { url } = await api.downloadUrl(id, scope, { signal: ctrl.signal })
// finally: clearTimeout(timer)
```

- `fetch` 失败 / 401（会话过期）/ 超时 abort → 一律进入 §5.2 错误卡（超时不做区分文案，错误卡次文案已覆盖「稍后再看」语义）。
- **img 加载与直链获取是两段**：`downloadUrl` 拿到 `{ url }` 后才赋 `img.src`；`img` 的 `onerror` 同样进错误卡。两段共享同一错误卡入口，重试按钮重跑整段。
- 直链 url 含一次性签名，**不做缓存复用**：每次切换/重试都重新 `downloadUrl`（v1 简化；直链过期问题的根治靠重取而非缓存）。

### 5.2 失败态（03 §4.3 错误卡，主题令牌内）

- 错误卡出现在舞台中央，**替换 spinner**（同一位置互斥）；上一张若已显示则保留在原位（见 §5.3），错误卡叠于其上。
- 重试 = 以当前 index 重新执行 §5.1 全流程：重新 fetch 直链 → 换 `img.src`。**不重建 overlay、不重置相册、不动当前 index**。
- 重试期间错误卡退回 spinner；再次失败回错误卡（无限次可重试，不做次数限制）。
- 文案沿用 03 §4.3：「图片加载失败」+「直链可能已过期，请重试或稍后再看」——直链过期是主要怀疑对象，文案已按此措辞，不再追加时间戳等诊断信息（v1 克制）。

### 5.3 切图不白屏（**对 03 §8 的唯一修订**，裁决）

03 §8 裁决的「单元素方案」是：切图时 `opacity 1→0`（75ms）→ 换 src → onload 后 `0→1`（75ms）。前半程把旧图隐藏了，与本规范「上一张的 img 保留显示至新图就绪或失败（避免白屏闪烁）」直接冲突。**裁决如下，Phase 3 按此执行**：

- 切图时**不做 `opacity 1→0` 半程**：旧图保持 `opacity: 1` 原地不动（浏览器对同一 `<img>` 换 `src` 时，新图解码完成前持续绘制旧位图，旧图天然不消失），仅在舞台中央升起 spinner。
- `onload`（新图已解码）后：将 opacity 置 0 并关闭 transition → 强制 reflow → 开启 transition 淡入 `0→1`（75ms，`--ease`）。此时淡入揭示的已是新图，总感知 = 加载时长 + 75ms，比 03 方案的固定 150ms 更短且全程无黑帧/空舞台。
- `onerror`：保持旧图 + spinner 换错误卡（§5.2），同样无白屏。
- reduced-motion：75ms 淡入被 global.css 全局压为瞬时，新图直接出现，可接受（03 §8 已认可该降级）。

> 修订理由：03 §8 方案在「换 src 前 opacity→0」与「避免白屏」两个目标上自相矛盾（半程 75ms 内舞台是空的，慢网络下 spinner 之外的舞台区域全黑，旧图信息丢失）。保留 03 的核心裁决（单 img、单元素 opacity、无双图叠加、总时长落在规范区间）不变，只砍掉与目标冲突的半程下潜。**这是对 03 的显式修订，以本文为准。**

---

## 6. 无障碍

### 6.1 语义结构

| 项 | 值 |
|---|---|
| overlay 根 | `role="dialog"` `aria-modal="true"` `aria-label="图片预览"` |
| `<img>` | `alt` = 文件名（如 `alt="风景.jpg"`；加载失败时 alt 保留，错误卡另行走读） |
| 关闭钮 | `aria-label="关闭预览"` |
| 上一张 / 下一张 | `aria-label="上一张图片"` / `aria-label="下一张图片"`（disabled 态由原生 disabled 传达） |
| 重试钮 | 文案「重试」即可读，无需额外 label |
| spinner | `aria-hidden="true"`（纯装饰，加载状态由 §6.2 播报） |

### 6.2 动态播报（aria-live）

- 顶栏计数节点即 live region：`aria-live="polite"`（`role` 缺省，不做 assertive——切图是高频事件，polite 不打断）。
- 切图完成（onload）时更新其文本为 `文件名，第 n 张，共 total 张`；打开首张成功后同样更新一次（读屏用户能听到「已就绪 + 位置」）。单图模式计数节点不存在，改由 img alt + dialog label 承担，不追加隐藏 live 节点（保持最小）。
- 播报在 onload 时更新而非请求发出时——「正在加载」对读屏用户是噪音，结果才是信息。

### 6.3 焦点环

- **overlay 上的白色控件**（关闭钮、导航钮）：恒深黑底上 accent 蓝环（`--focus-ring`）对比不足。裁决：`focus-visible` 时 `box-shadow: 0 0 0 3.5px rgba(255, 255, 255, 0.45)`，恒定白色、豁免于主题——与 03 §5「overlay 上白色系豁免」同一豁免逻辑（白色 rgba 对黑底 ≈ 12:1），并写进插件 `injectStyle` 的样式里。**这是对 03 的补充而非冲突**（03 未定义 overlay 白控件的焦点环）。
- **错误卡重试钮**：主题令牌内，沿用 `--focus-ring`（03 §4.3），不例外。
- 键盘焦点顺序 = §3.3 的 DOM 顺序；打开时容器聚焦不显示环（§3.2）。

### 6.4 reduced-motion

- 全部动画（fade 入退场、75ms 切图淡入、hover 过渡）走 CSS transition/animation，被 global.css 的全局降级规则自动压为瞬时；插件**禁止**任何 JS 逐帧动画或依赖 transitionend 的逻辑必带 setTimeout 兜底（§2.2 第 4 步已要求）。
- spinner 的 `animation: spin` 同样被压为静止圆环（03 §8 已认可）。

---

## 7. 触摸 / 响应式

### 7.1 `pointer: coarse`

| 元素 | 要求 |
|---|---|
| 导航钮 | 44px（已是，03 §6/§9） |
| 关闭钮 | 44px（复用 `button.icon-btn` 的 coarse 规则或镜像，03 §9） |
| 重试钮 | ≥ 36px 高（`button.sm` coarse，03 §9） |
| 顶栏文件名/计数 | v1 不可点，无命中区要求 |

- touch 下 hover 显形退化为常驻 opacity 0.85（03 §9 已认可，无额外处理）。
- 触摸无 hover，backdrop 点击关闭在触摸端同样成立（tap overlay 空白处）。

### 7.2 ≤768px 布局裁决

- **导航钮**：保持悬浮两侧但贴边改为 `left/right: 8px`，尺寸保持 44px（命中优先）；允许压在图片上（90vw 图 + 44px 钮在 375px 屏上必然重叠，半透明白钮压图是 iOS 照片类 App 的成熟形态，可接受；按钮 `background rgba(255,255,255,.1)` 提供最低限度的可辨性）。
- **顶栏精简**：文件名 `max-width` 收窄至 40vw（给计数让位），计数保留；高度 56px 不变。不裁掉文件名——错误排查时需要知道「哪张图打不开」。
- **图片约束**：`max-width: 90vw; max-height: 86vh` 不变（竖图在窄屏由 86vh 主导，横图由 90vw 主导，规则自洽）。
- **错误卡**：宽 320px 在 ≤360px 屏加 `max-width: calc(100vw - 32px)` 兜底。

### 7.3 手势（v1 不做，见 §9）

双指捏合缩放、双击缩放、左右滑动切图均为 P2。触摸端 v1 的切图路径只有导航钮——44px 钮 + 8px 贴边保证单手可达。

---

## 8. 给 Phase 3 的实现要点清单

### 8.1 `plugin-store/plugins/image-preview/plugin.js` 结构顺序

```
1. activate(ctx) 入口
2. 常量：IMG_EXTS 白名单、TIMEOUT_MS = 10000
3. registerFileAction({ id: 'image-preview', label: '预览图片', when: extInWhitelist, run })
4. run({ entry, scope, entries }) 内：
   a. 快照 entries（普通数组）、构建 album + startIndex（兜底单图 §1.2）
   b. 记录 restoreFocusEl（§2.3）
   c. buildOverlay()：role=dialog aria-modal aria-label，container tabindex=-1
      （顶栏[文件名/计数 live 区/关闭钮] + 舞台[img/spinner/错误卡] + 导航钮×2，DOM 顺序即 Tab 序）
   d. injectStyle（一次性，幂等——已注入则跳过；含 §6.3 白色焦点环、§7.2 媒体查询）
   e. document.addEventListener('keydown', onKey, true)（capture，§2.2）
   f. container.focus() → loadIndex(startIndex)
   g. ctx.onDispose(() => 若灯箱开着则完整 close())（§2.2 兜底）
5. loadIndex(i)：状态机（§4.3）+ AbortController 10s（§5.1）+ onload/onerror（§5.2/§5.3）
6. close()：移除监听 → abort → 还原焦点 → fade 退场（transitionend + 150ms 兜底）→ removeChild
7. return 无需注销器（registerFileAction 由宿主管理）；onDispose 必须覆盖「停用时灯箱开着」
```

### 8.2 FilesView 需要补的字段（唯一代码改动点）

- `runFileAction`（1193 行附近）：`action.run({ entry, toast, openDrawer, closeDrawer, scope: scope.value, entries: [...entries.value] })`——`entries` 取当前视图条目数组的**浅拷贝快照**（§1.4），`scope` 已有 ref 直接取值。改动约 2 行，风险最低。

### 8.3 store.json 条目

- 新增：`id: "image-preview"`、`name: "图片预览"`、`version: "1.0.0"`、`description`（≤300 字）、`author`、`tags`（建议 `["文件","预览"]`）、`icon`（24 viewBox path 数组，1.7 描边语义）、`entry: "plugins/image-preview/plugin.js"`、`sha256`（文件定稿后 `Get-FileHash`/`sha256sum` 计算，**最后填**）。
- validate.mjs 无需改动（现有校验已覆盖全部字段）；跑 `node plugin-store/validate.mjs` 必须通过。

### 8.4 构建与验收

- `cd frontend && npm run build` 通过（插件是商店侧独立文件，不进 vite 打包，但构建确认宿主未被 8.2 改动破坏）。
- 手验最小集：多图起播定位、Esc/backdrop/关闭钮三路径、焦点还原、越界禁用、连按合并、超时错误卡+重试、≤768 布局、深色模式错误卡。

### 8.5 风险表

| # | 风险 | 缓解 |
|---|---|---|
| R1 | **capture keydown 与应用 Esc 栈的时序**：capture 截获后应用层监听不触发，是预期；但若未来应用层也改用 capture 且注册更早，会出现双消费 | stopPropagation 在 capture 内已阻断同层后续监听；Phase 3 在 close 时严格移除监听（§2.2 清单） |
| R2 | 直链 10s 超时对大图偏紧：`downloadUrl` 只是拿 URL（快），但慢网下「拿 URL + img 下载」合计可能超 10s | 超时只罩 `downloadUrl` fetch；img 下载不设超时（浏览器自身超时兜底），错误卡可重试 |
| R3 | `entries` 顺序与显示顺序不一致（未来列表排序改动） | 快照取自 `entries.value` 即渲染源数据，天然同序；Phase 3 不做任何排序 |
| R4 | transitionend 不触发（display:none 祖先/reduced-motion） | 150ms setTimeout 兜底（§2.2） |
| R5 | 菜单项点击后 activeElement 已丢失（菜单销毁） | 打开时记录发生在 run() 同步段，早于菜单销毁；body 场景 no-op 可接受（§2.3） |
| R6 | 右键触发元素未聚焦时焦点还原落空 | v1 接受；增强项（run 上下文补 triggerEl）记为 backlog，不阻塞 |
| R7 | store.json sha256 与 plugin.js 内容不同步 | 流程约束：plugin.js 定稿 → 计算 sha256 → 写 store.json → validate.mjs |

---

## 9. 明确不做（v1 裁剪，均记 P2 backlog）

- ❌ 双指捏合缩放 / 双击缩放（§7.3）
- ❌ 触摸左右滑动切图
- ❌ 相邻图片预加载（R2 风险下预加载会放大网络压力，先观察）
- ❌ 缩略图条 / 点计数呼出（03 §9 预留位，v1 计数不可点）
- ❌ 灯箱内 toast 补发队列（§0：不调 toast 即无此问题）
- ❌ 键盘 Home/End 跳首末张（可后补，非核心路径）
- ❌ FilesView 传 triggerEl 的焦点还原增强（R6）
