<script setup lang="ts">
import { ref, watch } from 'vue'
import { Play, RotateCcw, Lightbulb } from 'lucide-vue-next'
import type { ChallengeView, Run } from '@/lib/api'
import { useToasts } from '@/stores/toast'
import ChallengeBrief from './ChallengeBrief.vue'
import SkillEditor from './SkillEditor.vue'
import RunResult from './RunResult.vue'

const props = defineProps<{
  challenge: ChallengeView
  submit: (skillMd: string) => Promise<string>
  /** Drafts are kept per challenge in this browser. */
  draftKey: string
  submitLabel?: string
  disabled?: boolean
  disabledReason?: string
  hint?: () => Promise<string[]>
}>()
const emit = defineEmits<{ done: [Run] }>()

const toasts = useToasts()
const key = () => `skillsarena-draft:${props.draftKey}:${props.challenge.id}`
const skillMd = ref('')
const runId = ref<string | null>(null)
const submitting = ref(false)
const hints = ref<string[]>([])

function load() {
  let saved: string | null = null
  try {
    saved = localStorage.getItem(key())
  } catch {
    /* ignore */
  }
  skillMd.value = saved ?? props.challenge.starter ?? `---\nname: my-skill\ndescription: What it does. Use when …\n---\n\n# My skill\n`
  runId.value = null
  hints.value = []
}
watch(() => props.challenge.id, load, { immediate: true })
watch(skillMd, (v) => {
  try {
    localStorage.setItem(key(), v)
  } catch {
    /* ignore */
  }
})

async function go() {
  if (submitting.value || props.disabled) return
  submitting.value = true
  try {
    runId.value = await props.submit(skillMd.value)
  } catch (e) {
    toasts.error(e)
  } finally {
    submitting.value = false
  }
}

function reset() {
  if (props.challenge.starter && confirm('Replace your draft with the starter skill?')) skillMd.value = props.challenge.starter
}

async function askHint() {
  if (!props.hint) return
  try {
    hints.value = await props.hint()
  } catch (e) {
    toasts.error(e)
  }
}
</script>

<template>
  <div class="grid gap-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
    <div class="space-y-4">
      <slot name="before-brief" />
      <ChallengeBrief :challenge="challenge" />
    </div>
    <div class="space-y-4">
      <SkillEditor v-model="skillMd" :challenge-id="challenge.id" :budget="challenge.budget.skill_tokens" @submit="go" />
      <div class="flex flex-wrap items-center gap-3">
        <button
          class="inline-flex items-center gap-2 rounded-lg bg-primary px-5 py-2.5 text-sm font-semibold text-primary-foreground shadow-sm transition hover:bg-primary/90 disabled:opacity-50"
          :disabled="submitting || disabled"
          @click="go"
        >
          <Play class="h-4 w-4" /> {{ submitLabel ?? 'Run my skill' }}
        </button>
        <span class="text-xs text-muted-foreground"><span class="kbd">Ctrl</span> + <span class="kbd">Enter</span></span>
        <button v-if="hint" class="inline-flex items-center gap-1.5 rounded-lg border px-3 py-2 text-sm hover:bg-accent" @click="askHint"><Lightbulb class="h-4 w-4" /> Hint</button>
        <button v-if="challenge.starter" class="ml-auto inline-flex items-center gap-1.5 rounded-lg px-3 py-2 text-sm text-muted-foreground hover:bg-accent" @click="reset"><RotateCcw class="h-4 w-4" /> Starter</button>
        <p v-if="disabled && disabledReason" class="w-full text-sm text-muted-foreground">{{ disabledReason }}</p>
      </div>
      <ul v-if="hints.length" class="space-y-1 rounded-xl border border-primary/30 bg-primary/5 p-4 text-sm">
        <li v-for="h in hints" :key="h" class="flex gap-2"><Lightbulb class="mt-0.5 h-4 w-4 shrink-0 text-primary" />{{ h }}</li>
      </ul>
      <RunResult v-if="runId" :run-id="runId" @done="(r) => emit('done', r)" />
      <slot name="after-result" />
    </div>
  </div>
</template>
