// 商店插件示例：在文件 / 文件夹右键菜单的插件分组中增加「复制文件名」
export function activate(ctx) {
  return ctx.registerFileAction({
    id: 'copy-name',
    label: '复制文件名',
    when: () => true,
    run: async ({ entry, toast }) => {
      try {
        await navigator.clipboard.writeText(entry.name)
        toast('已复制文件名', 'ok')
      } catch {
        toast('复制失败，请检查浏览器剪贴板权限', 'danger')
      }
    }
  })
}
