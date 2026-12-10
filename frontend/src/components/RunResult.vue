<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { CheckCircle2, XCircle, AlertTriangle, Loader2, EyeOff, Route } from 'lucide-vue-next'
import { api, type Run } from '@/lib/api'
import { pct } from '@/lib/format'

const props = defineProps<{ runId: string; compact?: boolean }>()
const emit = defineEmits<{ done: [Run] }>()

const run = ref<Run | null>(null)
const shown = ref(0)
let timer: ReturnType<typeof setTimeout> | undefined
let raf = 0

async function poll() {
  try {
    run.value = await api.get<Run>(`/v1/runs/${props.runId}`)
  } catch {
    /* keep polling */
  }
  if (run.value && (run.value.status === 'done' || run.value.status === 'error')) {
    emit('done', run.value)
    countUp(run.value.points ?? 0)
    return
  }
  timer = setTimeout(poll, 700)
}

function countUp(target: number) {
  const start = performance.now()
  const step = (t: number) => {
    const k = Math.min(1, (t - start) / 900)
    shown.value = Math.round(target * (1 - Math.pow(1 - k, 3)))
    if (k < 1) raf = requestAnimationFrame(step)
  }
  raf = requestAnimationFrame(step)
}

watch(
  () => props.runId,
  () => {
    clearTimeout(timer)
    run.value = null
    shown.value = 0
    poll()
  },
  { immediate: true },
)
onBeforeUnmount(() => {
  clearTimeout(timer)
  cancelAnimationFrame(raf)
})

const report = computed(() => run.value?.report)
const outcome = computed(() => report.value?.outcome)
const bars = computed(() => {
  const b = outcome.value?.breakdown
  if (!b) return []
  const rows = [{ label: 'Correctness', value: b.correctness, hint: `${b.tasks_passed}/${b.tasks_total} tasks` }]
  if (b.routing != null) rows.push({ label: 'Routing', value: b.routing, hint: 'fires when it should' })
  rows.push({ label: 'Efficiency', value: b.efficiency, hint: `${b.skill_tokens} skill tokens` })
  rows.push({ label: 'Quality', value: b.quality, hint: 'pruf lint' })
  return rows
})
const multiSample = computed(() => report.value?.tasks.some((t) => t.sample > 0))
</script>

<template>
  <section class="rounded-xl border bg-card" aria-live="polite" aria-label="Run result">
    <div v-if="!run || run.status === 'queued' || run.status === 'running'" class="flex items-center gap-3 p-5 text-sm text-muted-foreground">
      <Loader2 class="h-4 w-4 animate-spin text-primary" />
      <span v-if="run?.status === 'queued'">Queued<span v-if="run.queue_position"> (#{{ run.queue_position }})</span>…</span>
      <span v-else>Running your skill against every task…</span>
    </div>

    <div v-else-if="run.status === 'error'" class="p-5 text-sm">
      <p class="flex items-center gap-2 font-medium text-destructive"><XCircle class="h-4 w-4" /> The run couldn't complete</p>
      <p class="mt-1 text-muted-foreground">{{ run.error }}</p>
    </div>

    <template v-else-if="report && outcome">
      <div class="flex flex-wrap items-end justify-between gap-4 border-b p-5">
        <div>
          <p class="text-xs uppercase tracking-wide text-muted-foreground">
            {{ outcome.status === 'scored' ? 'Score' : outcome.status === 'rejected' ? 'Rejected' : 'Void: nothing counted' }}
          </p>
          <p class="text-5xl font-bold tabular-nums tracking-tight" :class="outcome.status === 'scored' ? (outcome.points >= 700 ? 'text-primary' : '') : 'text-muted-foreground'">
            {{ outcome.status === 'scored' ? shown : '—' }}<span v-if="outcome.status === 'scored'" class="text-lg font-normal text-muted-foreground"> / 1000</span>
          </p>
          <p v-if="outcome.reason" class="mt-1 max-w-xl text-sm" :class="outcome.status === 'rejected' ? 'text-destructive' : 'text-warning'">{{ outcome.reason }}</p>
        </div>
        <div v-if="outcome.status === 'scored'" class="w-full max-w-sm space-y-2">
          <div v-for="(b, i) in bars" :key="b.label" class="grid grid-cols-[6.5rem_1fr_3rem] items-center gap-3 text-xs">
            <span class="text-muted-foreground" :title="b.hint">{{ b.label }}</span>
            <div class="h-2 overflow-hidden rounded-full bg-muted">
              <div class="h-full rounded-full bg-gradient-to-r from-arena-500 to-arena-300 transition-[width] duration-700 ease-out" :style="{ width: `${b.value * 100}%`, transitionDelay: `${i * 120}ms` }" />
            </div>
            <span class="text-right tabular-nums">{{ pct(b.value) }}</span>
          </div>
        </div>
      </div>

      <ul class="divide-y">
        <li v-for="(t, i) in report.tasks" :key="t.task_id + t.sample" class="animate-pop-in p-4" :style="{ animationDelay: `${i * 80}ms` }">
          <div class="flex items-center gap-2 text-sm">
            <CheckCircle2 v-if="t.status === 'pass'" class="h-4 w-4 text-success" />
            <XCircle v-else-if="t.status === 'fail'" class="h-4 w-4 text-destructive" />
            <AlertTriangle v-else class="h-4 w-4 text-warning" />
            <span class="font-medium">{{ t.task_id }}</span>
            <span v-if="multiSample" class="text-xs text-muted-foreground">sample {{ t.sample + 1 }}</span>
            <span v-if="t.hidden" class="inline-flex items-center gap-1 text-xs text-muted-foreground"><EyeOff class="h-3 w-3" /> hidden</span>
            <span class="ml-auto text-xs tabular-nums text-muted-foreground">{{ (t.tokens_in + t.tokens_out).toLocaleString() }} tok · {{ (t.latency_ms / 1000).toFixed(1) }}s</span>
          </div>
          <ul v-if="!compact && t.graders.length" class="mt-2 space-y-1 pl-6 text-xs">
            <li v-for="(g, gi) in t.graders" :key="gi" class="flex gap-2">
              <span class="mt-1 h-1.5 w-1.5 shrink-0 rounded-full" :class="g.status === 'pass' ? 'bg-success' : g.status === 'fail' ? 'bg-destructive' : 'bg-[hsl(var(--warning))]'" />
              <span class="w-20 shrink-0 font-mono text-muted-foreground">{{ g.type }}</span>
              <span>{{ g.detail }}</span>
            </li>
          </ul>
          <p v-if="t.error" class="mt-2 pl-6 text-xs text-warning">{{ t.error }}</p>
          <details v-if="!compact && t.excerpt" class="mt-2 pl-6">
            <summary class="cursor-pointer text-xs text-muted-foreground hover:text-foreground">What the agent replied</summary>
            <pre class="mt-2 max-h-64 overflow-auto whitespace-pre-wrap rounded-md bg-muted p-3 font-mono text-xs">{{ t.excerpt }}</pre>
          </details>
        </li>
      </ul>

      <div v-if="report.routing" class="border-t p-4">
        <p class="mb-2 flex items-center gap-2 text-sm font-medium"><Route class="h-4 w-4 text-primary" /> Routing against competing skills</p>
        <ul class="space-y-1 text-xs">
          <li v-for="c in report.routing.cases" :key="c.prompt" class="grid grid-cols-[1rem_8rem_1fr_auto] items-center gap-2">
            <CheckCircle2 v-if="c.correct" class="h-3.5 w-3.5 text-success" />
            <XCircle v-else class="h-3.5 w-3.5 text-destructive" />
            <span class="text-muted-foreground">{{ c.should_trigger ? 'should fire' : 'should stay quiet' }}</span>
            <span class="truncate" :title="c.prompt">“{{ c.prompt }}”</span>
            <span class="font-mono text-muted-foreground">→ {{ c.chosen }}</span>
          </li>
        </ul>
      </div>
      <p class="border-t px-4 py-2 text-[11px] text-muted-foreground">{{ report.runner_profile }}<span v-if="report.judge_model"> · judge {{ report.judge_model }}</span><span v-for="n in report.notes" :key="n"> · {{ n }}</span></p>
    </template>
  </section>
</template>
