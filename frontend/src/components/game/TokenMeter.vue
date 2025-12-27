<script setup lang="ts">
import { computed } from 'vue'
import { cn } from '@/lib/utils'

interface Props {
  inputTokens: number
  outputTokens: number
  maxTokens?: number
}

const props = withDefaults(defineProps<Props>(), {
  maxTokens: 500,
})

const totalTokens = computed(() => props.inputTokens + props.outputTokens)
const percentage = computed(() => Math.min((totalTokens.value / props.maxTokens) * 100, 100))

const barColor = computed(() => {
  if (percentage.value < 40) return 'bg-green-500'
  if (percentage.value < 70) return 'bg-yellow-500'
  return 'bg-red-500'
})

const efficiency = computed(() => {
  if (totalTokens.value < 100) return 'Excellent'
  if (totalTokens.value < 200) return 'Good'
  if (totalTokens.value < 300) return 'Average'
  return 'High Usage'
})
</script>

<template>
  <div class="space-y-2">
    <div class="flex justify-between text-sm">
      <span class="text-muted-foreground">Token Usage</span>
      <span class="font-medium">{{ totalTokens }} / {{ maxTokens }}</span>
    </div>
    <div class="h-2 bg-muted rounded-full overflow-hidden">
      <div
        :class="cn('h-full transition-all duration-300', barColor)"
        :style="{ width: `${percentage}%` }"
      />
    </div>
    <div class="flex justify-between text-xs text-muted-foreground">
      <span>{{ inputTokens }} in / {{ outputTokens }} out</span>
      <span>{{ efficiency }}</span>
    </div>
  </div>
</template>
