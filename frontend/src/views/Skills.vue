<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { RouterLink } from 'vue-router'
import { Package, Lock, Trophy, Search } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago } from '@/lib/format'

const skills = ref<any[]>([])
const q = ref('')
let t: ReturnType<typeof setTimeout> | undefined

async function load() {
  skills.value = (await api.get(`/v1/skills${q.value ? `?q=${encodeURIComponent(q.value)}` : ''}`)).skills
}
onMounted(load)
watch(q, () => {
  clearTimeout(t)
  t = setTimeout(load, 250)
})
</script>

<template>
  <div>
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 class="text-3xl font-bold tracking-tight">Skills</h1>
        <p class="mt-1 text-sm text-muted-foreground">Everything colleagues have published here. Install any of them with one command.</p>
      </div>
      <div class="flex items-center gap-2">
        <label class="relative">
          <Search class="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-muted-foreground" />
          <input v-model="q" class="w-64 rounded-lg border bg-background py-2 pl-9 pr-3 text-sm" placeholder="Search skills" aria-label="Search skills" />
        </label>
        <RouterLink to="/publish" class="rounded-lg bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground">Publish</RouterLink>
      </div>
    </header>
    <div v-if="skills.length" class="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
      <RouterLink v-for="s in skills" :key="s.ref" :to="`/skills/${s.handle}/${s.name}`" class="group flex flex-col rounded-xl border bg-card p-5 transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-lg">
        <div class="flex items-center gap-2">
          <Package class="h-4 w-4 text-primary" />
          <span class="font-semibold group-hover:text-primary">{{ s.name }}</span>
          <Lock v-if="s.visibility === 'private'" class="h-3.5 w-3.5 text-muted-foreground" aria-label="private" />
          <span class="ml-auto font-mono text-xs text-muted-foreground">{{ s.version }}</span>
        </div>
        <p class="mt-1 text-xs text-muted-foreground">@{{ s.handle }} · {{ ago(s.updated_at) }}</p>
        <p class="mt-3 line-clamp-3 text-sm text-foreground/80">{{ s.description }}</p>
        <div class="mt-auto flex items-center gap-4 pt-4 text-xs text-muted-foreground">
          <span v-if="s.quality != null">quality <b class="text-foreground">{{ s.quality }}</b></span>
          <span v-if="s.skill_tokens != null">{{ s.skill_tokens }} tokens</span>
          <span v-if="s.best_rating" class="flex items-center gap-1"><Trophy class="h-3.5 w-3.5 text-primary" /> {{ s.best_rating }}</span>
        </div>
      </RouterLink>
    </div>
    <div v-else class="rounded-2xl border border-dashed p-12 text-center text-muted-foreground">
      <Package class="mx-auto h-10 w-10" />
      <p class="mt-3">{{ q ? 'No skills match.' : 'No skills published yet.' }}</p>
    </div>
  </div>
</template>
