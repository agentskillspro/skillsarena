<script setup lang="ts">
import { computed } from 'vue'
import { cn } from '@/lib/utils'
import { Clock } from 'lucide-vue-next'

interface Props {
  seconds: number
  isRunning?: boolean
}

const props = withDefaults(defineProps<Props>(), {
  isRunning: false,
})

const formatted = computed(() => {
  const mins = Math.floor(props.seconds / 60)
  const secs = props.seconds % 60
  return `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}`
})

const isWarning = computed(() => props.seconds <= 30)
const isCritical = computed(() => props.seconds <= 10)

const timerClass = computed(() =>
  cn(
    'text-4xl font-mono font-bold tabular-nums',
    isCritical.value && 'text-destructive animate-pulse',
    isWarning.value && !isCritical.value && 'text-yellow-500',
    !isWarning.value && 'text-foreground'
  )
)
</script>

<template>
  <div class="flex flex-col items-center gap-2">
    <div class="flex items-center gap-2 text-muted-foreground">
      <Clock class="h-4 w-4" />
      <span class="text-sm">Time Remaining</span>
    </div>
    <div :class="timerClass">
      {{ formatted }}
    </div>
  </div>
</template>
