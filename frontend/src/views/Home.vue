<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { CalendarDays, TrendingUp, Swords, GraduationCap, Trophy, ArrowRight, Package } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago, firstParagraph } from '@/lib/format'
import { useSession } from '@/stores/session'
import TierBadge from '@/components/TierBadge.vue'

const session = useSession()
const daily = ref<any>(null)
const runs = ref<any[]>([])
const skills = ref<any[]>([])

onMounted(async () => {
  const [d, r, s] = await Promise.allSettled([api.get('/v1/daily'), api.get('/v1/runs'), api.get('/v1/skills')])
  if (d.status === 'fulfilled') daily.value = d.value
  if (r.status === 'fulfilled') runs.value = r.value.runs.slice(0, 6)
  if (s.status === 'fulfilled') skills.value = s.value.skills.slice(0, 4)
})

const modes = [
  { to: '/daily', icon: CalendarDays, title: 'Daily', text: 'One challenge for everyone today. Five attempts, one leaderboard.' },
  { to: '/ladder', icon: TrendingUp, title: 'Ladder', text: 'Rated challenges matched to your level. Climb the tiers.' },
  { to: '/live', icon: Swords, title: 'Head-to-head', text: 'Same challenge, same clock as a colleague. Best skill wins.' },
  { to: '/coach', icon: GraduationCap, title: 'Coach', text: 'Practice that finds your weak spots, with hints when you need them.' },
  { to: '/showdown', icon: Trophy, title: 'Showdown', text: 'Published skills compete. Find out which one is actually best.' },
]
</script>

<template>
  <div class="space-y-10">
    <section class="glow rounded-3xl border px-6 pb-8 pt-10 sm:px-10">
      <p class="text-sm font-medium text-primary">{{ session.solo ? 'Solo arena' : session.instance?.name }}</p>
      <h1 class="mt-2 max-w-3xl text-4xl font-bold tracking-tight sm:text-5xl">
        Write better agent skills, <span class="bg-gradient-to-r from-arena-300 to-arena-600 bg-clip-text text-transparent">and prove it.</span>
      </h1>
      <p class="mt-4 max-w-2xl text-lg text-muted-foreground">
        Every challenge runs your SKILL.md against real tasks and scores what comes back. Practise, compete with colleagues, and publish the skills that win.
      </p>
      <div v-if="session.me" class="mt-6 flex flex-wrap items-center gap-3 text-sm">
        <span class="text-muted-foreground">@{{ session.me.handle }}</span>
        <TierBadge v-if="session.me.ratings.ladder" :tier="session.me.ratings.ladder.tier" :rating="session.me.ratings.ladder.rating" />
        <span v-if="session.me.xp" class="rounded-full bg-muted px-2.5 py-0.5 text-xs">{{ session.me.xp }} XP</span>
      </div>
    </section>

    <section v-if="daily" class="grid gap-6 rounded-2xl border bg-card p-6 md:grid-cols-[1fr_auto]">
      <div>
        <p class="text-xs font-semibold uppercase tracking-wide text-primary">Today's Daily · {{ daily.day }}</p>
        <h2 class="mt-1 text-2xl font-semibold">{{ daily.challenge.title }}</h2>
        <p class="mt-2 max-w-2xl text-sm text-muted-foreground">{{ firstParagraph(daily.challenge.brief) }}</p>
        <RouterLink to="/daily" class="mt-4 inline-flex items-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground hover:bg-primary/90">
          {{ daily.me?.attempts ? `Improve your ${daily.me.best ?? 0}` : 'Play today' }} <ArrowRight class="h-4 w-4" />
        </RouterLink>
      </div>
      <div class="min-w-[16rem]">
        <p class="mb-2 text-xs uppercase tracking-wide text-muted-foreground">Leaders</p>
        <ol v-if="daily.leaderboard.length" class="space-y-1 text-sm">
          <li v-for="r in daily.leaderboard.slice(0, 5)" :key="r.handle" class="flex justify-between gap-6">
            <span><span class="mr-2 tabular-nums text-muted-foreground">{{ r.rank }}</span>@{{ r.handle }}</span><span class="font-semibold tabular-nums">{{ r.best }}</span>
          </li>
        </ol>
        <p v-else class="text-sm text-muted-foreground">Nobody yet. Be first.</p>
      </div>
    </section>

    <section>
      <h2 class="mb-4 text-lg font-semibold">Ways to play</h2>
      <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
        <RouterLink v-for="m in modes" :key="m.to" :to="m.to" class="group rounded-xl border bg-card p-5 transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-lg">
          <component :is="m.icon" class="h-6 w-6 text-primary" />
          <h3 class="mt-3 font-semibold">{{ m.title }}</h3>
          <p class="mt-1 text-sm text-muted-foreground">{{ m.text }}</p>
        </RouterLink>
      </div>
    </section>

    <div class="grid gap-6 lg:grid-cols-2">
      <section class="rounded-xl border bg-card p-5">
        <div class="mb-3 flex items-center justify-between">
          <h2 class="font-semibold">Your recent runs</h2>
          <RouterLink to="/challenges" class="text-sm text-primary hover:underline">All challenges</RouterLink>
        </div>
        <ul v-if="runs.length" class="divide-y text-sm">
          <li v-for="r in runs" :key="r.id">
            <RouterLink :to="`/runs/${r.id}`" class="flex items-center justify-between py-2 hover:text-primary">
              <span>{{ r.challenge_id }} <span class="text-xs text-muted-foreground">· {{ r.kind }}</span></span>
              <span class="flex items-center gap-3"><span class="text-xs text-muted-foreground">{{ ago(r.created_at) }}</span><b class="tabular-nums">{{ r.outcome === 'scored' ? r.points : r.outcome ?? r.status }}</b></span>
            </RouterLink>
          </li>
        </ul>
        <p v-else class="text-sm text-muted-foreground">No runs yet. Today's Daily is a good start.</p>
      </section>
      <section class="rounded-xl border bg-card p-5">
        <div class="mb-3 flex items-center justify-between">
          <h2 class="font-semibold">Recently published</h2>
          <RouterLink to="/skills" class="text-sm text-primary hover:underline">Browse skills</RouterLink>
        </div>
        <ul v-if="skills.length" class="space-y-3 text-sm">
          <li v-for="s in skills" :key="s.ref">
            <RouterLink :to="`/skills/${s.handle}/${s.name}`" class="flex items-start gap-3 hover:text-primary">
              <Package class="mt-0.5 h-4 w-4 text-muted-foreground" />
              <span><span class="font-medium">{{ s.ref }}</span> <span class="text-xs text-muted-foreground">{{ s.version }}</span><br /><span class="line-clamp-1 text-muted-foreground">{{ s.description }}</span></span>
            </RouterLink>
          </li>
        </ul>
        <p v-else class="text-sm text-muted-foreground">Nothing published yet. <RouterLink to="/publish" class="text-primary hover:underline">Publish the first skill.</RouterLink></p>
      </section>
    </div>
  </div>
</template>
