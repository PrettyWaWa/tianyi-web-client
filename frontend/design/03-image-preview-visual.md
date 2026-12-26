# 03 视觉规范 · 图片预览插件（Quick Look 式灯箱，Phase 1）

> 配套文件：`frontend/src/styles/global.css`（令牌唯一来源）、`frontend/design/01-visual-spec.md`（总规范）。
> 本文档面向 Phase 2（交互）与 Phase 3（插件实现，原生 DOM + `ctx.injectStyle`，无 Vue scoped style），所有数值可直接落地。
> 硬编码红线不变：除「overlay 恒深黑」与「overlay 上恒白 UI」两类明确豁免外，一切颜色/尺寸/时长引用令牌变量。

---

## 1. 设计原则（灯箱语境下的 4 条）

1. **舞台让位给图片。** Quick Look 惯例：overlay 恒深、图片本体零装饰（无圆角、无阴影、无边框），一切 chrome（顶栏、导航钮）悬浮且低存在感，hover 才显形。
2. **灯箱是「主题外空间」，错误态是「主题内空间」。** 遮罩层与白色 UI 恒定（与深浅主题无关）；但错误卡片、重试按钮、焦点环等**载体型组件**必须走令牌变量随主题切换——因为它们是面板，不是遮罩。
3. **动效只做透明度。** 灯箱全场景禁用位移弹跳与 scale；入场/退场/切图一律 fade，时长沿用 `--dur-1/--dur-2`。
4. **命中区服从全局触摸规则。** `pointer: coarse` 下所有可点目标 ≥ 44px，与 global.css 已有规则一致。

---

## 2. 层级（z-index）

| 层 | z-index | 说明 |
|---|---|---|
| 应用弹窗 / 右键菜单 / 上传托盘 | 50 | 现有规范层 |
| Toast | 60 | 现有规范层 |
| **图片预览灯箱** | **70** | 本插件层 |

**给 70 的理由**：灯箱是全屏模态接管（modal takeover），语义上高于一切应用内 chrome——打开后右键菜单（50）必须被完全遮住，否则出现「菜单悬浮在黑幕上」的错层。放 70 而非 55，是在 50/60 之间留出插值空间，未来若出现「灯箱内的子面板」（如信息抽屉）可用 65。**已知副作用**：Toast（60）会被灯箱遮住——这是正确行为（模态期间的 toast 延迟展示），Phase 2 交互规范应写明「灯箱打开期间 toast 挂起，关闭后补发」。

实现注意：z-index 70 必须写在插件自己的类上（如 `.ipv-overlay`），依赖全局无其他 70+ 层级；不要修改 global.css。

---

## 3. 容器与背景

| 属性 | 值 | 说明 |
|---|---|---|
| 铺满 | `position: fixed; inset: 0; width: 100vw; height: 100vh` | 全屏接管 |
| 背景色 | `rgba(0, 0, 0, 0.9)` | **恒深黑，豁免于主题**（理由见下） |
| 圆角 | `0` | 全屏贴边，无壳层概念（`--radius-2xl` 不适用） |
| 滚动/溢出 | `overflow: hidden` | 图片由舞台 contain，容器不滚动 |
| backdrop-filter | **禁用** | 深黑遮罩下 blur 无感知收益，徒增 GPU 开销（红线：禁止 blur 嵌套） |
| z-index | 70 | 见 §2 |

**为什么恒深黑（唯一硬编码色豁免）**：Quick Look / Photos / macOS 预览的共性是「图片在暗房中观看」——深底让图片自身的明度成为唯一光源，避免浅色主题下白底图片与浅灰遮罩糊成一片。90% 黑保留了 10% 透出，暗示「这是浮层不是新页面」。若跟随主题（浅色用亮遮罩）会破坏图片对比度判断，故本层不接令牌。相邻数值参考：对话框遮罩是 `rgba(0,0,0,.32)/.5`（01 规范 §4.5），灯箱显著更深是刻意的层级差异。

**入场**：`opacity 0→1`，`transition: opacity var(--dur-2) var(--ease)`（220ms）。**无 translateY、无 scale**——全屏层做位移会出现边缘露底，Quick Look 式淡入即达标。
**退场**：`opacity 1→0`，`var(--dur-1) var(--ease)`（150ms），动画结束后 `display: none` / 移除 DOM。
**ESC / 点击空白处关闭**由 Phase 2 定义（视觉上点击遮罩非按钮区域均视为空白）。

---

## 4. 图片舞台

### 4.1 正常态

| 属性 | 值 |
|---|---|
| 布局 | 舞台容器 `display: flex; align-items: center; justify-content: center; width: 100%; height: 100%` |
| 图片约束 | `max-width: 90vw; max-height: 86vh; object-fit: contain` |
| 图片本体 | **无圆角、无阴影、无边框**（Quick Look 贴合感；不要套 `--radius-*` 或 `--shadow-*`） |
| 顶部余量 | 舞台 padding-top 预留 56px（`--sp-10` 40px + 顶栏高度余量），避免大图顶进顶栏之下被文字压住 |

`max 90vw × 86vh` 的理由：左右各留 ≥5vw 给悬浮导航钮的呼吸空间，顶部留 14vh 给顶栏（悬浮无实心底，图片需自然避开视觉重叠区）。

### 4.2 加载中

- 居中 spinner：28px 圆环，`border: 3px solid rgba(255, 255, 255, 0.15)`（轨道）+ `border-top-color: rgba(255, 255, 255, 0.6)`（旋转弧），`border-radius: 50%`，`animation: spin 0.8s linear infinite`。
- **颜色豁免说明**：spinner 位于恒深遮罩上，主题令牌（浅色 `--text-2` 为深灰）在黑底上不可见，故与 overlay 同批豁免用白色 rgba。**禁用 `--accent`**——蓝色 spinner 违反「唯一强调色承载动作」原则，加载不是动作。
- 图片加载完成（`img.onload`）后 spinner 移除；切换图片时 spinner 重新出现（配合 §8 切图动效）。

### 4.3 失败态（错误卡片）——**此组件回到主题令牌内**

| 属性 | 值 |
|---|---|
| 载体 | `background: var(--surface)`；圆角 `var(--radius-xl)`（16px，与弹窗同级）；阴影 `var(--shadow-window)`；宽 320px；内边距 `var(--sp-6)` 24px |
| 图标位 | 40px 圆形 `var(--fill-2)` 底 + 20px `svg.icon`，颜色 `var(--text-3)`（可用 refresh 图标静态置灰，或简单图片轮廓 glyph） |
| 主文案 | 「图片加载失败」`--fs-4`（15px）`--fw-semibold` `var(--text-1)`，居中 |
| 次文案 | 「直链可能已过期，请重试或稍后再看」`--fs-3`（13px）400 `var(--text-2)`，居中，行高 1.45 |
| 重试钮 | `button.primary` 既有形态（`--accent` 底白字，hover `--accent-strong`），高 32px，`--fs-2`，文案「重试」；按钮区居中，距次文案 `--sp-4` |
| 焦点 | 重试钮自动获得 `--focus-ring`（`focus-visible` 语义，global.css 已定义） |

**为什么卡片不豁免**：卡片是「面板」语义（同弹窗），用户需要在熟悉的主题材质里完成「重试」这个动作决策；`--accent`/`--focus-ring`/`--surface` 随主题切换可保证深色模式下不出现刺眼白卡。**禁止**把卡片做成深黑玻璃（会与遮罩融为一体）。

---

## 5. 顶栏（悬浮，非实心条）

不做实心条、不做玻璃条——Quick Look 的顶栏是「浮在图上的文字」，依靠遮罩对比度保证可读，避免遮挡图片上缘。

| 属性 | 值 |
|---|---|
| 定位 | `position: absolute; top: 0; left: 0; right: 0; height: 56px; padding: 0 var(--sp-5) 0 var(--sp-5)`，flex 两端对齐，pointer-events 仅在子元素上（容器 `pointer-events: none`，子元素 `auto`，避免顶栏整条挡住图片点击关闭） |
| 左侧：文件名 | `--fs-2`（12px）`--fw-medium`，颜色 `rgba(255, 255, 255, 0.78)`，单行截断（`text-overflow: ellipsis`），max-width 60vw |
| 左侧：计数 | 「3 / 12」`--fs-2` 400，颜色 `rgba(255, 255, 255, 0.55)`，与文件名间距 `var(--sp-2)`；单图时隐藏计数 |
| 右侧：关闭钮 | 32px `icon-btn` ghost 形态：`background: transparent`，图标与描边白色；`border: 1px solid rgba(255, 255, 255, 0.25)`（白描边 ghost），`border-radius: 50%`（圆形）；hover：`background: rgba(255, 255, 255, 0.12)`；active：`rgba(255, 255, 255, 0.2)` |
| 显形策略 | 顶栏子元素默认 `opacity: 0.85`；元素自身 `:hover` 时 `opacity: 1`（220ms `--dur-2 var(--ease)`）。不做「鼠标移到顶部才浮现」的整条显隐（Phase 2 若要可再加，视觉默认常驻但弱化） |

**白色豁免说明**：顶栏文字/描边位于恒深遮罩上，同 spinner 逻辑，主题令牌不可用，故用白色 rgba（0.78/0.55/0.25/0.12）。0.78 是白色对黑底的「`--text-2` 等效值」（对比度 ≈ 9:1，满足 ≥4.5:1）；0.55 对应「`--text-3` 等效」（≈ 5.5:1，仅用于非关键计数）。

---

## 6. 导航钮（上一张 / 下一张）

| 属性 | 值 |
|---|---|
| 形态 | 44px 圆形 icon-btn，垂直居中悬浮于舞台两侧：`position: absolute; top: 50%; transform: translateY(-50%)`；左钮 `left: var(--sp-5)`（20px），右钮 `right: var(--sp-5)` |
| 默认 | `background: rgba(255, 255, 255, 0.1)`；图标白色 0.9 |
| hover | `background: rgba(255, 255, 255, 0.2)`（150ms `--dur-1 var(--ease)`） |
| active | `background: rgba(255, 255, 255, 0.3)` |
| 禁用（首/末张） | 整钮 `opacity: 0.25` + `cursor: default`，**不隐藏**（保持布局稳定，Quick Look 行为） |
| 单图 | **整对隐藏**（`display: none`）——单图时无切换语义，留白更干净（与禁用态区分：单图隐藏、多图越界禁用） |
| 显形策略 | 与顶栏一致：默认 `opacity: 0.85`，hover 1 |
| 触摸 | `pointer: coarse` 下保持 44px（已是 44，无需放大），与 global.css 规则一致 |

白色 rgba 同 §5 豁免理由。**禁用 accent 蓝做导航钮**——灯箱内蓝色只出现在错误卡重试钮一处。

---

## 7. 图标（24 viewBox，stroke 1.7 线性语言）

沿用全局 `svg.icon` 基类（`fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap/linejoin: round`）。灯箱内渲染尺寸：关闭钮 16px、导航钮 20px、错误卡 20px。

可直接使用的 path d（实现时复制）：

```html
<!-- chevron-left：上一张 -->
<svg class="icon" viewBox="0 0 24 24"><path d="M15 6l-6 6 6 6"/></svg>

<!-- chevron-right：下一张 -->
<svg class="icon" viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></svg>

<!-- close：关闭 -->
<svg class="icon" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>

<!-- refresh：重试（错误卡 + 加载失败场景） -->
<svg class="icon" viewBox="0 0 24 24">
  <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
  <path d="M21 3v5h-5"/>
</svg>
```

规则：不引入 1.5/2 描边混搭、不引入多色、不小于 14px 渲染（01 规范 §7 全部适用）。

---

## 8. 动效（统一无弹性）

| 场景 | 时长 | 变化 | 实现 |
|---|---|---|---|
| overlay 入场 | `var(--dur-2)` 220ms | opacity 0→1 | 纯 fade，无位移无缩放 |
| overlay 退场 | `var(--dur-1)` 150ms | opacity 1→0 | 结束后移除节点 |
| **切图** | 共 150ms | 单元素 opacity 交叉 | **裁决见下** |
| 顶栏/导航钮显形 | `var(--dur-2)` 220ms | opacity .85→1 | 元素自身 hover |
| chrome 底色过渡 | `var(--dur-1)` 150ms | background | 导航钮/关闭钮 hover |

**切图方案裁决：单元素 opacity 方案**（不做双图叠加交叉淡化）。

- 实现：单 `<img>`，切图时 `opacity: 1→0`（75ms，`--ease`）→ 换 `src`（此时显示 spinner）→ `onload` 后 `opacity: 0→1`（75ms）。总感知时长 ≈ 150ms，落在规范 150–220ms 区间。
- 裁决理由：① DOM 只有一个 img，`ctx.injectStyle` 的插件形态下状态管理最简；② 双图叠加需要预加载与两层栈管理，内存峰值翻倍，对大图不友好；③ 单元素方案天然带回「加载中 spinner」位，与 §4.2 无缝衔接。**放弃双图交叉淡化**——它的收益（无黑帧间隙）在 75ms 半程中肉眼几乎不可辨，成本却翻倍。
- reduced-motion：`global.css` 已全局降级（所有 transition 0.01ms），灯箱无需额外规则；实现时确保没有依赖 JS 逐帧的动画即可。spinner 的 `animation: spin` 同样被全局规则压为瞬时（静止圆环可接受）。

---

## 9. 触摸适配（pointer: coarse）

| 元素 | 桌面 | coarse |
|---|---|---|
| 导航钮 | 44px | **44px 保持**（已达标，不放大） |
| 关闭钮 | 32px | **44px**（global.css `button.icon-btn` coarse 规则自动生效，插件需复用 `icon-btn` 类名或镜像该规则） |
| 顶栏文件名/计数（若做成可点，如点计数呼出缩略条） | — | 命中区（padding 扩展后）≥ 44px；不可点则无需命中区 |
| 错误卡重试钮 | 32px 高 | ≥ 36px 高（对应 `button.sm` coarse 规则） |

实现提示：顶栏容器 `pointer-events: none` + 子元素 `auto` 的写法在触屏上同样成立；触摸下「hover 显形」退化为常驻 0.85（可接受，Quick Look 移动端同此）。

---

## 10. 深色模式适配说明（哪些恒定、哪些跟随）

| 部分 | 深浅主题行为 | 理由 |
|---|---|---|
| overlay 背景 `rgba(0,0,0,.9)` | **恒定** | 暗房观看是 Quick Look 语义，见 §3 |
| 顶栏文字/导航钮/spinner 白色系 | **恒定** | 均位于恒深遮罩上，主题令牌失效（白色对黑底对比度已核算，见 §5） |
| 错误卡（`--surface`/`--text-*`/`--radius-xl`/`--shadow-window`） | **跟随主题** | 面板语义，深色下禁止出现白卡刺眼 |
| 重试钮（`--accent`/`--accent-strong`/`--focus-ring`） | **跟随主题** | 动作与焦点必须走令牌；深色 `--accent-strong` 悬停提亮语义通用，无需分支 |
| 错误卡图标底 `--fill-2` | **跟随主题** | 卡片内一切填充走令牌 |

实现注意：插件通过 `ctx.injectStyle` 注入的 CSS 处于全局作用域，`var(--*)` 自动随 `prefers-color-scheme` 切换，**无需在插件内写任何 dark 媒体查询**——这是「豁免色只出现在 overlay 一层」设计带来的直接收益。

---

## 11. 明确避免清单（灯箱红线）

- ❌ overlay 跟随主题变亮/变灰；❌ 使用 `--glass-bg` / backdrop-filter 做灯箱底或顶栏。
- ❌ 图片本体加圆角、阴影、白描边（Quick Look 贴合感破坏）。
- ❌ 入场 scale/弹跳/位移；❌ 双图叠加交叉淡化（已裁决为单元素方案）。
- ❌ 灯箱内出现第二处蓝色（accent 仅限错误卡重试钮）；❌ accent 色 spinner。
- ❌ 硬编码色值用于错误卡/重试钮/焦点（必须令牌）；❌ z-index 越过 70 或改 global.css。
- ❌ 顶栏做实心条/玻璃条遮挡图片上缘。
