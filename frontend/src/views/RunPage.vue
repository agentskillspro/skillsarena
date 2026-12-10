<script setup lang="ts">
import { ref } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import type { Run } from '@/lib/api'
import RunResult from '@/components/RunResult.vue'

const route = useRoute()
const run = ref<Run | null>(null)
</script>

<template>
  <div class="mx-auto max-w-4xl space-y-6">
    <header>
      <p class="text-sm text-muted-foreground">Run · {{ run?.kind }}</p>
      <h1 class="text-2xl font-bold">{{ run?.challenge_title ?? run?.challenge_id ?? '…' }}</h1>
      <RouterLink v-if="run" :to="`/play/${run.challenge_id}`" class="text-sm text-primary hover:underline">Play this challenge again</RouterLink>
    </header>
    <RunResult :run-id="String(route.params.id)" @done="(r) => (run = r)" />
    <details v-if="run" class="rounded-xl border bg-card p-4">
      <summary class="cursor-pointer text-sm font-medium">The skill that ran</summary>
      <pre class="mt-3 overflow-auto whitespace-pre-wrap font-mono text-xs">{{ run.skill_md }}</pre>
    </details>
  </div>
</template>
