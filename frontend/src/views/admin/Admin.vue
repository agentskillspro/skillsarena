<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RefreshCw, AlertTriangle } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { ago } from '@/lib/format'
import { useSession } from '@/stores/session'
import { useToasts } from '@/stores/toast'

const session = useSession()
const toasts = useToasts()
const overview = ref<any>(null)
const users = ref<any[]>([])
const challenges = ref<any>(null)

async function load() {
  const [o, u, c] = await Promise.all([api.get('/v1/admin/overview'), api.get('/v1/admin/users'), api.get('/v1/admin/challenges')])
  overview.value = o
  users.value = u.users
  challenges.value = c
}
onMounted(load)

async function reload() {
  try {
    const r = await api.post('/v1/admin/challenges/reload')
    toasts.push(`Loaded ${r.loaded} challenges${r.problems ? `, ${r.problems} with problems` : ''}`, r.problems ? 'error' : 'success')
    await load()
  } catch (e) {
    toasts.error(e)
  }
}

async function update(id: string, body: any) {
  try {
    await api.patch(`/v1/admin/users/${id}`, body)
    await load()
  } catch (e) {
    toasts.error(e)
  }
}
</script>

<template>
  <div v-if="overview" class="space-y-6">
    <h1 class="text-3xl font-bold tracking-tight">Admin</h1>
    <section class="grid gap-4 sm:grid-cols-3 lg:grid-cols-6">
      <div v-for="[label, value] in [['People', overview.users], ['Skills', overview.skills], ['Runs today', overview.runs_today], ['In queue', overview.queued], ['Tokens today', overview.tokens_today.toLocaleString()], ['Challenges', overview.challenges]]" :key="label" class="rounded-xl border bg-card p-4">
        <p class="text-xs text-muted-foreground">{{ label }}</p>
        <p class="text-2xl font-bold tabular-nums">{{ value }}</p>
      </div>
    </section>
    <p v-if="overview.budget_per_day" class="text-sm text-muted-foreground">Daily budget: {{ overview.tokens_today.toLocaleString() }} / {{ overview.budget_per_day.toLocaleString() }} tokens</p>
    <section v-if="overview.notes.length" class="rounded-xl border border-warning/40 bg-[hsl(var(--warning))]/10 p-4 text-sm">
      <p v-for="n in overview.notes" :key="n" class="flex gap-2"><AlertTriangle class="mt-0.5 h-4 w-4 shrink-0 text-warning" />{{ n }}</p>
    </section>

    <section class="rounded-xl border bg-card p-5">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="font-semibold">Challenge packs</h2>
        <button class="inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm hover:bg-accent" @click="reload"><RefreshCw class="h-4 w-4" /> Reload from disk</button>
      </div>
      <p class="mb-3 text-xs text-muted-foreground">Built-in pack {{ challenges.builtin ? 'on' : 'off' }} · folders: <span class="font-mono">{{ challenges.dirs.join(', ') || 'none (set SKILLSARENA_CHALLENGE_DIRS)' }}</span></p>
      <ul class="space-y-2 text-sm">
        <li v-for="e in challenges.load_errors" :key="e.pack + e.challenge" class="text-destructive">{{ e.pack }}/{{ e.challenge }}: {{ e.error }}</li>
        <li v-for="r in challenges.reports.filter((r: any) => r.errors.length || r.warnings.length)" :key="r.id">
          <p class="font-mono text-xs">{{ r.id }}</p>
          <p v-for="e in r.errors" :key="e.at + e.message" class="pl-4 text-xs text-destructive">{{ e.at }}: {{ e.message }}</p>
          <p v-for="w in r.warnings" :key="w.at + w.message" class="pl-4 text-xs text-muted-foreground">{{ w.at }}: {{ w.message }}</p>
        </li>
      </ul>
    </section>

    <section class="overflow-hidden rounded-xl border bg-card">
      <h2 class="border-b px-5 py-3 font-semibold">People</h2>
      <table class="w-full text-sm">
        <thead class="bg-muted/40 text-left text-xs text-muted-foreground"><tr><th class="px-4 py-2">Handle</th><th class="px-4 py-2">Email</th><th class="px-4 py-2">Role</th><th class="px-4 py-2 text-right">Runs</th><th class="px-4 py-2 text-right">Skills</th><th class="px-4 py-2">Last seen</th><th class="px-4 py-2"></th></tr></thead>
        <tbody>
          <tr v-for="u in users" :key="u.id" class="border-t" :class="{ 'opacity-50': u.disabled }">
            <td class="px-4 py-2">@{{ u.handle }}</td>
            <td class="px-4 py-2 text-muted-foreground">{{ u.email }}</td>
            <td class="px-4 py-2">
              <select :value="u.role" class="rounded border bg-background px-1 py-0.5 text-xs" :disabled="u.id === session.me?.id" :aria-label="`Role for ${u.handle}`" @change="update(u.id, { role: ($event.target as HTMLSelectElement).value })">
                <option value="member">member</option><option value="admin">admin</option>
              </select>
            </td>
            <td class="px-4 py-2 text-right tabular-nums">{{ u.runs }}</td>
            <td class="px-4 py-2 text-right tabular-nums">{{ u.skills }}</td>
            <td class="px-4 py-2 text-xs text-muted-foreground">{{ ago(u.last_seen_at) }}</td>
            <td class="px-4 py-2 text-right"><button v-if="u.id !== session.me?.id" class="text-xs text-muted-foreground hover:text-destructive" @click="update(u.id, { disabled: !u.disabled })">{{ u.disabled ? 'Enable' : 'Disable' }}</button></td>
          </tr>
        </tbody>
      </table>
    </section>
  </div>
</template>
