<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { GraduationCap, ArrowRight, Square } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { competencyLabel } from '@/lib/format'
import Workbench from '@/components/Workbench.vue'

const coach = ref<any>(null)
const busy = ref(false)

async function load() {
  coach.value = await api.get('/v1/coach')
}
onMounted(load)

async function next() {
  busy.value = true
  try {
    await api.post('/v1/coach/next')
    await load()
  } finally {
    busy.value = false
  }
}

async function end() {
  await api.post('/v1/coach/end')
  await load()
}

async function submit(skillMd: string) {
  const r = await api.post<{ run_id: string }>('/v1/coach/submit', { skill_md: skillMd })
  return r.run_id
}

async function hint() {
  const r = await api.post<{ hints: string[] }>('/v1/coach/hint')
  await load()
  return r.hints
}
</script>

<template>
  <div>
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="flex items-center gap-2 text-sm font-medium text-primary"><GraduationCap class="h-4 w-4" /> Coach</p>
        <h1 class="text-3xl font-bold tracking-tight">Practice that finds your weak spots</h1>
        <p class="mt-1 text-sm text-muted-foreground">The coach tracks how you do on each competency and picks challenges at the edge of your ability. Hints cost a little XP.</p>
      </div>
      <div v-if="coach" class="text-right">
        <p class="text-xs text-muted-foreground">Total XP</p>
        <p class="text-3xl font-bold tabular-nums text-primary">{{ coach.total_xp }}</p>
      </div>
    </header>

    <section v-if="coach?.competencies.length" class="mb-6 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
      <div v-for="c in coach.competencies" :key="c.competency" class="rounded-xl border bg-card p-4">
        <p class="text-sm font-medium">{{ competencyLabel(c.competency) }}</p>
        <div class="mt-2 h-2 overflow-hidden rounded-full bg-muted"><div class="h-full rounded-full bg-gradient-to-r from-arena-600 to-arena-300" :style="{ width: `${c.mastery * 100}%` }" /></div>
        <p class="mt-1 text-xs text-muted-foreground">{{ Math.round(c.mastery * 100) }}% mastery · {{ c.attempts }} attempt{{ c.attempts === 1 ? '' : 's' }}</p>
      </div>
    </section>

    <div v-if="coach && !coach.session?.challenge" class="rounded-2xl border bg-card p-8 text-center">
      <p class="mb-4 text-muted-foreground">{{ coach.competencies.length ? 'Ready for the next one?' : 'Start a session and the coach will pick your first challenge.' }}</p>
      <button class="inline-flex items-center gap-2 rounded-lg bg-primary px-5 py-2.5 font-semibold text-primary-foreground" :disabled="busy" @click="next">Start practising <ArrowRight class="h-4 w-4" /></button>
    </div>

    <Workbench v-else-if="coach" :challenge="coach.session.challenge" draft-key="coach" :submit="submit" :hint="hint" @done="load">
      <template #before-brief>
        <div class="flex items-center justify-between text-sm">
          <span class="text-muted-foreground">Session: {{ coach.session.attempts }} attempt{{ coach.session.attempts === 1 ? '' : 's' }} · {{ coach.session.xp }} XP</span>
          <span class="flex gap-2">
            <button class="inline-flex items-center gap-1 rounded-md border px-3 py-1.5 hover:bg-accent" :disabled="busy" @click="next">Next challenge <ArrowRight class="h-3.5 w-3.5" /></button>
            <button class="inline-flex items-center gap-1 rounded-md px-3 py-1.5 text-muted-foreground hover:bg-accent" @click="end"><Square class="h-3.5 w-3.5" /> End</button>
          </span>
        </div>
      </template>
    </Workbench>
  </div>
</template>
