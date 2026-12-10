<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { Trophy } from 'lucide-vue-next'
import { api } from '@/lib/api'

const data = ref<any>(null)
onMounted(async () => {
  data.value = await api.get('/v1/showdown')
})
</script>

<template>
  <div>
    <header class="mb-6">
      <p class="flex items-center gap-2 text-sm font-medium text-primary"><Trophy class="h-4 w-4" /> Showdown</p>
      <h1 class="text-3xl font-bold tracking-tight">Which skill is actually best?</h1>
      <p class="mt-1 max-w-2xl text-sm text-muted-foreground">
        Published skills run on a suite's challenges ({{ data?.samples ?? 3 }} samples per task, so luck doesn't decide it), then play rated games against the other skills in the suite.
      </p>
    </header>
    <p v-if="data && !data.enabled" class="rounded-lg border p-4 text-sm text-muted-foreground">Showdown is turned off on this arena.</p>
    <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
      <RouterLink v-for="s in data?.suites ?? []" :key="s.id" :to="`/showdown/${s.id}`" class="group rounded-xl border bg-card p-5 transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-lg" :class="{ 'opacity-50': !s.enabled }">
        <h2 class="font-semibold group-hover:text-primary">{{ s.title }}</h2>
        <p class="mt-1 line-clamp-2 text-sm text-muted-foreground">{{ s.description }}</p>
        <p class="mt-4 text-xs text-muted-foreground"><b class="text-foreground">{{ s.entries }}</b> skill{{ s.entries === 1 ? '' : 's' }} · {{ s.matches }} game{{ s.matches === 1 ? '' : 's' }} · {{ s.challenges.length }} challenge{{ s.challenges.length === 1 ? '' : 's' }}</p>
      </RouterLink>
    </div>
  </div>
</template>
