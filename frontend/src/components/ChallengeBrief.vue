<script setup lang="ts">
import { computed } from 'vue'
import { EyeOff, FileText } from 'lucide-vue-next'
import type { ChallengeView } from '@/lib/api'
import { renderMarkdown } from '@/lib/markdown'
import { competencyLabel } from '@/lib/format'
import DifficultyDots from './DifficultyDots.vue'

const props = defineProps<{ challenge: ChallengeView }>()
const html = computed(() => renderMarkdown(props.challenge.brief))
</script>

<template>
  <section class="rounded-xl border bg-card p-5" aria-label="Challenge brief">
    <div class="mb-3 flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
      <DifficultyDots :level="challenge.difficulty" />
      <span>{{ challenge.id }}</span>
      <span v-for="c in challenge.competencies" :key="c" class="rounded-full bg-muted px-2 py-0.5">{{ competencyLabel(c) }}</span>
    </div>
    <div class="prose-brief" v-html="html" />

    <h3 class="mb-2 mt-6 text-sm font-semibold uppercase tracking-wide text-muted-foreground">Tasks your skill will face</h3>
    <ol class="space-y-2">
      <li v-for="(t, i) in challenge.tasks" :key="t.id" class="rounded-lg border bg-background/50 p-3 text-sm">
        <div class="mb-1 flex items-center gap-2 text-xs text-muted-foreground">
          <span class="font-mono">{{ i + 1 }}. {{ t.id }}</span>
          <span v-for="f in t.files" :key="f" class="inline-flex items-center gap-1 rounded bg-muted px-1.5 py-0.5 font-mono"><FileText class="h-3 w-3" />{{ f.split('/').pop() }}</span>
        </div>
        <p class="whitespace-pre-wrap">{{ t.prompt }}</p>
      </li>
      <li v-if="challenge.hidden_tasks" class="flex items-center gap-2 rounded-lg border border-dashed p-3 text-sm text-muted-foreground">
        <EyeOff class="h-4 w-4" />
        {{ challenge.hidden_tasks }} hidden task{{ challenge.hidden_tasks > 1 ? 's' : '' }}: you'll see pass or fail, not the details, so skills generalise.
      </li>
    </ol>
    <p class="mt-4 text-xs text-muted-foreground">Budget: {{ challenge.budget.skill_tokens.toLocaleString() }} skill tokens · {{ challenge.budget.run_tokens.toLocaleString() }} run tokens</p>
  </section>
</template>
