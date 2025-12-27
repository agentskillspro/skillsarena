<script setup lang="ts">
import { useUiStore } from '@/stores/ui'
import { X, CheckCircle, XCircle, Info } from 'lucide-vue-next'

const uiStore = useUiStore()

const icons = {
  success: CheckCircle,
  error: XCircle,
  info: Info,
}

const colors = {
  success: 'bg-green-500',
  error: 'bg-destructive',
  info: 'bg-primary',
}
</script>

<template>
  <div class="fixed bottom-4 right-4 z-50 flex flex-col gap-2">
    <TransitionGroup name="toast">
      <div
        v-for="toast in uiStore.toasts"
        :key="toast.id"
        :class="[
          'flex items-center gap-3 px-4 py-3 rounded-lg shadow-lg text-white min-w-[300px]',
          colors[toast.type],
        ]"
      >
        <component :is="icons[toast.type]" class="h-5 w-5 flex-shrink-0" />
        <span class="flex-1 text-sm">{{ toast.message }}</span>
        <button @click="uiStore.removeToast(toast.id)" class="hover:opacity-75">
          <X class="h-4 w-4" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toast-enter-active,
.toast-leave-active {
  transition: all 0.3s ease;
}

.toast-enter-from {
  opacity: 0;
  transform: translateX(100%);
}

.toast-leave-to {
  opacity: 0;
  transform: translateX(100%);
}
</style>
