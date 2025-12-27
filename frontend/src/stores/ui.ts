import { defineStore } from 'pinia'
import { ref } from 'vue'

export interface Toast {
  id: string
  message: string
  type: 'success' | 'error' | 'info'
}

export const useUiStore = defineStore('ui', () => {
  const toasts = ref<Toast[]>([])
  const sidebarOpen = ref(false)

  function showToast(message: string, type: Toast['type'] = 'info') {
    const id = Math.random().toString(36).substring(7)
    toasts.value.push({ id, message, type })

    setTimeout(() => {
      removeToast(id)
    }, 5000)
  }

  function removeToast(id: string) {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }

  function toggleSidebar() {
    sidebarOpen.value = !sidebarOpen.value
  }

  return {
    toasts,
    sidebarOpen,
    showToast,
    removeToast,
    toggleSidebar,
  }
})
