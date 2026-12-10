<script setup lang="ts">
import { ref } from 'vue'
import { useRoute } from 'vue-router'
import { Terminal, CheckCircle2 } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { useSession } from '@/stores/session'

const route = useRoute()
const session = useSession()
const code = ref((route.query.code as string) || '')
const pending = ref<{ client: string; expires_at: string } | null>(null)
const decided = ref<'approved' | 'denied' | null>(null)
const error = ref('')

async function check() {
  error.value = ''
  pending.value = null
  try {
    pending.value = await api.get(`/v1/auth/device/pending?user_code=${encodeURIComponent(code.value)}`)
  } catch (e) {
    error.value = (e as Error).message
  }
}

async function decide(approve: boolean) {
  try {
    const r = await api.post('/v1/auth/device/approve', { user_code: code.value, approve })
    decided.value = r.status
  } catch (e) {
    error.value = (e as Error).message
  }
}
</script>

<template>
  <div class="mx-auto mt-8 max-w-md rounded-2xl border bg-card p-8">
    <div class="mb-5 flex items-center gap-3">
      <Terminal class="h-6 w-6 text-primary" />
      <h1 class="text-xl font-semibold">Connect the skillsarena CLI</h1>
    </div>
    <div v-if="decided" class="space-y-2 text-center">
      <CheckCircle2 class="mx-auto h-10 w-10" :class="decided === 'approved' ? 'text-success' : 'text-muted-foreground'" />
      <p class="font-medium">{{ decided === 'approved' ? 'Done. Head back to your terminal.' : 'Denied. The terminal will stop waiting.' }}</p>
    </div>
    <template v-else>
      <p class="mb-4 text-sm text-muted-foreground">Enter the code your terminal shows. Approving gives the CLI an API key for <b>@{{ session.me?.handle }}</b>.</p>
      <form class="flex gap-2" @submit.prevent="check">
        <input v-model="code" class="flex-1 rounded-lg border bg-background px-3 py-2 font-mono uppercase tracking-widest" placeholder="ABCD-2345" aria-label="Device code" autofocus />
        <button class="rounded-lg border px-4 py-2 text-sm hover:bg-accent">Check</button>
      </form>
      <p v-if="error" class="mt-3 text-sm text-destructive">{{ error }}</p>
      <div v-if="pending" class="mt-5 rounded-lg border bg-background p-4 text-sm">
        <p><b>{{ pending.client }}</b> wants to act as you on this arena.</p>
        <div class="mt-4 flex gap-2">
          <button class="flex-1 rounded-lg bg-primary px-4 py-2 font-semibold text-primary-foreground" @click="decide(true)">Approve</button>
          <button class="flex-1 rounded-lg border px-4 py-2 hover:bg-accent" @click="decide(false)">Deny</button>
        </div>
      </div>
    </template>
  </div>
</template>
