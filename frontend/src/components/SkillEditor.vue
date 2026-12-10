<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { CheckCircle2, AlertTriangle, XCircle } from 'lucide-vue-next'
import { api, type Finding } from '@/lib/api'

const props = defineProps<{ modelValue: string; challengeId?: string; budget?: number; rows?: number }>()
const emit = defineEmits<{ 'update:modelValue': [string]; submit: [] }>()

interface Lint {
  name: string
  valid: boolean
  quality: number
  skill_tokens: number
  errors: Finding[]
  warnings: Finding[]
  gate?: string | null
}

const lint = ref<Lint | null>(null)
const linting = ref(false)
let timer: ReturnType<typeof setTimeout> | undefined

async function runLint() {
  linting.value = true
  try {
    lint.value = await api.post<Lint>('/v1/lint', { skill_md: props.modelValue, challenge_id: props.challengeId })
  } catch {
    lint.value = null
  } finally {
    linting.value = false
  }
}

watch(
  () => props.modelValue,
  () => {
    clearTimeout(timer)
    timer = setTimeout(runLint, 350)
  },
  { immediate: true },
)
onBeforeUnmount(() => clearTimeout(timer))

const usage = computed(() => (lint.value && props.budget ? Math.min(1, lint.value.skill_tokens / props.budget) : 0))
const over = computed(() => !!lint.value && !!props.budget && lint.value.skill_tokens > props.budget)

function onKey(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
    e.preventDefault()
    emit('submit')
    return
  }
  if (e.key === 'Tab' && !e.shiftKey) {
    e.preventDefault()
    const el = e.target as HTMLTextAreaElement
    const { selectionStart: s, selectionEnd: end } = el
    const v = props.modelValue
    emit('update:modelValue', v.slice(0, s) + '  ' + v.slice(end))
    requestAnimationFrame(() => el.setSelectionRange(s + 2, s + 2))
  }
}

const lineCount = computed(() => Math.max(props.modelValue.split('\n').length, props.rows ?? 22))
</script>

<template>
  <div class="overflow-hidden rounded-xl border bg-card transition-shadow focus-within:border-primary/60 focus-within:shadow-[0_0_0_3px_hsl(var(--primary)/0.15)]">
    <div class="flex items-center justify-between border-b bg-muted/40 px-3 py-2 text-xs">
      <span class="font-mono text-muted-foreground">SKILL.md</span>
      <span class="flex items-center gap-3">
        <template v-if="lint">
          <span v-if="!lint.valid" class="flex items-center gap-1 text-destructive"><XCircle class="h-3.5 w-3.5" /> won't load</span>
          <span v-else-if="lint.warnings.length" class="flex items-center gap-1 text-warning"><AlertTriangle class="h-3.5 w-3.5" /> {{ lint.warnings.length }} warning{{ lint.warnings.length > 1 ? 's' : '' }}</span>
          <span v-else class="flex items-center gap-1 text-success"><CheckCircle2 class="h-3.5 w-3.5" /> loads</span>
          <span class="text-muted-foreground">quality <b class="tabular-nums text-foreground">{{ lint.quality }}</b>/100</span>
        </template>
        <span v-else-if="linting" class="text-muted-foreground">checking…</span>
      </span>
    </div>
    <div class="relative flex font-mono text-[13px] leading-6">
      <div class="select-none border-r bg-muted/20 px-2 py-3 text-right text-muted-foreground/60" aria-hidden="true">
        <div v-for="n in lineCount" :key="n">{{ n }}</div>
      </div>
      <textarea
        :value="modelValue"
        class="block min-h-[22rem] w-full resize-y bg-transparent px-3 py-3 outline-none focus-visible:ring-0 focus-visible:ring-offset-0"
        :rows="lineCount"
        spellcheck="false"
        aria-label="SKILL.md editor"
        @input="emit('update:modelValue', ($event.target as HTMLTextAreaElement).value)"
        @keydown="onKey"
      />
    </div>
    <div class="space-y-2 border-t px-3 py-2 text-xs">
      <div v-if="budget" class="flex items-center gap-3">
        <span class="w-24 text-muted-foreground">skill tokens</span>
        <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-muted">
          <div class="h-full rounded-full transition-all" :class="over ? 'bg-destructive' : usage > 0.8 ? 'bg-[hsl(var(--warning))]' : 'bg-primary'" :style="{ width: `${usage * 100}%` }" />
        </div>
        <span class="tabular-nums" :class="over ? 'text-destructive' : 'text-muted-foreground'">{{ lint?.skill_tokens ?? 0 }} / {{ budget }}</span>
      </div>
      <ul v-if="lint && (lint.errors.length || lint.warnings.length)" class="space-y-1">
        <li v-for="e in lint.errors" :key="'e' + e.code + e.message" class="text-destructive"><span class="font-mono">{{ e.code }}</span> {{ e.message }}</li>
        <li v-for="w in lint.warnings.slice(0, 3)" :key="'w' + w.code + w.message" class="text-muted-foreground"><span class="font-mono text-warning">{{ w.code }}</span> {{ w.message }}</li>
      </ul>
    </div>
  </div>
</template>
