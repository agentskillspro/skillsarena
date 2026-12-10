<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { ChevronLeft, Medal } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago, pct } from '@/lib/format'

const route = useRoute()
const s = ref<any>(null)
onMounted(async () => {
  s.value = await api.get(`/v1/showdown/${route.params.suite}`)
})
const medal = ['text-yellow-400', 'text-zinc-300', 'text-amber-700']
function link(ref: string) {
  const [h, n] = ref.slice(1).split('/')
  return `/skills/${h}/${n}`
}
</script>

<template>
  <div v-if="s">
    <RouterLink to="/showdown" class="mb-4 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ChevronLeft class="h-4 w-4" /> Showdown</RouterLink>
    <h1 class="text-3xl font-bold tracking-tight">{{ s.title }}</h1>
    <p class="mt-1 max-w-2xl text-sm text-muted-foreground">{{ s.description }}</p>
    <p class="mt-2 text-xs text-muted-foreground">Challenges: <RouterLink v-for="c in s.challenges" :key="c" :to="`/play/${c}`" class="mr-2 font-mono hover:text-primary">{{ c }}</RouterLink></p>

    <div class="mt-6 grid gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
      <section class="overflow-hidden rounded-xl border bg-card">
        <table class="w-full text-sm">
          <thead class="border-b bg-muted/40 text-left text-xs text-muted-foreground">
            <tr><th class="px-4 py-2">#</th><th class="px-4 py-2">Skill</th><th class="px-4 py-2 text-right">Rating</th><th class="px-4 py-2 text-right">Score</th><th class="hidden px-4 py-2 text-right sm:table-cell">W-L-D</th><th class="hidden px-4 py-2 text-right md:table-cell">Tokens</th></tr>
          </thead>
          <tbody>
            <tr v-for="e in s.leaderboard" :key="e.ref" class="border-b last:border-0">
              <td class="px-4 py-3 tabular-nums"><Medal v-if="e.rank && e.rank <= 3" class="h-4 w-4" :class="medal[e.rank - 1]" /><span v-else class="text-muted-foreground">{{ e.rank ?? '…' }}</span></td>
              <td class="px-4 py-3"><RouterLink :to="link(e.ref)" class="font-medium hover:text-primary">{{ e.ref }}</RouterLink> <span class="font-mono text-xs text-muted-foreground">{{ e.version }}</span><span v-if="e.status !== 'scored'" class="ml-2 text-xs text-muted-foreground">{{ e.status === 'pending' ? 'running…' : 'void' }}</span></td>
              <td class="px-4 py-3 text-right font-semibold tabular-nums">{{ e.rating }}</td>
              <td class="px-4 py-3 text-right tabular-nums">{{ e.score != null ? pct(e.score) : '–' }}</td>
              <td class="hidden px-4 py-3 text-right tabular-nums text-muted-foreground sm:table-cell">{{ e.wins }}-{{ e.losses }}-{{ e.draws }}</td>
              <td class="hidden px-4 py-3 text-right tabular-nums text-muted-foreground md:table-cell">{{ e.skill_tokens }}</td>
            </tr>
            <tr v-if="!s.leaderboard.length"><td colspan="6" class="px-4 py-8 text-center text-muted-foreground">No skills entered yet. Publish one named after this challenge, or enter one from its page.</td></tr>
          </tbody>
        </table>
      </section>
      <section class="rounded-xl border bg-card p-5">
        <h2 class="mb-3 font-semibold">Recent games</h2>
        <ul v-if="s.matches.length" class="space-y-3 text-xs">
          <li v-for="m in s.matches" :key="m.at + m.a + m.b">
            <p><b :class="m.outcome === 'a' ? 'text-primary' : ''">{{ m.a }}</b> <span class="text-muted-foreground">{{ pct(m.a_score) }}</span> vs <b :class="m.outcome === 'b' ? 'text-primary' : ''">{{ m.b }}</b> <span class="text-muted-foreground">{{ pct(m.b_score) }}</span></p>
            <p class="text-muted-foreground">{{ m.outcome === 'draw' ? 'draw' : 'win' }} · {{ m.a_delta >= 0 ? '+' : '' }}{{ m.a_delta }} / {{ m.b_delta >= 0 ? '+' : '' }}{{ m.b_delta }} · {{ ago(m.at) }}</p>
          </li>
        </ul>
        <p v-else class="text-sm text-muted-foreground">Games happen when a second skill enters.</p>
      </section>
    </div>
  </div>
</template>
