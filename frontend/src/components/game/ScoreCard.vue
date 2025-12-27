<script setup lang="ts">
import Card from '@/components/ui/card.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import { CheckCircle, XCircle, Zap } from 'lucide-vue-next'

interface Props {
  score: number
  isCorrect: boolean
  feedback: string
  inputTokens?: number
  outputTokens?: number
}

defineProps<Props>()
</script>

<template>
  <Card :class="isCorrect ? 'border-green-500' : 'border-destructive'">
    <CardContent class="pt-6">
      <div class="flex items-start gap-4">
        <div
          :class="[
            'p-3 rounded-full',
            isCorrect ? 'bg-green-500/10' : 'bg-destructive/10',
          ]"
        >
          <CheckCircle v-if="isCorrect" class="h-8 w-8 text-green-500" />
          <XCircle v-else class="h-8 w-8 text-destructive" />
        </div>
        <div class="flex-1">
          <div class="flex items-center gap-3 mb-2">
            <h3 class="text-xl font-bold">
              {{ isCorrect ? 'Success!' : 'Not quite...' }}
            </h3>
            <Badge v-if="isCorrect" variant="success" class="text-lg px-3">
              <Zap class="h-4 w-4 mr-1" />
              {{ score }} pts
            </Badge>
          </div>
          <p class="text-muted-foreground">{{ feedback }}</p>
          <div v-if="inputTokens !== undefined" class="mt-3 flex gap-4 text-sm text-muted-foreground">
            <span>Input: {{ inputTokens }} tokens</span>
            <span>Output: {{ outputTokens }} tokens</span>
          </div>
        </div>
      </div>
    </CardContent>
  </Card>
</template>
