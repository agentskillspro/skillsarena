<script setup lang="ts">
import { computed, ref } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import { Moon, Sun, Swords, LogOut, Shield, Menu, X } from 'lucide-vue-next'
import { useSession } from '@/stores/session'

const session = useSession()
const router = useRouter()
const open = ref(false)
const dark = ref(document.documentElement.classList.contains('dark'))

const links = computed(() => [
  { to: '/daily', label: 'Daily' },
  { to: '/ladder', label: 'Ladder' },
  { to: '/live', label: 'Head-to-head' },
  { to: '/coach', label: 'Coach' },
  { to: '/showdown', label: 'Showdown' },
  { to: '/skills', label: 'Skills' },
  { to: '/challenges', label: 'Challenges' },
])

function toggleTheme() {
  dark.value = !dark.value
  document.documentElement.classList.toggle('dark', dark.value)
  try {
    localStorage.setItem('skillsarena-theme', dark.value ? 'dark' : 'light')
  } catch {
    /* private mode */
  }
}

async function signOut() {
  await session.signOut()
  router.push('/login')
}
</script>

<template>
  <header class="sticky top-0 z-40 border-b bg-background/80 backdrop-blur supports-[backdrop-filter]:bg-background/70">
    <div class="mx-auto flex h-14 max-w-7xl items-center gap-4 px-4">
      <RouterLink to="/" class="flex items-center gap-2 font-semibold tracking-tight" aria-label="skillsarena home">
        <span class="grid h-7 w-7 place-items-center rounded-lg bg-gradient-to-br from-arena-400 to-arena-600 text-arena-900 shadow-sm">
          <Swords class="h-4 w-4" />
        </span>
        <span>skills<span class="text-primary">arena</span></span>
        <span v-if="session.instance && session.instance.name !== 'skillsarena'" class="hidden text-sm font-normal text-muted-foreground sm:inline">· {{ session.instance.name }}</span>
      </RouterLink>

      <nav v-if="session.signedIn || session.solo" class="ml-4 hidden items-center gap-1 lg:flex" aria-label="Main">
        <RouterLink
          v-for="l in links"
          :key="l.to"
          :to="l.to"
          class="rounded-md px-3 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          active-class="!text-foreground bg-accent"
        >
          {{ l.label }}
        </RouterLink>
      </nav>

      <div class="ml-auto flex items-center gap-2">
        <RouterLink v-if="session.signedIn" to="/publish" class="hidden rounded-md bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground hover:bg-primary/90 sm:inline-flex">
          Publish a skill
        </RouterLink>
        <button class="rounded-md p-2 text-muted-foreground hover:bg-accent hover:text-foreground" :aria-label="dark ? 'Light theme' : 'Dark theme'" @click="toggleTheme">
          <Sun v-if="dark" class="h-4 w-4" />
          <Moon v-else class="h-4 w-4" />
        </button>
        <RouterLink v-if="session.isAdmin" to="/admin" class="rounded-md p-2 text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Admin">
          <Shield class="h-4 w-4" />
        </RouterLink>
        <template v-if="session.me">
          <RouterLink to="/me" class="flex items-center gap-2 rounded-full border px-2 py-1 text-sm hover:bg-accent">
            <span class="grid h-6 w-6 place-items-center rounded-full bg-arena-500/20 text-xs font-semibold text-primary">{{ session.me.handle.slice(0, 1).toUpperCase() }}</span>
            <span class="hidden sm:inline">@{{ session.me.handle }}</span>
          </RouterLink>
          <button v-if="!session.solo" class="rounded-md p-2 text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Sign out" @click="signOut">
            <LogOut class="h-4 w-4" />
          </button>
        </template>
        <RouterLink v-else to="/login" class="rounded-md border px-3 py-1.5 text-sm hover:bg-accent">Sign in</RouterLink>
        <button v-if="session.signedIn || session.solo" class="rounded-md p-2 lg:hidden" aria-label="Menu" @click="open = !open">
          <X v-if="open" class="h-5 w-5" />
          <Menu v-else class="h-5 w-5" />
        </button>
      </div>
    </div>
    <nav v-if="open" class="border-t px-4 py-2 lg:hidden" aria-label="Main (mobile)">
      <RouterLink v-for="l in links" :key="l.to" :to="l.to" class="block rounded-md px-3 py-2 text-sm hover:bg-accent" @click="open = false">{{ l.label }}</RouterLink>
    </nav>
  </header>
</template>
