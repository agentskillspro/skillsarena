<script setup lang="ts">
import { computed } from 'vue'
import Textarea from '@/components/ui/textarea.vue'
import Button from '@/components/ui/button.vue'
import { Send } from 'lucide-vue-next'

interface Props {
  modelValue: string
  disabled?: boolean
  loading?: boolean
  maxLength?: number
  placeholder?: string
  turnsRemaining?: number
}

const props = withDefaults(defineProps<Props>(), {
  disabled: false,
  loading: false,
  maxLength: 2000,
  placeholder: 'Enter your prompt here...',
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
  submit: []
}>()

const charCount = computed(() => props.modelValue.length)
const estimatedTokens = computed(() => Math.ceil(props.modelValue.length / 4))
const isOverLimit = computed(() => charCount.value > props.maxLength)

function handleInput(value: string) {
  emit('update:modelValue', value)
}

function handleSubmit() {
  if (!props.disabled && !props.loading && props.modelValue.trim()) {
    emit('submit')
  }
}
</script>

<template>
  <div class="space-y-3">
    <div class="relative">
      <Textarea
        :model-value="modelValue"
        @update:model-value="handleInput"
        :placeholder="placeholder"
        :disabled="disabled || loading"
        :rows="4"
        class="pr-4 pb-8"
      />
      <div class="absolute bottom-2 left-3 flex items-center gap-4 text-xs text-muted-foreground">
        <span :class="{ 'text-destructive': isOverLimit }">
          {{ charCount }} / {{ maxLength }} chars
        </span>
        <span>~{{ estimatedTokens }} tokens</span>
      </div>
    </div>

    <div class="flex items-center justify-between">
      <div v-if="turnsRemaining !== undefined" class="text-sm text-muted-foreground">
        {{ turnsRemaining }} turn{{ turnsRemaining === 1 ? '' : 's' }} remaining
      </div>
      <div v-else></div>

      <Button
        @click="handleSubmit"
        :disabled="disabled || loading || !modelValue.trim() || isOverLimit"
        :loading="loading"
      >
        <Send class="h-4 w-4 mr-2" />
        Submit
      </Button>
    </div>
  </div>
</template>
