<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { ChevronLeft } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago } from '@/lib/format'
import Workbench from '@/components/Workbench.vue'

const route = useRoute()
const c = ref<any>(null)
const error = ref('')

async function load() {
  try {
    c.value = await api.get(`/v1/challenges/${route.params.pack}/${route.params.id}`)
  } catch (e) {
    error.value = (e as Error).message
  }
}
onMounted(load)
watch(() => route.fullPath, load)

async function submit(skillMd: string) {
  const r = await api.post<{ run_id: string }>('/v1/runs', { challenge_id: c.value.id, skill_md: skillMd })
  return r.run_id
}
</script>

<template>
  <div>
    <RouterLink to="/challenges" class="mb-4 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ChevronLeft class="h-4 w-4" /> Challenges</RouterLink>
    <p v-if="error" class="text-muted-foreground">{{ error }}</p>
    <template v-if="c">
      <h1 class="mb-6 text-3xl font-bold tracking-tight">{{ c.title }}</h1>
      <Workbench :challenge="c" draft-key="practice" :submit="submit" submit-label="Run practice" :disabled="!!c.unavailable_reason" :disabled-reason="c.unavailable_reason" @done="load">
        <template #after-result>
          <div class="grid gap-4 md:grid-cols-2">
            <section class="rounded-xl border bg-card p-5">
              <h2 class="mb-3 font-semibold">Best on this challenge</h2>
              <ol v-if="c.leaderboard.length" class="space-y-1 text-sm">
                <li v-for="(r, i) in c.leaderboard" :key="r.handle" class="flex justify-between"><span><span class="mr-2 text-muted-foreground">{{ Number(i) + 1 }}</span>@{{ r.handle }}</span><b class="tabular-nums">{{ r.best }}</b></li>
              </ol>
              <p v-else class="text-sm text-muted-foreground">No scores yet.</p>
            </section>
            <section v-if="c.my_runs?.length" class="rounded-xl border bg-card p-5">
              <h2 class="mb-3 font-semibold">Your runs</h2>
              <ul class="space-y-1 text-sm">
                <li v-for="r in c.my_runs.slice(0, 8)" :key="r.id"><RouterLink :to="`/runs/${r.id}`" class="flex justify-between hover:text-primary"><span class="text-muted-foreground">{{ r.kind }} · {{ ago(r.created_at) }}</span><b class="tabular-nums">{{ r.outcome === 'scored' ? r.points : r.outcome ?? r.status }}</b></RouterLink></li>
              </ul>
            </section>
          </div>
        </template>
      </Workbench>
    </template>
  </div>
</template>
