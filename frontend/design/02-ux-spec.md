# 02 体验与布局规范 · 天翼云盘网页客户端 Finder 风改版（Phase 2）

> 配套：`frontend/design/01-visual-spec.md`（视觉令牌与组件视觉规格）、`frontend/src/styles/global.css`（令牌唯一来源）。
> 本文档面向 Phase 3（前端实现），所有交互、断点、层级、aria 均已按**现状代码逐一核对**，可直接落地。
> 令牌一律引用 `global.css` 变量名；动效统一 `--dur-1/2/3` + `--ease`，无弹性。

---

## 0. 现状核对结论（Phase 3 实施前必读）

读码核对后，对任务盘点中的几处事实修正/确认：

| # | 结论 | 依据 |
|---|---|---|
| 1 | **FilesView 无多选、无框选、无复选框**：`selected` 为单值 id，仅单选模型 | `FilesView.vue` `select(f)` / `selectedEntry` |
| 2 | **FilesView 无 ↑↓ 键盘导航**；已有：行 `tabindex=0`、Enter 打开、`ContextMenu`/`Shift+F10` 呼出右键菜单 | `onRowKeydown` |
| 3 | **侧栏底部无头像**：底部为「连接状态点 + 容量卡/容量环」；账户信息只在设置页 | `AppSidebar.vue` `side-foot` |
| 4 | **滚动恢复机制已存在但仅 PluginCenterView 有**（模块级 `savedScrollTop`，因视图切换即卸载）；FilesView/MusicPlayerView 无 | `PluginCenterView.vue:303` |
| 5 | **Esc 栈已建立**（`store/shell.js` `pushEsc`/`popEscTop` + `escFallback` 清除选中），全局顺序：顶层浮层 → 导航覆盖层 → 抽屉 → 清除选中 | `App.vue onKeydown` |
| 6 | **≤1023 侧栏已是 off-canvas 覆盖层 + 汉堡钮**（`isNarrow<1024`）；抽屉 ≥1280 停靠（`isWide`） | `App.vue syncViewport` |
| 7 | 视图切换即卸载组件（`component :is`），header 副标题经 `setHeaderSub` 注入 | `App.vue` |
| 8 | z-index 现状混乱：header 2 / 抽屉 4 / scrim 3 / 右键菜单 9 / 拖拽遮罩 8 / **Toast 6（低于弹窗 50，弹窗打开时 Toast 会被遮）** / 弹窗 50 | 各文件 scoped style |

---

## 1. 信息架构总图

### 1.1 路由 / 导航映射表

hash 路由沿用现有 `location.hash` 机制（`App.vue` `onHashChange`，无效 hash 回落 `#files`）。

| hash | 视图组件 | 侧栏入口 | 分组 | header 标题 | header 副标题（`setHeaderSub`） |
|---|---|---|---|---|---|
| `#files`（默认） | `views/FilesView.vue` | 文件 | 主导航 | 文件 | 「N 项」（列表数，现有） |
| `#settings` | `views/SettingsView.vue` | 设置 | 主导航 | 设置 | — |
| `#plugins` | `views/PluginCenterView.vue` | 插件中心 | 扩展 | 插件中心 | — |
| `#capacity` | `plugins/builtin/capacity.js` → `CapacityView.vue` | 容量明细（插件注册，可被停用） | 插件 | 容量明细 | 「个人云与家庭云容量一览」 |
| `#music` | `plugins/builtin/music.js` → `MusicPlayerView.vue` | 音乐播放器（插件注册，可被停用） | 插件 | 音乐播放器 | 「在线试听云盘音乐」 |
| （商店插件可注册更多 view key） | `pluginViews[key].component` | `extensionNav` 动态项 | 插件 | 插件 `title` | — |

**导航不变式（Phase 3 必须保持）**：
- 插件被停用/卸载时其 view/nav 注册即消失；若当前正处于该视图，回落 `#files`（`watch(validKeys)`）。
- 侧栏「容量明细/音乐播放器」等插件项随启停实时增减；「插件中心」为系统项不可消失。
- 壳层抽屉（容量详情 `CapacityPanel`）与侧栏容量摘要并存：≥1024 且侧栏展开时**不再显示** header 容量胶囊（现有 `showPill` 逻辑改为「侧栏折叠态显示」）。

### 1.2 页面内导航层级

- **FilesView**：个人云|家庭云（分段）→ 面包屑钻取（根 → … → 当前）；移动/复制弹窗内独立面包屑浏览。
- **MusicPlayerView**：歌手 → 专辑 → 曲目三层钻取（层 2/3 有返回钮 + 面包屑），层级切换滚动归零、清空搜索（现状保持）。
- **PluginCenterView**：已安装 | 插件商店 两 tab（roving tabindex 现状保持）。

---

## 2. 侧栏规格（AppSidebar 改版 · 新增「文字标签」形态）

### 2.1 宽度与状态机

| 状态 | 宽度 | 触发 |
|---|---|---|
| 展开（默认，Finder 式） | **216px** | 桌面 ≥1024 初始态 |
| 折叠（图标态） | 64px | 用户点击侧栏头部折叠钮 |
| off-canvas 覆盖层 | min(240px, 82vw) | <1024，由 header 汉堡钮唤起 |

- 折叠状态持久化：`localStorage['ty.sidebar.collapsed']`（`'1'`=折叠）。**新增**。
- 折叠/展开动画：width 过渡 `--dur-3`(240ms) `--ease`；64px 态下 nav 项仅图标、`title` 提供文字（现状已有 aria-label/title 逻辑，保留）。
- **断点决策（明确选一种）**：<1024 用 **off-canvas 抽屉 + 汉堡钮**，不做 64px 图标横排。理由：① 现状已实现且带完整 aria（`aria-expanded`/`aria-controls`/焦点还原），改图标横排是无收益回归；② 768–1023 平板横屏上 216px 侧栏挤占内容，off-canvas 按需唤出更优；③ 触屏下图标横排目标过小。CSS `@media (max-width: 1023px)` 与 JS `isNarrow` 保持同一断点，消除现在 CSS 768/JS 1024 的潜在漂移风险（工具栏/列表的 768 差异见 §7，与侧栏断点解耦）。

### 2.2 结构（自上而下）

```
┌ 216px ────────────────────┐
│ 品牌：32px logo（--radius-m）+「天翼云盘 / 网页客户端」 + 折叠钮 │
│ （折叠钮：icon-btn ghost 28px；≤1023 时替换为关闭钮，现状保留）│
├ 分组标题「收藏」─────────┤   ← --fs-1 500 --text-3，padding 16px 16px 4px
│ ▸ 文件      [active]      │   ← 导航项：高 32px、--radius-s、padding 0 10px、gap 10px
│ ▸ 设置                    │
├ 分组标题「插件」─────────┤
│ ▸ 插件中心                │   ← 系统项，恒在
│ ▸ 容量明细（插件注册）     │
│ ▸ 音乐播放器（插件注册）   │
│ ▸ …extensionNav 动态项    │
├ （flex spacer）───────────┤
│ 容量摘要（CapacityCard 精简）│  ← 见 2.4
│ 账户行                     │  ← 新增，见 2.5
└──────────────────────────┘
```

- 底材：`--glass-bg`（同壳层材质，blur 28px saturate 1.2），右缘 1px `--separator`——替换现有白色渐变（`linear-gradient(180deg, rgba(255,255,255,.44)…)` 已废弃）。
- 分组之间用 1px `--separator` 细线或分组标题二选一（**取分组标题**，更 Finder）；「主导航」「插件」两个分组标题。
- 导航项规格（对齐 Phase 1 §4.1）：
  - 图标 16px `svg.icon`，默认 `--text-2`；标签 `--fs-3` `--text-1`。
  - 悬停：`--fill-1` 底；按压：`--fill-3`；**选中：`--fill-selected` 底（即 `--accent-soft`）+ 文字/图标 `--accent`**，字重 `--fw-semibold`。禁灰底粗体组合。
  - `aria-current="page"` 仅当前项；折叠态每项 `aria-label` + `title`。
  - coarse 指针：高 44px（现状已有，保留）。
- 品牌 logo：替换现有蓝色渐变方（`#2e86ff→#0b57e0` 渐变 + 蓝投影违反红线）→ **中性底 `--accent-soft` + `--accent` 描边云朵图标**，或纯 `--fill-2` 底 + `--text-1` 图标（二选一，建议前者，保留一点品牌识别）。

### 2.3 滚动

- 侧栏自身内容不超过视口，无内部滚动；插件项过多时允许侧栏 `overflow-y: auto`（`--scrollbar-thumb` 全局已定义）。
- **视图滚动恢复**：沿用 PluginCenterView 的模块级 `savedScrollTop` 模式，推广到 FilesView（**新增**）：
  - `FilesView` 增加模块级 `let savedScrollTop = 0`；`onBeforeUnmount` 记录 `.page-body` 的 `scrollTop`，`onMounted` 恢复。仅当「同 scope 同目录」时恢复（记录离开时的 `scope + parentId`，不一致则归零）——防止回到文件页时闪跳到无关目录位置。
  - MusicPlayerView 保持「层级切换归零」；CapacityView 内容短，无需。
  - 各视图 `.page-body` 是滚动容器（`global.css` 已定义 `overflow-y: auto`），恢复目标统一为组件根元素。

### 2.4 底部 · 容量摘要

- 展开态：CapacityCard（现有组件，视觉重做对齐 01 规范：`.l2` 容器 + `.meter`，>80% `--warn`、>92% `--danger`），点击打开容量详情抽屉（`open-capacity` 链路不变）。
- 折叠态：CapacityRing 32px（现有），coarse 下 44px。
- 插件被停用时：摘要区不渲染，header 容量胶囊兜底显示（`showPill` 逻辑：折叠态或抽屉面板不存在时显示）。

### 2.5 底部 · 账户行（新增）

- 结构：32px 圆形头像占位（`--fill-2` 底 + 人形线图标，图标 `--text-2`）+ 两行文字（「已登录天翼云盘」`--fs-2` 500 / 连接状态或会话说明 `--fs-1` `--text-3`）。数据源为 `auth`（App.vue 已持有，需下传 prop）。
- 交互：点击整行跳 `#settings`（导航复用 `emit('navigate','settings')`）；不可点击态（登录页不存在侧栏，无需处理）。
- 连接状态点（现状 `.conn`）：并入账户行副行文字（「已连接」绿点 / 「未连接」`--text-3` 点），不再独立胶囊。
- 账户行不承载登出——登出保留在设置页（避免破坏性操作误触）。

---

## 3. 壳层与顶部工具栏规格

### 3.1 壳层

- `.shell`：fixed inset 14px（≤640 为 8px）、`--radius-2xl`、`.glass` 材质——现状保留。
- 布局：`flex`：`AppSidebar(216/64px)` + `main-col(header 52px + view-host)`；右侧抽屉 ≥1280 停靠 360px（现状保留，视觉令牌化：停靠底改 `--bg-2`/`--surface-2` 半透明，覆盖态改 `--surface` 0.93 系——Phase 3 用令牌近似值）。
- `.page-body` 满宽 max 1400px、padding 20px 28px 28px（≤768 16px 16px 20px）——现状保留。

### 3.2 工具栏（52px，逐视图解剖表）

统一结构：`[左：汉堡钮(<1024) + 面包屑/标题] [spacer] [右：视图动作区 + 容量胶囊?] [抽屉钮]`。高 52px、padding 0 18px（≤768 0 12px）、下缘 1px `--separator`、透明底融入壳层。**所有视图级操作上移进工具栏后，各视图 `.page-body` 内不再保留自己的顶部工具条**（FilesView 的 `.file-bar` 移除）。

| 视图 | 左（面包屑/标题区） | 右（动作区，从左到右） |
|---|---|---|
| 文件 | **域切换分段控件（个人云\|家庭云）+ 面包屑**（并排，域切换在最左）；面包屑 >3 级折叠「首/…/父/当前」（现状算法保留）；当前段 `--text-1` 590，可点上级 `--text-2`，chevron 12px `--text-3` | 上传（icon-btn+文字 sm）/ 新建文件夹（ghost sm）/ **视图切换分段控件（列表\|网格）［新增］** / 刷新（icon-btn）；上传/新建在 `loading` 时 disabled |
| 设置 | 视图标题「设置」（`--fs-4` 590） | （空） |
| 插件中心 | 视图标题「插件中心」 | （空；tab/搜索保留在页内，见 3.3） |
| 容量明细 | 视图标题「容量明细」 | 刷新（icon-btn，loading disabled，沿用 3s 冷却） |
| 音乐播放器 | 视图标题「音乐播放器」 | （空；搜索/状态条保留在页内） |
| 登录页 | 不渲染工具栏（LoginView 全屏接管） | — |
| 插件注册视图 | 插件 title | 插件 `headerActions`（现有注册机制，icon-btn ghost / ghost sm） |

通用规则：
- 左区 `max-width: 40%`、溢出 `text-overflow: ellipsis`（现状 `.top-left` 保留）；右区 `flex-shrink: 0`，控件溢出策略：≥1024 全量展示；≤1023 隐藏动作区**文字标签**只留图标；≤640 动作区若仍放不下，仅保留「上传 + 刷新」两个 icon-btn，其余收进文件页右键空白菜单（该菜单已有上传/新建/刷新项，语义等价）。
- 工具栏控件统一 `button.sm`(28px) / `icon-btn`(32px)；coarse 下 36/44px（global.css 已配）。
- 视图标题与面包屑同时存在时（文件页）**以面包屑替代标题**；其余视图显示标题。
- **拖拽上传悬停高亮态**（全窗拖入时）：全屏 `drop-overlay`（Teleport body）改为中性令牌：遮罩 `rgba(0,0,0,.24)` + blur 6px；`drop-card` 用 `--surface` 底、**2px dashed `--accent` 边**（替换现硬编码蓝）、`--shadow-window`、`--radius-xl`；文案「松开以上传 / 上传到 <当前面包屑>」。入场 180ms fade（去 scale 弹跳，符合无弹性红线）。
- **实现方式建议**：扩展现有 `store/shell.js` 注册机制（现有 `setHeaderSub`/`headerMeta`），新增 `setToolbar({ crumbs?, actions? })` / `clearToolbar()`，App.vue 渲染；或 App.vue 对 files 视图传 prop 由 FilesView 回调。Phase 3 任选，但**必须保证切换视图时清理注册**（现有 `onBeforeUnmount → setHeaderSub('')` 模式推广）。

### 3.3 页内保留的次级工具行

- 插件中心：已安装/商店两 tab 改为 Phase 1 §4.9 分段控件（`--fill-2` 轨道 + `--surface` 选中滑块 220ms）；商店搜索框/刷新/商店源按钮保留在商店 panel 内（不上工具栏——搜索是商店面板态专属）。
- 音乐播放器：状态条（`.l2`）+ 搜索框保留页内顶部；层级 2/3 的返回钮 + 面包屑保留页内（面包屑是页面内钻取，不进壳层工具栏）。

---

## 4. 列表 / 网格双视图（FilesView · 部分新增）

### 4.1 切换控件与持久化

- 位置：工具栏右侧动作区（上传、新建文件夹之后、刷新之前），**分段控件**样式对齐 01 规范 §4.9（`--fill-2` 轨道、`--surface` 选中滑块、220ms transform 过渡）。两段各含 16px 图标（列表：三横线；网格：田字格），`aria-label="列表视图"` / `"网格视图"`。
- 语义：`role="group"` + 两个 `button` + `aria-pressed`（视图切换不是页面导航，不用 tablist，避免与域切换 tablist 混淆）。
- 持久化：`localStorage['ty.files.view']`，取值 `'list' | 'grid'`，**默认 `'list'`**。读写时机：切换即写；初始读，非法值回退 `'list'`。**新增**。
- 切换行为：仅重排展示层，**不触发 reload**；选中 id 保持；滚动位置重置为 0（两种布局行数不对位）。

### 4.2 列表模式（对齐 01 规范 §4.3）

- 行高 **40px**（coarse 48px，现状 42/48 → 统一 40/48）；无斑马纹；列 grid：`22px 图标 | minmax(0,1fr) 名称 | 92px 大小 | 148px 修改时间`（≤768 隐藏时间列，现状保留）。
- 悬停 `--fill-1`；选中 `--fill-selected`；选中+悬停 `--accent-soft-2`；`:focus-visible` 内嵌 `--focus-ring` 语义（用 `box-shadow: inset` 变体或 outline，Phase 3 统一一种）。
- 文件名 `--fs-3` 500；大小/时间 `--fs-2` `--text-2` tabular-nums；行尾不加操作按钮（操作全在右键/移动端选中条，现状语义）。
- 列头（名称/大小/修改时间）`--fs-1` 500 `--text-3`，下缘 1px `--separator`；**列头不做排序点击**（现状无排序，不发明）。
- 复选框出现时机：v1 **无复选框**（单选模型，见 4.4）。

### 4.3 网格模式（新增）

- 卡片 grid：`repeat(auto-fill, minmax(120px, 1fr))`，gap `--sp-3`；卡内 padding `--sp-3`，`--radius-m`。
- 结构：缩略/图标区（高 72px，居中放置现有 24 viewBox 文件/文件夹图标放大到 40px；**无真实缩略图服务，一律图标占位**，文件夹图标用 `--accent` 描边 + `--accent-soft` 底、文件用 `--text-2`）+ 名称（`--fs-2`，单行截断居中）+ 元信息（大小，`--fs-1` `--text-3`；时间不展示，空间不足）。
- 状态：默认无底无框；悬停 `--fill-1` 底 + `--shadow-1`；选中 `--fill-selected` 底 + `--accent` 1px 内描边（`box-shadow: inset 0 0 0 1px var(--accent)`）；焦点环同列表。
- 目录双击进入、单击选中语义与列表一致；右键菜单在两种模式下都可用（`.row`/`.card` 共用 `data-id` 定位逻辑——Phase 3 将 `t.closest('.row')` 扩展为 `t.closest('[data-entry]')` 之类统一选择器）。
- 骨架：网格骨架卡（图标块 + 两条短线），见 §5.2。

### 4.4 选中语义（两模式统一）

| 操作 | v1（现状保持） | 多选增强（**新增，P2 可裁剪**，默认关闭） |
|---|---|---|
| 单击 | 选中单项；450ms 内同行两次点击=进入目录（现状 `lastPick` 机制，不得破坏） | 同左 |
| 双击 / Enter | 目录进入；文件=选中（文件无打开动作，现状如此） | 同左 |
| Ctrl/Cmd+单击 | 无 | 追加/移除选中 |
| Shift+单击 | 无 | 范围选（以最后锚点行） |
| 空白拖框 | 无（现状无框选） | 框选（虚线选框 `--accent-soft-2` 底 + `--accent` 边） |
| Esc | 清除选中（现状 escFallback） | 清除全部选中 |
| 右键 | 未选中项上=先选中该项再弹菜单（现状）；空白区=目录操作菜单 | 选中多项时右键=多项操作（下载/移动/复制/删除批量文案） |

> **裁决**：v1 只实现左列（单选），右列整块标注 P2。理由：FilesView 的下载/移动/复制/删除 API 调用均为单 entry（`api.deleteFiles(scope, [one])` 等），多选需要改 action 全链路 + 底部批量条，风险大收益低；规范先行，Phase 3 有余量再做。
> 若实现多选：底部出现选中托盘（≤768 现有 `sel-float` 推广到桌面：贴底 `.glass` 条，显示「已选 N 项 · 共 X」+ 下载/移动/删除/取消按钮）。

### 4.5 键盘导航（**新增，P2 可裁剪**）

- ↑↓：焦点在行/卡间移动（`roving tabindex`，容器监听）；←→ 在网格模式左右移动；Home/End 跳首尾。
- 空格：选中/取消当前项（多选态）；Enter：进入目录（现有行为保留）。
- 现状无键盘行间导航，Enter/ContextMenu 键已有。**标注 P2**：若 Phase 3 时间不足可裁剪，但 Enter + Shift+F10 必须保留（现状）。

### 4.6 移动端选中条（≤768，现状保留 + 令牌化）

- `sel-float`：sticky 贴底，`.glass` 材质、`--radius-l`、`--shadow-window`；内容：名称+大小 | MoreMenu | 下载主按钮；入场 150ms fade+4px 升（现状动画保留）。网格模式同样适用（选中任一卡片即出现）。

---

## 5. 状态设计（全站统一）

### 5.1 空态

| 场景 | 文案 | 结构 |
|---|---|---|
| 文件夹无文件（现有） | 「这个文件夹是空的 / 返回上一级，或稍后再来看看」 | 居中：40px 图标容器（`--fill-2` 底 + `--text-3` 图标）+ 标题 `--fs-4` 500 + 副文 `--fs-2` `--text-3` |
| 搜索无结果（插件商店，现有） | 「没有匹配的插件 / 换个关键词试试」 | 左对齐 dashed 卡（现状结构保留，令牌化：dashed 边 `--separator-strong`、底 `--surface-2`） |
| 商店加载失败（现有） | 「无法加载插件商店 / <错误详情>」+ 重试 + 更换商店源 | 同上，图标区用 `--danger-soft` 底 + `--danger`「!」 |
| 音乐库空 / 未启用（现有） | 保留现有文案与「重新扫描 / 去设置」动作 | 同上 |
| **文件页搜索无结果**：现状 FilesView 无搜索框，**不新增**（不发明功能）。 | — | — |

规则：空态一律不占用 loading 位（v-if 互斥）；空态容器不拦截右键空白菜单（现状 `.content` 范围监听，保留）。

### 5.2 加载骨架（shimmer 统一）

- 现状两套骨架（FilesView `pulse` 闪烁、MusicPlayerView `shimmer` 流光）**统一为 shimmer**：
  - 底：`--fill-2`；高光带：`linear-gradient(90deg, var(--fill-2) 25%, var(--fill-1) 37%, var(--fill-2) 63%)`，`background-size: 400% 100%`，1.2s 循环；`prefers-reduced-motion` 降级为静态 `--fill-2` 块（全局规则已有）。
- 规格：
  - **列表骨架行**：40px 行高 × 6，图标块 18px `--radius-s` + 名称条（宽 28–60% 伪随机，现状公式保留）+ 大小/时间条；首次加载显示列头。
  - **网格骨架卡**：与 4.3 同尺寸，图标区大块 + 名称条 + 元信息条，× 8。
  - 容量页骨架（现有 ring + 3 线）保留，颜色换令牌。
  - 商店保持 spinner 文案态（「正在加载插件商店…」，现状）；音乐页保持 skeleton-list（现状）。
- 骨架容器 `role="status"` + `aria-label="正在加载"`（现状 CapacityView 已有，推广到 FilesView）。

### 5.3 错误态

- 文件列表加载失败：页内顶部 `.notice.error`（现状结构）：`--danger-soft` 底、`--danger` 文字（浅色注意 `--danger` 文字对白底对比度已达标 #FF3B30）、图标 16px、`role="alert"`；附「重试」ghost sm 钮（**新增**，现状错误条无重试钮，只能点刷新；补一个等价于 `reload()` 的重试）。
- 静默刷新（softReload）失败：不打扰（现状，保留）。
- 商店「刷新失败但显示上次结果」警告条（现有 store-warn）：令牌化为 `--warn-text` 文字 + `--fill-2` 底。

### 5.4 刷新中态

- 工具栏刷新钮：`loading` 时 disabled（现状）；**新增**刷新图标自身旋转动画（0.7s linear infinite，reduced-motion 静止）——替换「灰掉按钮」的唯一反馈。
- `setHeaderSub('N 项')` 项数副标题在数据回来后更新（现状）。
- 手动 reload 清空列表进骨架（现状 `reload()` 行为保留）；softReload 不清空（现状）。

---

## 6. 浮层体系：对话框 / 菜单 / Toast / 上传托盘

### 6.1 z-index 阶梯（统一重排，Phase 3 按此替换所有 scoped z-index）

| 层 | z | 成员 |
|---|---|---|
| 壳层内常规 | 1–2 | header(2)、侧栏(2)、停靠抽屉(auto) |
| scrim | 3 | 导航/抽屉遮罩 |
| 抽屉/导航覆盖层 | 4 | drawer、off-canvas 侧栏 |
| 页内浮层 | 5 | 吸底播放条 bar-zone、MoreMenu 菜单体 |
| 拖拽上传遮罩 | 20 | drop-overlay（不得盖过弹窗） |
| Toast | **60** | AppToast（**高于弹窗**，修现状 6 的 bug） |
| 右键菜单 | 30 | ctx-menu（高于页内浮层、低于弹窗） |
| 弹窗 | 50 | modal-backdrop（含全部对话框） |
| 上传托盘 | 45 | UploadTray（可与弹窗共存，低于弹窗遮罩以免误点） |

> 说明：现状右键菜单 z9 / 遮罩 z8 低于弹窗 z50，语义上没问题（弹窗打开时不响应右键，现状 `onContextMenu` 已挡）；唯一必须修的是 **Toast z6 < 弹窗 z50**——弹窗内报错走 `dialogError`，但全局 toast（如「已新建文件夹」）在弹窗关闭瞬间触发，会被尚在退场的遮罩遮住。统一按上表执行。

### 6.2 对话框（FilesView 五种 + PluginCenter 两种）

- 视觉：对齐 01 规范 §4.5（`.glass`、`--radius-xl`、`--shadow-window`、420–560px、遮罩 `rgba(0,0,0,.32)`/深 `.5`、入场 220ms fade+4px 上移、退场 150ms）。
- **焦点陷阱**：沿用现有 `trapTab`（首尾循环 + 过滤隐藏元素）；打开时焦点落点——mkdir/rename/商店源 → 输入框（rename 全选，现状）；delete/transfer/uninstall/link → 右上关闭钮（现状）；关闭后焦点还原到触发元素（**新增**：现状关闭后焦点丢失，需记录 `lastTrigger`，模式复用 App.vue 抽屉的 `closeDrawerAndRestore`）。
- **Esc**：统一走 `pushEsc` 栈（现状）；`dialogBusy` 时 Esc 无效（现状 `closeDialog` 已挡，保留——防请求中误关）。
- 破坏性确认（删除/卸载）：主位红填充钮 `--danger` 底白字（现状 `danger-solid`，令牌化 hover `--danger-strong`）。
- 移动/复制目录浏览弹窗：面包屑 + 目录列表（t-row 36px→40px 对齐列表行高）+ 阻断原因提示（`transferBlockedReason` 现状逻辑保留，提示文字 `--danger`）。
- ≤640：弹窗贴底（`align-items: flex-end`、宽 100%，现状保留）。

### 6.3 右键菜单（ctx-menu）与 MoreMenu

- 合并视觉规格为 01 §4.6：`.glass` blur 20px、`--radius-m`、min-width 180px、item 高 30px、`--radius-s`；悬停 **`--accent` 填充白字**（现状是 `--accent-soft` 底 accent 字，改为 macOS 菜单语义——Phase 3 统一两处 ctx-menu 与 MoreMenu 的 item 样式）；危险项 `--danger` 文字、悬停红底白字。
- 交互（现状全部保留）：视口边界修正（右/下 8px 余量）、打开即聚焦首项、↑↓/Home/End 循环、Tab 关闭、外点/滚动/resize/blur 关闭、ContextMenu/Shift+F10 行键盘呼出、空白区目录菜单（上传/新建文件夹/刷新）。
- MoreMenu（≤768 选中条内）：保留向上弹出 + 空间不足向下翻转逻辑（现状 `estimateHeight`）。

### 6.4 Toast（AppToast）

- 位置：fixed 底部居中（bottom 26px）、`role="status"` + `aria-live="polite"`（现状）；z 提升至 60（§6.1）。
- 视觉：`.glass` 小条、`--radius-m`（替代现胶囊 999px，与 01 §4.7 对齐）、`--shadow-2`、`--fs-2`；**新增左侧 8px 语义圆点**（ok/warn/danger 对应 `--ok/--warn/--danger`，info 用 `--accent`）——现状纯文字无图标。
- 动效：入场 150ms fade+4px 升、220ms 退场（现状入场 220ms，统一为 01 表）。

### 6.5 上传托盘（UploadTray）

- 右下 fixed 浮层：宽 320px、`.glass`、`--radius-xl`、`--shadow-window`、z 45；标题行（图标语义色 + 「上传」+ 汇总文案 + 展开/收起 chevron）。
- 每项：文件名 `--fs-2` 截断 + 取消/重试/移除 mini 钮 + `.meter` 6px（成功 `--accent`、失败 `--danger`、告警 `--warn`——现状 barTone 保留）+ 状态行；同名冲突提示（现状 resultName warn 文案）。
- 行为（现状保留）：新任务自动展开、失败自动展开、全部成功 4.2s 后自动清除、跨页面持续可见。
- aria：容器 `role="region" aria-label="上传队列"`、每项进度 `role="progressbar"` + valuenow（现状已有）；托盘本身**不做焦点陷阱**（非模态）。
- ⚠ 视觉红线修正：现拖拽遮罩/托盘/Toast 中的硬编码蓝 rgba(11,99,246,*) 一律换 `--accent` 系令牌。

---

## 7. 响应式细则

### 7.1 断点体系（统一定义，Phase 3 全站对齐）

| 断点 | 侧栏 | 抽屉 | 工具栏 | 文件列表 |
|---|---|---|---|---|
| ≥1280 | 内联（展开 216 / 折叠 64） | 停靠 360px | 全量 | 全部列 |
| 1024–1279 | 内联 | 覆盖层 + scrim | 全量 | 全部列 |
| 768–1023 | **off-canvas + 汉堡钮** | 覆盖层 | 动作钮去文字只留图标 | 隐藏时间列（≤768 才藏，本档保留） |
| <768 | off-canvas | 宽 100%（≤640） | 面包屑独占一行时域切换换行；动作只留上传/刷新图标钮 | 隐藏时间列、行高 48、底部选中条 |
| <640 | off-canvas（82vw） | 同上 | 标题副文隐藏（现状） | 域切换整行、上传/新建文件夹纯图标 |

- 消歧：现有 CSS 有 768/720/640 三档 + JS 1024/1280 两档。**裁决**：JS 断点不动（`isNarrow<1024`、`isWide≥1280`）；CSS 档收敛为 **768 / 640** 两档（720 档并入 768；PluginCenterView/MusicPlayerView 的 720 单列规则改 768）。

### 7.2 逐视图 ≤768 差异

- **FilesView**：域切换换到独立一行（现状 ≤640 wrap 逻辑提前到 768）；工具栏动作区精简（§3.2 溢出策略）；列表 48px 行高、隐藏时间列；`sel-float` 选中条；网格模式单列变两列起步（`minmax(96px,1fr)`）。
- **MusicPlayerView**：专辑两列→单列（现状 720 → 改 768）；吸底条：总时长隐藏、封面 36px（现状保留）；`pointer:coarse` 时 seek 高 44px。
- **PluginCenterView**：商店两列→单列（改 768）；已安装行描述两行截断（现状 ≤640，保留）；搜索框整行。
- **CapacityView / SettingsView**：单列自适应即可，分域卡 ≥2 列 grid，<768 单列。
- **LoginView**：品牌侧 `pitch` <900 隐藏（现状已有对应规则，核对保留）。

### 7.3 pointer: coarse

- 全部 icon-btn 44px、sm 按钮 36px（global.css 已全局，无需逐组件重复）；文件行 48px、菜单项 44px、seg 控件高 36px、弹窗按钮 44px（各组件现状已有，收敛为不与 global.css 冲突的写法）。
- 触屏**禁用 hover 依赖**：选中条（sel-float）已保证触屏可操作所有文件动作；右键菜单在触屏上不可唤出是已知限制，靠选中条 + MoreMenu 覆盖（现状语义，保留）。
- 音乐页 seek：`touch-action: none`（现状，保留防止滚动冲突）。

---

## 8. 无障碍清单

### 8.1 焦点顺序与还原

- 页面 Tab 序：侧栏 → 工具栏（汉堡 → 面包屑 → 域切换 → 动作区 → 抽屉钮）→ 页内容器 →（页尾）。
- 弹窗打开：焦点入弹窗 + `trapTab` 循环；关闭还原到触发元素（§6.2，**新增还原**）。
- 抽屉/导航覆盖层关闭还原焦点（现状 `closeDrawerAndRestore`/`closeMobileNav(true)` 保留）。
- 右键菜单：打开聚焦首项、Esc/Tab 关闭后焦点回行（现状关闭后焦点丢，**新增**：`closeContextMenu` 记录触发行并还原）。
- 视图切换（侧栏点击）：焦点移至视图容器或保持侧栏（建议：`navigate()` 后 `nextTick` 将焦点移至 `.page-body` 根（`tabindex="-1"`），读屏用户获得上下文——**新增，P1**）。

### 8.2 ARIA 义务表

| 区域 | 要求 |
|---|---|
| 侧栏 `<nav aria-label="主导航">` | 保留；每项 `aria-current="page"`；分组标题用 `<h2>` 或 `role="heading"`（新增分组后补） |
| 工具栏 | `<header>` 保留；面包屑 `<nav aria-label="当前位置">`（现状保留）；域切换 `role="tablist"` + roving tabindex（现状保留） |
| 视图切换分段 | `role="group"` + `aria-pressed`（新增） |
| 列表 | `role="list"/"listitem"` 保留；网格模式同样用 list/listitem（卡片不是链接，不用 grid 角色，降低复杂度） |
| 行/卡焦点 | `tabindex=0`、`:focus-visible` 可见环；Enter/Shift+F10 保留 |
| tab 组件（插件中心/登录） | roving tabindex + `aria-selected` + `aria-controls`（现状保留） |
| 进度条 | `.meter`/ring/seek：`role="progressbar"/"slider"` + valuemin/max/now/text（现状保留；seek 已有 aria-valuetext） |
| 菜单 | `role="menu"/"menuitem"/"separator"`（现状保留） |
| Toast | `role="status" aria-live="polite"`（现状保留） |
| 骨架 | `role="status"` + aria-label（推广） |
| 上传托盘 | `role="region"` + progressbar（现状保留） |

### 8.3 prefers-reduced-motion

- 全局 `* { animation/transition: 0.01ms }` 已在 global.css 兜底；各组件仍需把**依赖初始帧**的动画补静态值（现状 MusicPlayerView `eq → scaleY(0.7)` 模式推广）：shimmer 静态 `--fill-2`、刷新旋转静止、拖拽遮罩/弹窗/菜单瞬时。
- 侧栏折叠 width 过渡、分段滑块 transform 在 reduce 下瞬时完成（全局兜底已覆盖，无需逐个写）。

### 8.4 对比度红线（引用 01 §6）

- 语义色做文字时浅色用 `--ok-text/--warn-text/--danger-strong` 变体；`--text-2` 以下不用于 <12px 关键信息。
- 选中态只用 `--fill-selected` + `--accent`，不用灰底粗体（红线）。

---

## 9. 实施工作量地图（Phase 3）

### 9.1 文件清单与改动要点（建议顺序 = 依赖序）

| 序 | 文件 | 改动要点 | 风险 |
|---|---|---|---|
| 1 | `styles/global.css` | 微调：新增 `.seg` 分段控件公共类（轨道/滑块）、`.skeleton` shimmer 公共类、可能新增 `--toolbar-h` 常量说明；不动既有令牌值 | 低 |
| 2 | `store/shell.js` | 新增 toolbar 注册（`setToolbar/clearToolbar`，含面包屑与动作）+ 视图切换焦点管理钩子 | 低 |
| 3 | `App.vue` | header 重构（52px 逐视图解剖 §3.2：渲染面包屑/标题/动作区）；z-index 阶梯统一；`showPill` 改折叠态显示；视图切换焦点下传；`auth` 下传侧栏；Esc 栈与互斥逻辑**保持现状不重构** | 中（header 是所有视图的宿主） |
| 4 | `components/AppSidebar.vue` | 重写为 216px Finder 侧栏：分组结构、导航项令牌化（--fill-selected 选中）、折叠持久化 `ty.sidebar.collapsed`、底部容量摘要+账户行、off-canvas 保留、品牌去蓝渐变 | 中 |
| 5 | `views/FilesView.vue`（1722 行，最大头） | ① 移除 `.file-bar`（上移工具栏，经 shell 注册）② 双视图：`ty.files.view` 读取 + 列表/网格分支模板 + `data-id` 选择器统一 ③ 网格卡片模板 + 骨架 ④ savedScrollTop 模块级恢复 ⑤ 骨架/空态/错误条令牌化 + 重试钮 ⑥ sel-float/右键/弹窗令牌化 ⑦ 保留全部现状逻辑（见 9.2 回归点） | **高** |
| 6 | `components/MoreMenu.vue` + FilesView 内 ctx-menu | 样式合并为 01 §4.6（accent 填充白字悬停）；z 30；关闭还原焦点 | 低 |
| 7 | `components/AppToast.vue` | z 60、语义圆点、入场 150ms | 低 |
| 8 | `components/UploadTray.vue` | 令牌化 + z 45 | 低 |
| 9 | `views/PluginCenterView.vue` | tab→分段控件视觉；store 骨架/空/错态令牌化；720→768 断点；savedScrollTop 保留；弹窗令牌化 | 低-中 |
| 10 | `components/MusicPlayerView.vue` | 吸底条满宽贴边行为（见 9.3）+ 断点 720→768 + eq/shimmer reduce 静态帧 | 中 |
| 11 | `components/CapacityView.vue` + CapacityPanel/Card/Ring/Pill/Settings | 令牌化（ring 颜色分级、meter 语义）；工具栏刷新钮旋转反馈；Pill 收进工具栏逻辑与 #4 联动 | 低 |
| 12 | `views/SettingsView.vue` | 分组行令牌化（`.rows` → `.l2` 语义）、账户区微调 | 低 |
| 13 | `views/LoginView.vue` | 令牌化 + 品牌侧断点核对；不改登录流程 | 低 |
| 14 | `plugins/builtin/*.js`、`plugins/registry.js` | 无接口改动；仅当 shell 注册机制变化时核对 ctx 调用 | 低 |

### 9.2 FilesView 改版回归点清单（Phase 3 验收必查）

1. **请求序号**：`listSeq/linkSeq/browseSeq` 防旧响应覆盖——双视图切换不得引入新的异步路径。
2. **双击判定**：`lastPick`(450ms) + `lastOpen`(600ms) 去重；网格模式必须复用同一套（点击判定按 `data-id`，不按 `.row`）。
3. **Esc 栈**：右键菜单 → 弹窗 → 拖拽 dragIgnore → 清除选中，顺序不乱；`dialogBusy` 挡 Esc。
4. **拖拽上传**：`dragDepth` 计数、`dragIgnore`（Esc 取消）、弹窗打开时禁止、文件夹拖入 toast 提示、上传完成 softReload 只在当前目录。
5. **直链弹窗**：`linkSeq` 作废、复制 1.6s 回退、关闭清态。
6. **选中条（≤768）** 与右键菜单动作集一致（menuActions = 内置 + 插件 fileActions，删除置底标红）。
7. **域切换/进入目录**：clearSelection + reload + setHeaderSub 联动。
8. **插件 fileActions `when(entry)`** 过滤在两种视图模式都生效。

### 9.3 满宽布局专项风险

- **MusicPlayerView 吸底条**：`.bar-zone` sticky bottom 0 于 `.page-body` 滚动容器内。满宽（padding 28px）下裁决：条宽 = 内容宽减去左右 `--sp-3` 边距（负 margin 拉伸到 padding 内缘），**保留 14px 全圆角 + bottom 8px 悬浮**，不改成全贴边直角（贴边直角会与壳层圆角冲突）；queue-pop 面板同宽锚定其上。`.music-page` 的 `padding-bottom: 88px` 保留防遮挡。
- **1400px 下网格卡**：`auto-fill minmax(120px,1fr)` 在 1344px 内容宽约 9 列，视觉可接受；上限不加 max-width 限制。
- **停靠抽屉 360px + 216px 侧栏**：1280 屏内容区剩 688px，列表 148px 时间列仍在（40px 行高可容纳）；若 Phase 3 实测过挤，降级方案=停靠抽屉宽度降 320px。
- **面包屑 + 域切换 + 四个动作钮同排（1024–1279）**：域切换约 150px + 动作区约 240px，面包屑剩 ~350px，省略号折叠算法（>3 级）足够；若不够，先隐藏「新建文件夹」文字（≤1023 已去文字）。

### 9.4 localStorage 键位表（新增，统一 `ty.` 前缀）

| 键 | 值 | 默认 |
|---|---|---|
| `ty.files.view` | `'list' \| 'grid'` | `'list'` |
| `ty.sidebar.collapsed` | `'1' \| '0'` | `'0'`（展开） |

（现有插件启停等存储键不动。）

---

## 附：明确不做清单（防范围蔓延）

- 不新增文件搜索框（FilesView 现状无，不发明）。
- 不实现真实缩略图（网格卡用图标占位）。
- 不做多选/框选 v1（P2，§4.4 右列），不做排序。
- 不改插件注册 API 形状（registerNav/registerView/… 签名不动）。
- 不改 hash 路由机制与 Esc 栈架构（只加注册项，不重构）。
- 不引入任何新依赖、不改 `global.css` 既有令牌取值（只可新增公共类）。
