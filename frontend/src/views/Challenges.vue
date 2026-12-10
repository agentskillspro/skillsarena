<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { Bot, Route } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { competencyLabel } from '@/lib/format'
import DifficultyDots from '@/components/DifficultyDots.vue'

const list = ref<any[]>([])
const q = ref('')
onMounted(async () => {
  list.value = (await api.get('/v1/challenges')).challenges
})
const shown = computed(() => {
  const n = q.value.toLowerCase()
  return list.value.filter((c) => !n || c.title.toLowerCase().includes(n) || c.id.includes(n) || c.competencies.some((x: string) => x.includes(n)))
})
</script>

<template>
  <div>
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 class="text-3xl font-bold tracking-tight">Challenges</h1>
        <p class="mt-1 text-sm text-muted-foreground">Practise on any of them. Practice runs don't affect ratings.</p>
      </div>
      <input v-model="q" class="w-64 rounded-lg border bg-background px-3 py-2 text-sm" placeholder="Search challenges" aria-label="Search challenges" />
    </header>
    <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
      <RouterLink
        v-for="c in shown"
        :key="c.id"
        :to="`/play/${c.id}`"
        class="group flex flex-col rounded-xl border bg-card p-5 transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-lg"
        :class="{ 'opacity-60': !c.playable }"
      >
        <div class="flex items-center justify-between text-xs text-muted-foreground">
          <DifficultyDots :level="c.difficulty" />
          <span class="flex items-center gap-2">
            <Route v-if="c.routing" class="h-3.5 w-3.5" aria-label="routing checks" />
            <Bot v-if="c.needs_agent" class="h-3.5 w-3.5" aria-label="agent runner" />
            {{ c.pack }}
          </span>
        </div>
        <h2 class="mt-3 font-semibold group-hover:text-primary">{{ c.title }}</h2>
        <p class="mt-1 text-xs text-muted-foreground">{{ c.tasks }} task{{ c.tasks > 1 ? 's' : '' }} · {{ c.competencies.map(competencyLabel).join(' · ') }}</p>
        <div class="mt-auto flex items-center justify-between pt-4 text-sm">
          <span v-if="c.my_best != null">Your best <b class="tabular-nums text-primary">{{ c.my_best }}</b></span>
          <span v-else class="text-muted-foreground">Not played</span>
          <span v-if="!c.playable" class="text-xs text-muted-foreground">needs a runner</span>
        </div>
      </RouterLink>
    </div>
  </div>
</template>
