<script setup lang="ts">
import { difficultyLabel } from '@/lib/format'
defineProps<{ level: number }>()
</script>

<template>
  <span class="inline-flex items-center gap-1" :title="`Difficulty ${level}/5: ${difficultyLabel(level)}`">
    <span v-for="i in 5" :key="i" class="h-1.5 w-3 rounded-full" :class="i <= level ? 'bg-primary' : 'bg-muted'" />
    <span class="sr-only">Difficulty {{ level }} of 5</span>
  </span>
</template>
