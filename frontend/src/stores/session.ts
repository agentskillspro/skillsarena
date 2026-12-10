import { defineStore } from 'pinia'
import { api, ApiError } from '@/lib/api'

export interface Provider {
  id: 'oidc' | 'agentskillspro'
  label: string
  start?: string
}

export interface Instance {
  name: string
  version: string
  auth_mode: 'solo' | 'connected'
  providers: Provider[]
  signed_in: boolean
  runners: { llm: string | null; agent: string | null; judge: string | null }
  ready: boolean
  notes: string[]
  showdown_enabled: boolean
  live_minutes: number
  daily_attempts: number
}

export interface Me {
  id: string
  handle: string
  email: string | null
  display_name: string | null
  role: 'admin' | 'member'
  handle_locked: boolean
  ratings: Record<string, { rating: number; games: number; peak: number; tier: { name: string; color: string } }>
  xp: number
  stats: { scored_runs: number; best_points: number | null; challenges: number }
  skills: { ref: string; name: string; description: string; version: string | null; visibility: string }[]
  principal: string
}

export const useSession = defineStore('session', {
  state: () => ({
    instance: null as Instance | null,
    me: null as Me | null,
    loaded: false,
  }),
  getters: {
    solo: (s) => s.instance?.auth_mode === 'solo',
    signedIn: (s) => !!s.me,
    isAdmin: (s) => s.me?.role === 'admin',
  },
  actions: {
    async load() {
      this.instance = await api.get<Instance>('/v1/instance')
      try {
        this.me = await api.get<Me>('/v1/me')
      } catch (e) {
        if (!(e instanceof ApiError && e.status === 401)) throw e
        this.me = null
      }
      this.loaded = true
    },
    async refreshMe() {
      try {
        this.me = await api.get<Me>('/v1/me')
      } catch {
        /* keep the old value */
      }
    },
    async signOut() {
      await api.post('/v1/auth/logout')
      this.me = null
    },
  },
})
