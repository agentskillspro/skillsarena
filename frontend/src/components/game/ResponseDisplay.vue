<script setup lang="ts">
import Badge from '@/components/ui/badge.vue'
import { MessageSquare } from 'lucide-vue-next'

interface Props {
  response: string
  inputTokens?: number
  outputTokens?: number
  highlightWord?: string
}

const props = defineProps<Props>()
</script>

<template>
  <div class="rounded-lg border bg-muted/30 p-4">
    <div class="flex items-center gap-2 mb-3">
      <MessageSquare class="h-4 w-4 text-muted-foreground" />
      <span class="text-sm font-medium">AI Response</span>
      <div class="flex-1" />
      <Badge v-if="inputTokens !== undefined" variant="outline" class="text-xs">
        {{ inputTokens }} in / {{ outputTokens }} out
      </Badge>
    </div>
    <div class="prose prose-sm max-w-none dark:prose-invert">
      <p class="whitespace-pre-wrap text-foreground">{{ response }}</p>
    </div>
  </div>
</template>
