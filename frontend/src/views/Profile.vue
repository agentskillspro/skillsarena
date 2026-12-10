<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { Package, KeyRound, Trash2 } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago } from '@/lib/format'
import { useSession } from '@/stores/session'
import { useToasts } from '@/stores/toast'
import TierBadge from '@/components/TierBadge.vue'

const route = useRoute()
const session = useSession()
const toasts = useToasts()
const p = ref<any>(null)
const keys = ref<any[]>([])
const newKey = ref('')
const minted = ref('')
const handle = ref('')
const isMe = computed(() => !route.params.handle || route.params.handle === session.me?.handle)

async function load() {
  p.value = isMe.value ? await api.get('/v1/me') : await api.get(`/v1/users/${route.params.handle}`)
  handle.value = p.value.handle
  if (isMe.value && !session.solo) keys.value = (await api.get('/v1/auth/keys')).keys
}
onMounted(load)
watch(() => route.fullPath, load)

async function saveHandle() {
  try {
    await api.patch('/v1/me', { handle: handle.value })
    await session.refreshMe()
    toasts.push('Handle updated', 'success')
    await load()
  } catch (e) {
    toasts.error(e)
  }
}

async function mint() {
  try {
    const r = await api.post('/v1/auth/keys', { name: newKey.value || 'ci' })
    minted.value = r.token
    newKey.value = ''
    await load()
  } catch (e) {
    toasts.error(e)
  }
}

async function revoke(id: string) {
  await api.del(`/v1/auth/keys/${id}`)
  await load()
}
</script>

<template>
  <div v-if="p" class="mx-auto max-w-4xl space-y-6">
    <header class="flex flex-wrap items-center gap-4">
      <span class="grid h-16 w-16 place-items-center rounded-2xl bg-gradient-to-br from-arena-400 to-arena-700 text-2xl font-bold text-arena-50">{{ p.handle.slice(0, 1).toUpperCase() }}</span>
      <div>
        <h1 class="text-3xl font-bold tracking-tight">@{{ p.handle }}</h1>
        <p class="text-sm text-muted-foreground">{{ p.display_name ?? '' }} <span v-if="p.email">· {{ p.email }}</span> · joined {{ ago(p.joined) }}<span v-if="p.role === 'admin'"> · admin</span></p>
      </div>
    </header>

    <section class="grid gap-4 sm:grid-cols-4">
      <div v-for="(r, arena) in p.ratings" :key="arena" class="rounded-xl border bg-card p-4">
        <p class="text-xs text-muted-foreground">{{ arena === 'live' ? 'Head-to-head' : 'Ladder' }}</p>
        <p class="text-2xl font-bold tabular-nums">{{ r.rating }}</p>
        <TierBadge :tier="r.tier" />
      </div>
      <div class="rounded-xl border bg-card p-4"><p class="text-xs text-muted-foreground">Coach XP</p><p class="text-2xl font-bold tabular-nums text-primary">{{ p.xp }}</p></div>
      <div class="rounded-xl border bg-card p-4"><p class="text-xs text-muted-foreground">Best score</p><p class="text-2xl font-bold tabular-nums">{{ p.stats.best_points ?? '–' }}</p><p class="text-xs text-muted-foreground">{{ p.stats.challenges }} challenge{{ p.stats.challenges === 1 ? '' : 's' }}</p></div>
    </section>

    <section class="rounded-xl border bg-card p-5">
      <h2 class="mb-3 font-semibold">Published skills</h2>
      <ul v-if="p.skills.length" class="space-y-2 text-sm">
        <li v-for="s in p.skills" :key="s.ref">
          <RouterLink :to="`/skills/${p.handle}/${s.name}`" class="flex items-start gap-2 hover:text-primary"><Package class="mt-0.5 h-4 w-4 text-muted-foreground" /><span><b>{{ s.ref }}</b> <span class="text-xs text-muted-foreground">{{ s.version }} · {{ s.visibility }}</span><br /><span class="text-muted-foreground">{{ s.description }}</span></span></RouterLink>
        </li>
      </ul>
      <p v-else class="text-sm text-muted-foreground">None yet.</p>
    </section>

    <template v-if="isMe && !session.solo">
      <section class="rounded-xl border bg-card p-5">
        <h2 class="mb-1 font-semibold">Handle</h2>
        <p class="mb-3 text-sm text-muted-foreground">{{ p.handle_locked ? 'Your handle is part of your published skills’ names, so it can’t change now.' : 'You can change it until you publish your first skill.' }}</p>
        <form v-if="!p.handle_locked" class="flex gap-2" @submit.prevent="saveHandle">
          <span class="self-center text-muted-foreground">@</span>
          <input v-model="handle" class="rounded-md border bg-background px-3 py-1.5 text-sm" aria-label="Handle" />
          <button class="rounded-md border px-3 text-sm hover:bg-accent">Save</button>
        </form>
      </section>
      <section class="rounded-xl border bg-card p-5">
        <h2 class="mb-1 flex items-center gap-2 font-semibold"><KeyRound class="h-4 w-4" /> API keys</h2>
        <p class="mb-3 text-sm text-muted-foreground">For CI. For your own terminal, <code class="kbd">skillsarena login</code> is easier.</p>
        <p v-if="minted" class="mb-3 break-all rounded-md border border-primary/40 bg-primary/5 p-3 font-mono text-xs">{{ minted }} <span class="block font-sans text-muted-foreground">Copy it now; it won't be shown again.</span></p>
        <ul class="mb-3 divide-y text-sm">
          <li v-for="k in keys" :key="k.id" class="flex items-center justify-between py-2"><span>{{ k.name }} <span class="text-xs text-muted-foreground">· created {{ ago(k.created_at) }}<span v-if="k.last_used_at"> · used {{ ago(k.last_used_at) }}</span></span></span><button class="text-muted-foreground hover:text-destructive" aria-label="Revoke" @click="revoke(k.id)"><Trash2 class="h-4 w-4" /></button></li>
        </ul>
        <form class="flex gap-2" @submit.prevent="mint">
          <input v-model="newKey" class="rounded-md border bg-background px-3 py-1.5 text-sm" placeholder="key name, e.g. github-actions" aria-label="Key name" />
          <button class="rounded-md border px-3 text-sm hover:bg-accent">Create key</button>
        </form>
      </section>
    </template>
  </div>
</template>
