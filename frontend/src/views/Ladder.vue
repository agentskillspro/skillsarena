<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { TrendingUp, SkipForward } from 'lucide-vue-next'
import { api, type Run } from '@/lib/api'
import Workbench from '@/components/Workbench.vue'
import TierBadge from '@/components/TierBadge.vue'

const ladder = ref<any>(null)
const before = ref<number | null>(null)
const delta = ref<number | null>(null)

async function load() {
  ladder.value = await api.get('/v1/ladder')
}
onMounted(load)

async function submit(skillMd: string) {
  before.value = ladder.value.rating
  delta.value = null
  const r = await api.post<{ run_id: string }>('/v1/ladder/submit', { challenge_id: ladder.value.next.id, skill_md: skillMd })
  return r.run_id
}

async function done(_: Run) {
  const next = ladder.value.next
  ladder.value = await api.get('/v1/ladder')
  ladder.value.next = next // stay on this challenge until you ask for the next
  if (before.value != null) delta.value = ladder.value.rating - before.value
}

async function skip() {
  delta.value = null
  await load()
}

const spark = computed(() => {
  const h: { rating: number }[] = ladder.value?.history ?? []
  if (h.length < 2) return ''
  const vals = h.map((x) => x.rating)
  const min = Math.min(...vals)
  const max = Math.max(...vals)
  const span = Math.max(1, max - min)
  return vals.map((v, i) => `${(i / (vals.length - 1)) * 120},${30 - ((v - min) / span) * 28}`).join(' ')
})
</script>

<template>
  <div>
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="flex items-center gap-2 text-sm font-medium text-primary"><TrendingUp class="h-4 w-4" /> Ladder</p>
        <h1 class="text-3xl font-bold tracking-tight">Rated challenges at your level</h1>
        <p class="mt-1 text-sm text-muted-foreground">Harder challenges and higher scores move your rating more.</p>
      </div>
      <div v-if="ladder" class="flex items-center gap-6">
        <svg v-if="spark" viewBox="0 0 120 32" class="h-8 w-32 text-primary" aria-hidden="true"><polyline :points="spark" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" /></svg>
        <div class="text-right">
          <p class="text-3xl font-bold tabular-nums">
            {{ ladder.rating }}
            <span v-if="delta != null" class="text-base font-semibold" :class="delta >= 0 ? 'text-success' : 'text-destructive'">{{ delta >= 0 ? '+' : '' }}{{ delta }}</span>
          </p>
          <TierBadge :tier="ladder.tier" />
        </div>
      </div>
    </header>
    <div v-if="ladder && !ladder.next" class="rounded-xl border p-6 text-sm text-muted-foreground">No ladder challenges can run on this arena yet.</div>
    <Workbench v-if="ladder?.next" :challenge="ladder.next" draft-key="ladder" :submit="submit" submit-label="Submit rated run" @done="done">
      <template #before-brief>
        <button class="inline-flex items-center gap-1.5 text-sm text-muted-foreground hover:text-foreground" @click="skip"><SkipForward class="h-4 w-4" /> Another challenge</button>
      </template>
    </Workbench>
  </div>
</template>
