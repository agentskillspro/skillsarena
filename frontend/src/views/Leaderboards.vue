<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { RouterLink } from 'vue-router'
import { api } from '@/lib/api'
import TierBadge from '@/components/TierBadge.vue'

const tab = ref<'ladder' | 'live' | 'daily'>('ladder')
const rows = ref<any[]>([])

async function load() {
  rows.value = tab.value === 'daily' ? (await api.get('/v1/daily/leaderboard')).leaderboard : (await api.get(`/v1/leaderboards/${tab.value}`)).leaderboard
}
onMounted(load)
watch(tab, load)
</script>

<template>
  <div class="mx-auto max-w-3xl">
    <h1 class="mb-4 text-3xl font-bold tracking-tight">Leaderboards</h1>
    <div class="mb-4 inline-flex rounded-lg border p-1 text-sm" role="tablist">
      <button v-for="t in ['ladder', 'live', 'daily'] as const" :key="t" role="tab" :aria-selected="tab === t" class="rounded-md px-4 py-1.5" :class="tab === t ? 'bg-primary text-primary-foreground' : 'text-muted-foreground hover:text-foreground'" @click="tab = t">
        {{ t === 'live' ? 'Head-to-head' : t === 'daily' ? "Today's Daily" : 'Ladder' }}
      </button>
    </div>
    <ol class="divide-y rounded-xl border bg-card">
      <li v-for="(r, i) in rows" :key="r.handle" class="flex items-center gap-4 px-4 py-3 text-sm">
        <span class="w-6 text-right tabular-nums text-muted-foreground">{{ r.rank ?? i + 1 }}</span>
        <RouterLink :to="`/u/${r.handle}`" class="flex-1 font-medium hover:text-primary">@{{ r.handle }}</RouterLink>
        <TierBadge v-if="r.tier" :tier="r.tier" />
        <span class="w-16 text-right font-semibold tabular-nums">{{ r.rating ?? r.best }}</span>
      </li>
      <li v-if="!rows.length" class="px-4 py-8 text-center text-sm text-muted-foreground">Nobody's on this board yet.</li>
    </ol>
  </div>
</template>
