# 天翼云盘网页客户端 · 插件商店

商店直接托管在 GitHub 仓库的 `plugin-store/` 目录，客户端「插件中心 → 插件商店」会依次从下面两个地址读取索引：

- jsDelivr 镜像（国内推荐）：`https://cdn.jsdelivr.net/gh/PrettyWaWa/tianyi-web-client@main/plugin-store/store.json`
- GitHub Raw：`https://raw.githubusercontent.com/PrettyWaWa/tianyi-web-client/main/plugin-store/store.json`

> 仓库需为**公开**且索引已推送到 `main` 分支；如果商店放在别的仓库，可在插件中心「商店源」里填写新的 `store.json` 地址。

## 目录结构

```
plugin-store/
├─ store.json                     # 商店索引（客户端只读这一个文件）
├─ validate.mjs                   # 索引与入口文件校验脚本（CI 也会运行）
└─ plugins/
   ├─ copy-name/plugin.js         # 示例：右键「复制文件名」
   └─ quick-note/plugin.js        # 示例：侧栏「便签」视图
```

## store.json 格式

```json
{
  "schema": 1,
  "name": "商店名称",
  "updated": "2026-12-21",
  "plugins": [
    {
      "id": "copy-name",
      "name": "复制文件名",
      "version": "1.0.0",
      "description": "一句话说明（≤ 300 字）",
      "author": "作者（≤ 60 字）",
      "homepage": "https://github.com/…",
      "tags": ["文件", "效率"],
      "icon": ["M9 9h10v10H9z", "M5 15V5h10"],
      "entry": "plugins/copy-name/plugin.js",
      "sha256": "插件文件的 SHA-256（可选，填写后安装时强制校验）"
    }
  ]
}
```

约束（客户端与 `validate.mjs` 都会校验）：

- `id`：2–40 位小写字母、数字或连字符，且以字母开头；不能与内置插件（`capacity`）重名。
- `version`：语义化版本 `主.次.修订`（如 `1.0.0`）；客户端按版本号判断是否有更新。
- `entry`：必须是本目录内的相对路径，不能是绝对地址、不能包含 `..`。
- `icon`：最多 8 条 SVG path 的 `d` 字符串（viewBox 24×24，描边渲染）。
- `sha256`：可选但推荐，修改插件脚本后记得同步更新。

修改后运行校验：

```bash
node plugin-store/validate.mjs
```

## 插件脚本契约

入口是一个 ES Module，必须导出 `activate(ctx)`：

```js
export function activate(ctx) {
  // 在这里通过 ctx.register* 提交贡献；返回的函数会在停用 / 卸载时调用
  const off = ctx.registerFileAction({
    id: 'copy-name',
    label: '复制文件名',
    when: (entry) => true,
    run: async ({ entry, toast }) => { /* … */ }
  })
  return () => off()
}
```

远程插件无法裸导入 `'vue'`，需要组件时使用 `ctx.vue`（`h`、`ref`、`computed`、`watch`、`onMounted`、`onBeforeUnmount`、`nextTick`、`defineComponent`、`Fragment` 等）；视图根节点请带 `page-body` 类以复用页面内边距与滚动。插件需要自行把入口打包成**单文件**（不能有相对 import）。

### ctx 能力

| 能力 | 说明 |
| --- | --- |
| `ctx.registerNav({ key, label, icon, order })` | 侧栏扩展导航项 |
| `ctx.registerView({ key, title, component })` | 插件视图（`key` 与导航项一致，路由为 `#<key>`） |
| `ctx.registerDrawerPanel({ id, title, component })` | 右侧抽屉面板 |
| `ctx.registerFileAction({ id, label, when, run })` | 文件右键菜单插件操作，`run({ entry, toast, openDrawer, closeDrawer })` |
| `ctx.registerHeaderAction({ id, label, icon, run })` | 顶栏操作按钮 |
| `ctx.registerSettingsSection({ id, title, component })` | 设置页分组 |
| `ctx.openDrawer(id)` / `ctx.closeDrawer()` | 打开 / 关闭抽屉 |
| `ctx.toast(message, level)` | 轻提示，`level` 为 `info` / `ok` / `warn` / `danger` |
| `ctx.api` | 后端 API 客户端（`listFiles`、`downloadUrl`、`upload…` 等） |
| `ctx.vue` | Vue 运行时（见上） |
| `ctx.storage.get/set/remove/clear` | 插件命名空间存储（`ty.plugin.data.<id>.*`，卸载时自动清除） |
| `ctx.injectStyle(css)` | 注入样式，停用 / 卸载时自动移除 |
| `ctx.onDispose(fn)` | 追加停用 / 卸载时的清理函数 |

## 本地开发与测试

```bash
# 在仓库根目录起一个静态服务，让 store.json 可访问
npx serve plugin-store -l 8091
# 或：python -m http.server 8091 --directory plugin-store

# 启动应用后进入「插件中心 → 插件商店 → 商店源」，填入：
# http://127.0.0.1:8091/store.json
```

## 发布与更新

1. 新增 / 修改 `plugins/<id>/plugin.js`，同步更新 `store.json`（版本号、`sha256`、`updated`）。
2. `node plugin-store/validate.mjs` 校验通过后提交并推送到 GitHub `main` 分支。
3. jsDelivr 会缓存 `@main` 内容，发布后如未立即生效，可访问
   `https://purge.jsdelivr.net/gh/PrettyWaWa/tianyi-web-client@main/plugin-store/store.json` 刷新缓存，
   或在客户端「插件商店」点「刷新」。

## 安全说明

商店插件是运行在应用页面上下文中的 JavaScript，安装即代表信任该插件代码（可访问当前页面的数据与后端 API）。请只安装可信来源的插件；`sha256` 用于防止传输损坏或入口被替换，不构成对插件作者的信任背书。
