<script setup lang="ts">
import { RouterLink } from 'vue-router'
import { Zap, Github, Twitter } from 'lucide-vue-next'

const currentYear = new Date().getFullYear()

const links = {
  play: [
    { name: 'Daily Brief', path: '/daily' },
    { name: 'Token Gauntlet', path: '/gauntlet' },
    { name: 'Blitz Reveal', path: '/blitz' },
    { name: 'Adaptive Coach', path: '/coach' },
  ],
  learn: [
    { name: 'How to Play', path: '/how-to-play' },
    { name: 'FAQ', path: '/faq' },
    { name: 'Leaderboards', path: '/leaderboards' },
  ],
  company: [
    { name: 'About', path: '/about' },
    { name: 'GitHub', href: 'https://github.com/anthropics/claude-code', external: true },
  ],
}
</script>

<template>
  <footer class="border-t bg-card mt-auto">
    <div class="container mx-auto px-4 py-12">
      <div class="grid grid-cols-2 md:grid-cols-4 gap-8">
        <!-- Brand -->
        <div class="col-span-2 md:col-span-1">
          <RouterLink to="/" class="flex items-center gap-2 text-xl font-bold text-primary mb-4">
            <Zap class="h-6 w-6" />
            Prompt Arena
          </RouterLink>
          <p class="text-sm text-muted-foreground mb-4">
            Master the art of prompt engineering through competitive gameplay.
          </p>
          <div class="flex gap-4">
            <a
              href="https://github.com/anthropics/claude-code"
              target="_blank"
              rel="noopener noreferrer"
              class="text-muted-foreground hover:text-foreground transition-colors"
            >
              <Github class="h-5 w-5" />
            </a>
            <a
              href="https://twitter.com/anthropic"
              target="_blank"
              rel="noopener noreferrer"
              class="text-muted-foreground hover:text-foreground transition-colors"
            >
              <Twitter class="h-5 w-5" />
            </a>
          </div>
        </div>

        <!-- Play -->
        <div>
          <h3 class="font-semibold mb-4">Play</h3>
          <ul class="space-y-2">
            <li v-for="link in links.play" :key="link.path">
              <RouterLink
                :to="link.path"
                class="text-sm text-muted-foreground hover:text-foreground transition-colors"
              >
                {{ link.name }}
              </RouterLink>
            </li>
          </ul>
        </div>

        <!-- Learn -->
        <div>
          <h3 class="font-semibold mb-4">Learn</h3>
          <ul class="space-y-2">
            <li v-for="link in links.learn" :key="link.path">
              <RouterLink
                :to="link.path"
                class="text-sm text-muted-foreground hover:text-foreground transition-colors"
              >
                {{ link.name }}
              </RouterLink>
            </li>
          </ul>
        </div>

        <!-- Company -->
        <div>
          <h3 class="font-semibold mb-4">Company</h3>
          <ul class="space-y-2">
            <li v-for="link in links.company" :key="link.name">
              <template v-if="link.external">
                <a
                  :href="link.href"
                  target="_blank"
                  rel="noopener noreferrer"
                  class="text-sm text-muted-foreground hover:text-foreground transition-colors"
                >
                  {{ link.name }}
                </a>
              </template>
              <template v-else>
                <RouterLink
                  :to="link.path!"
                  class="text-sm text-muted-foreground hover:text-foreground transition-colors"
                >
                  {{ link.name }}
                </RouterLink>
              </template>
            </li>
          </ul>
        </div>
      </div>

      <!-- Bottom -->
      <div class="mt-12 pt-8 border-t flex flex-col md:flex-row justify-between items-center gap-4">
        <p class="text-sm text-muted-foreground">
          &copy; {{ currentYear }} Prompt Arena. All rights reserved.
        </p>
        <div class="flex gap-6">
          <RouterLink
            to="/about"
            class="text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            About
          </RouterLink>
          <RouterLink
            to="/faq"
            class="text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            FAQ
          </RouterLink>
        </div>
      </div>
    </div>
  </footer>
</template>
