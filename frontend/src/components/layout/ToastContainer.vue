<script setup lang="ts">
import { useToasts } from '@/stores/toast'
const toasts = useToasts()
</script>

<template>
  <div class="pointer-events-none fixed bottom-4 right-4 z-50 flex w-80 flex-col gap-2" aria-live="polite">
    <div
      v-for="t in toasts.items"
      :key="t.id"
      class="pointer-events-auto animate-pop-in rounded-lg border bg-card px-4 py-3 text-sm shadow-lg"
      :class="{ 'border-destructive/50': t.kind === 'error', 'border-[hsl(var(--success))]/50': t.kind === 'success' }"
      role="status"
      @click="toasts.dismiss(t.id)"
    >
      {{ t.text }}
    </div>
  </div>
</template>
