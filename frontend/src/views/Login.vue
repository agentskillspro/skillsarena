<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Building2, ExternalLink, Loader2, Swords } from 'lucide-vue-next'
import { api, ApiError } from '@/lib/api'
import { useSession } from '@/stores/session'

const session = useSession()
const route = useRoute()
const router = useRouter()
const next = computed(() => (route.query.next as string) || '/')
const origin = window.location.origin
const error = ref((route.query.error as string) || '')
const asp = ref<{ login_id: string; user_code: string; verification_uri: string; interval: number } | null>(null)
let timer: ReturnType<typeof setTimeout> | undefined

function sso(start: string) {
  window.location.href = `${start}?next=${encodeURIComponent(next.value)}`
}

async function startAsp() {
  error.value = ''
  try {
    asp.value = await api.post('/v1/auth/asp/start')
    poll()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function poll() {
  if (!asp.value) return
  try {
    await api.post('/v1/auth/asp/poll', { login_id: asp.value.login_id })
    await session.load()
    router.replace(next.value)
    return
  } catch (e) {
    if (e instanceof ApiError && (e.status === 428 || e.status === 429)) {
      timer = setTimeout(poll, (asp.value.interval || 5) * 1000 + (e.status === 429 ? 5000 : 0))
      return
    }
    error.value = e instanceof ApiError && e.status === 403 ? 'The sign-in was denied.' : e instanceof ApiError && e.status === 410 ? 'The code expired. Start again.' : (e as Error).message
    asp.value = null
  }
}
onBeforeUnmount(() => clearTimeout(timer))
</script>

<template>
  <div class="mx-auto mt-8 max-w-md">
    <div class="rounded-2xl border bg-card p-8 shadow-sm">
      <div class="mb-6 flex items-center gap-3">
        <span class="grid h-10 w-10 place-items-center rounded-xl bg-gradient-to-br from-arena-400 to-arena-600 text-arena-900"><Swords class="h-5 w-5" /></span>
        <div>
          <h1 class="text-xl font-semibold">Sign in to {{ session.instance?.name ?? 'skillsarena' }}</h1>
          <p class="text-sm text-muted-foreground">Your account is created the first time you sign in.</p>
        </div>
      </div>

      <p v-if="error" class="mb-4 rounded-lg border border-destructive/40 bg-destructive/10 p-3 text-sm" role="alert">{{ error }}</p>

      <div v-if="!asp" class="space-y-3">
        <button
          v-for="p in session.instance?.providers.filter((p) => p.id === 'oidc')"
          :key="p.id"
          class="flex w-full items-center justify-center gap-2 rounded-lg bg-primary px-4 py-3 font-semibold text-primary-foreground hover:bg-primary/90"
          @click="sso(p.start!)"
        >
          <Building2 class="h-4 w-4" /> {{ p.label }}
        </button>
        <button
          v-if="session.instance?.providers.some((p) => p.id === 'agentskillspro')"
          class="flex w-full items-center justify-center gap-2 rounded-lg border px-4 py-3 font-medium hover:bg-accent"
          @click="startAsp"
        >
          Sign in with AgentSkillsPro
        </button>
        <p v-if="!session.instance?.providers.length" class="text-sm text-muted-foreground">No sign-in method is configured. An admin needs to set SKILLSARENA_AUTH_PROVIDERS.</p>
      </div>

      <div v-else class="space-y-4 text-center">
        <p class="text-sm text-muted-foreground">Approve this sign-in at AgentSkillsPro with the code:</p>
        <p class="font-mono text-3xl font-bold tracking-widest">{{ asp.user_code }}</p>
        <a :href="asp.verification_uri" target="_blank" rel="noopener" class="inline-flex items-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground">
          Open AgentSkillsPro <ExternalLink class="h-4 w-4" />
        </a>
        <p class="flex items-center justify-center gap-2 text-xs text-muted-foreground"><Loader2 class="h-3 w-3 animate-spin" /> Waiting for approval…</p>
      </div>
    </div>
    <p class="mt-4 text-center text-xs text-muted-foreground">Using the terminal? Run<br /><code class="kbd mt-1 inline-block">skillsarena login --url {{ origin }}</code></p>
  </div>
</template>
