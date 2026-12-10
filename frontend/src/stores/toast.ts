import { defineStore } from 'pinia'

export interface Toast {
  id: number
  kind: 'info' | 'success' | 'error'
  text: string
}

let next = 1

export const useToasts = defineStore('toasts', {
  state: () => ({ items: [] as Toast[] }),
  actions: {
    push(text: string, kind: Toast['kind'] = 'info') {
      const id = next++
      this.items.push({ id, kind, text })
      setTimeout(() => this.dismiss(id), kind === 'error' ? 7000 : 4000)
    },
    error(e: unknown) {
      this.push(e instanceof Error ? e.message : String(e), 'error')
    },
    dismiss(id: number) {
      this.items = this.items.filter((t) => t.id !== id)
    },
  },
})
