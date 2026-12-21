// 商店插件示例：在侧栏增加「便签」视图，内容用 ctx.storage 保存在本机（卸载时自动清除）
// 远程插件无法裸导入 'vue'，组件通过 ctx.vue（h / ref / onMounted 等）编写渲染函数。
export function activate(ctx) {
  const { h, ref, onMounted, onBeforeUnmount } = ctx.vue

  const NoteView = {
    name: 'QuickNoteView',
    setup() {
      const text = ref(String(ctx.storage.get('text', '') || ''))
      let timer = null
      const save = () => {
        clearTimeout(timer)
        timer = null
        ctx.storage.set('text', text.value)
      }
      const onInput = (e) => {
        text.value = e.target.value
        clearTimeout(timer)
        timer = setTimeout(() => {
          timer = null
          ctx.storage.set('text', text.value)
        }, 250)
      }
      const flush = () => save()
      onMounted(() => window.addEventListener('beforeunload', flush))
      onBeforeUnmount(() => {
        window.removeEventListener('beforeunload', flush)
        save()
      })
      return () =>
        h('div', { class: 'page-body quick-note' }, [
          h('p', { class: 'quick-note-sub' }, '便签只保存在本机浏览器；卸载插件会一并清除。'),
          h('textarea', {
            class: 'quick-note-input',
            value: text.value,
            placeholder: '写点什么…（自动保存）',
            'aria-label': '便签内容',
            onInput
          })
        ])
    }
  }

  const offNav = ctx.registerNav({
    key: 'quick-note',
    label: '便签',
    icon: [
      'M6 4.5h12A1.5 1.5 0 0 1 19.5 6v12a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 18V6A1.5 1.5 0 0 1 6 4.5Z',
      'M8 9h8M8 12.5h8M8 16h4.5'
    ],
    order: 20
  })
  const offView = ctx.registerView({ key: 'quick-note', title: '便签', component: NoteView })
  const offStyle = ctx.injectStyle(`
    .quick-note { display: flex; flex-direction: column; gap: 10px; }
    .quick-note-sub { font-size: 12.5px; line-height: 1.55; color: var(--ink-2); }
    .quick-note-input {
      width: 100%; min-height: 260px; resize: vertical; padding: 12px;
      border: 1px solid var(--line-2); border-radius: 12px;
      background: rgba(255, 255, 255, 0.62); color: var(--ink);
      font: inherit; font-size: 13.5px; line-height: 1.6; outline: none;
    }
    .quick-note-input:focus { background: #fff; border-color: rgba(11, 99, 246, 0.55); box-shadow: 0 0 0 3px rgba(11, 99, 246, 0.12); }
  `)

  return () => {
    offNav()
    offView()
    offStyle()
  }
}
