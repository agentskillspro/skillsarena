<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { CalendarDays } from 'lucide-vue-next'
import { api, type Run } from '@/lib/api'
import Workbench from '@/components/Workbench.vue'

const daily = ref<any>(null)
const error = ref('')

async function load() {
  try {
    daily.value = await api.get('/v1/daily')
  } catch (e) {
    error.value = (e as Error).message
  }
}
onMounted(load)

async function submit(skillMd: string) {
  const r = await api.post<{ run_id: string }>('/v1/daily/submit', { skill_md: skillMd })
  return r.run_id
}

function done(_: Run) {
  load()
}
</script>

<template>
  <div>
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="flex items-center gap-2 text-sm font-medium text-primary"><CalendarDays class="h-4 w-4" /> Daily · {{ daily?.day }}</p>
        <h1 class="text-3xl font-bold tracking-tight">{{ daily?.challenge.title ?? 'Today’s challenge' }}</h1>
        <p class="mt-1 text-sm text-muted-foreground">Everyone gets the same challenge today. Your best of {{ daily?.attempts_allowed ?? 5 }} attempts counts.</p>
      </div>
      <div v-if="daily?.me" class="flex gap-6 text-sm">
        <div><p class="text-xs text-muted-foreground">Attempts</p><p class="text-2xl font-semibold tabular-nums">{{ daily.me.attempts }}<span class="text-sm text-muted-foreground">/{{ daily.attempts_allowed }}</span></p></div>
        <div><p class="text-xs text-muted-foreground">Your best</p><p class="text-2xl font-semibold tabular-nums text-primary">{{ daily.me.best ?? '–' }}</p></div>
      </div>
    </header>
    <p v-if="error" class="rounded-lg border p-4 text-sm text-muted-foreground">{{ error }}</p>
    <Workbench
      v-if="daily"
      :challenge="daily.challenge"
      draft-key="daily"
      :submit="submit"
      submit-label="Submit attempt"
      :disabled="daily.me && daily.me.attempts >= daily.attempts_allowed"
      disabled-reason="That's all your attempts for today. A new Daily starts at midnight UTC."
      @done="done"
    >
      <template #after-result>
        <section class="rounded-xl border bg-card p-5">
          <h2 class="mb-3 font-semibold">Today's leaderboard</h2>
          <ol v-if="daily.leaderboard.length" class="divide-y text-sm">
            <li v-for="r in daily.leaderboard" :key="r.handle" class="flex items-center justify-between py-2">
              <span class="flex items-center gap-3"><span class="w-5 text-right tabular-nums text-muted-foreground">{{ r.rank }}</span><RouterLink :to="`/u/${r.handle}`" class="hover:text-primary">@{{ r.handle }}</RouterLink></span>
              <span class="flex items-center gap-4"><span class="text-xs text-muted-foreground">{{ r.attempts }} attempt{{ r.attempts > 1 ? 's' : '' }}</span><b class="tabular-nums">{{ r.best }}</b></span>
            </li>
          </ol>
          <p v-else class="text-sm text-muted-foreground">No scores yet today.</p>
        </section>
      </template>
    </Workbench>
  </div>
</template>
