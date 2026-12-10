<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Swords, Ghost, Lock, Loader2, Trophy } from 'lucide-vue-next'
import { api, type ChallengeView } from '@/lib/api'
import { useToasts } from '@/stores/toast'
import ChallengeBrief from '@/components/ChallengeBrief.vue'
import SkillEditor from '@/components/SkillEditor.vue'
import RunResult from '@/components/RunResult.vue'

type Phase = 'idle' | 'queued' | 'match' | 'ended'
const toasts = useToasts()
const overview = ref<any>(null)
const phase = ref<Phase>('idle')
const ws = ref<WebSocket | null>(null)
const match = ref<{ match_id: string; challenge: ChallengeView; opponent: { handle: string; ghost: boolean }; ends_at_ms: number } | null>(null)
const skillMd = ref('')
const runId = ref<string | null>(null)
const myBest = ref(0)
const opp = ref({ attempts: 0, best: 0 })
const ended = ref<any>(null)
const now = ref(Date.now())
const ghostAfter = ref(20)
let tick: ReturnType<typeof setInterval> | undefined

onMounted(async () => {
  overview.value = await api.get('/v1/live')
  tick = setInterval(() => (now.value = Date.now()), 250)
})
onBeforeUnmount(() => {
  clearInterval(tick)
  ws.value?.close()
})

function connect(): Promise<WebSocket> {
  return new Promise((resolve, reject) => {
    if (ws.value && ws.value.readyState === WebSocket.OPEN) return resolve(ws.value)
    const proto = location.protocol === 'https:' ? 'wss' : 'ws'
    const s = new WebSocket(`${proto}://${location.host}/v1/live/ws`)
    s.onopen = () => resolve(s)
    s.onerror = () => reject(new Error("Couldn't connect to the arena"))
    s.onclose = () => {
      if (phase.value === 'queued' || phase.value === 'match') toasts.push('Connection lost. Rejoin to continue.', 'error')
      ws.value = null
    }
    s.onmessage = (ev) => handle(JSON.parse(ev.data))
    ws.value = s
  })
}

function handle(m: any) {
  switch (m.type) {
    case 'queued':
      phase.value = 'queued'
      ghostAfter.value = m.ghost_after_secs
      break
    case 'match_found':
      match.value = m
      skillMd.value = m.challenge.starter ?? ''
      myBest.value = m.your_best ?? 0
      opp.value = { attempts: 0, best: 0 }
      runId.value = null
      phase.value = 'match'
      break
    case 'run_started':
      runId.value = m.run_id
      break
    case 'run_result':
      if (m.outcome === 'scored') myBest.value = Math.max(myBest.value, m.points ?? 0)
      break
    case 'opponent_progress':
      opp.value = { attempts: m.attempts, best: m.best }
      break
    case 'match_ended':
      ended.value = m
      phase.value = 'ended'
      api.get('/v1/live').then((o) => (overview.value = o))
      break
    case 'no_opponent':
      phase.value = 'idle'
      toasts.push(m.message)
      break
    case 'error':
      toasts.push(m.message, 'error')
      break
  }
}

async function join() {
  ended.value = null
  const s = await connect()
  s.send(JSON.stringify({ type: 'join_queue', ghost_ok: true }))
}
function leaveQueue() {
  ws.value?.send(JSON.stringify({ type: 'leave_queue' }))
  phase.value = 'idle'
}
function submit() {
  ws.value?.send(JSON.stringify({ type: 'submit', skill_md: skillMd.value }))
}
function lockIn() {
  ws.value?.send(JSON.stringify({ type: 'lock_in' }))
}

const remaining = computed(() => (match.value ? Math.max(0, Math.round((match.value.ends_at_ms - now.value) / 1000)) : 0))
const clock = computed(() => `${Math.floor(remaining.value / 60)}:${String(remaining.value % 60).padStart(2, '0')}`)
</script>

<template>
  <div>
    <header class="mb-6">
      <p class="flex items-center gap-2 text-sm font-medium text-primary"><Swords class="h-4 w-4" /> Head-to-head</p>
      <h1 class="text-3xl font-bold tracking-tight">Same challenge. Same clock. Best skill wins.</h1>
      <p class="mt-1 text-sm text-muted-foreground">You both get {{ overview?.minutes ?? 10 }} minutes. Submit as often as you like; your best run counts. Nobody around? You'll face a ghost: a colleague's best run.</p>
    </header>

    <div v-if="phase === 'idle' || phase === 'queued' || phase === 'ended'" class="grid gap-6 lg:grid-cols-[1fr_22rem]">
      <section class="rounded-2xl border bg-card p-8 text-center">
        <template v-if="phase === 'ended' && ended">
          <Trophy class="mx-auto h-12 w-12" :class="ended.result === 'won' ? 'text-primary' : 'text-muted-foreground'" />
          <p class="mt-3 text-3xl font-bold">{{ ended.result === 'won' ? 'You won' : ended.result === 'draw' ? 'A draw' : 'You lost' }}</p>
          <p class="mt-2 text-muted-foreground">{{ ended.your_best }} vs {{ ended.opponent_best }}<span v-if="ended.rated"> · rating {{ ended.rating_delta >= 0 ? '+' : '' }}{{ ended.rating_delta }}</span><span v-else> · unrated</span></p>
        </template>
        <template v-else-if="phase === 'queued'">
          <Loader2 class="mx-auto h-10 w-10 animate-spin text-primary" />
          <p class="mt-3 font-medium">Looking for an opponent…</p>
          <p class="text-sm text-muted-foreground">A ghost steps in after {{ ghostAfter }} seconds.</p>
          <button class="mt-4 rounded-lg border px-4 py-2 text-sm hover:bg-accent" @click="leaveQueue">Cancel</button>
        </template>
        <template v-else>
          <Swords class="mx-auto h-12 w-12 text-primary" />
          <p class="mt-3 text-muted-foreground">{{ overview?.queue ? `${overview.queue} waiting` : 'Nobody waiting right now' }} · {{ overview?.active_matches ?? 0 }} match{{ overview?.active_matches === 1 ? '' : 'es' }} in progress</p>
        </template>
        <button v-if="phase !== 'queued'" class="mt-6 inline-flex items-center gap-2 rounded-lg bg-primary px-6 py-3 font-semibold text-primary-foreground hover:bg-primary/90" @click="join">
          {{ phase === 'ended' ? 'Play again' : 'Find a match' }}
        </button>
      </section>
      <section class="rounded-xl border bg-card p-5">
        <h2 class="mb-3 font-semibold">Head-to-head ratings</h2>
        <ol v-if="overview?.leaderboard.length" class="space-y-1 text-sm">
          <li v-for="(r, i) in overview.leaderboard.slice(0, 10)" :key="r.handle" class="flex justify-between"><span><span class="mr-2 text-muted-foreground">{{ Number(i) + 1 }}</span>@{{ r.handle }}</span><b class="tabular-nums">{{ r.rating }}</b></li>
        </ol>
        <p v-else class="text-sm text-muted-foreground">No rated matches yet.</p>
      </section>
    </div>

    <div v-else-if="match" class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-4 rounded-2xl border bg-card px-5 py-4">
        <div class="flex items-center gap-6">
          <div><p class="text-xs text-muted-foreground">You</p><p class="text-2xl font-bold tabular-nums text-primary">{{ myBest }}</p></div>
          <span class="text-muted-foreground">vs</span>
          <div>
            <p class="flex items-center gap-1 text-xs text-muted-foreground"><Ghost v-if="match.opponent.ghost" class="h-3 w-3" />{{ match.opponent.handle.startsWith('@') ? match.opponent.handle : '@' + match.opponent.handle }}</p>
            <p class="text-2xl font-bold tabular-nums">{{ match.opponent.ghost ? '???' : opp.best }}</p>
            <p v-if="!match.opponent.ghost" class="text-[11px] text-muted-foreground">{{ opp.attempts }} attempt{{ opp.attempts === 1 ? '' : 's' }}</p>
          </div>
        </div>
        <p class="font-mono text-4xl font-bold tabular-nums" :class="remaining < 60 ? 'text-destructive' : ''" aria-live="off">{{ clock }}</p>
        <button class="inline-flex items-center gap-2 rounded-lg border px-4 py-2 text-sm hover:bg-accent" @click="lockIn"><Lock class="h-4 w-4" /> Lock in</button>
      </div>
      <div class="grid gap-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
        <ChallengeBrief :challenge="match.challenge" />
        <div class="space-y-4">
          <SkillEditor v-model="skillMd" :challenge-id="match.challenge.id" :budget="match.challenge.budget.skill_tokens" @submit="submit" />
          <button class="rounded-lg bg-primary px-5 py-2.5 text-sm font-semibold text-primary-foreground" @click="submit">Submit</button>
          <RunResult v-if="runId" :run-id="runId" compact />
        </div>
      </div>
    </div>
  </div>
</template>
