<script setup lang="ts">
import { RouterLink } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import Card from '@/components/ui/card.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import { Calendar, Swords, Target, Brain, Trophy, Flame } from 'lucide-vue-next'

const authStore = useAuthStore()

const gameModes = [
  {
    name: 'Daily Brief',
    description: 'Today\'s puzzle is waiting',
    icon: Calendar,
    route: '/daily',
    color: 'bg-blue-500',
    available: true,
  },
  {
    name: 'Blitz Reveal',
    description: 'Head-to-head speed matches',
    icon: Swords,
    route: '/blitz',
    color: 'bg-red-500',
    available: true,
  },
  {
    name: 'Token Gauntlet',
    description: 'Efficiency-focused ladder',
    icon: Target,
    route: '/gauntlet',
    color: 'bg-green-500',
    available: true,
  },
  {
    name: 'Adaptive Coach',
    description: 'Personalized training',
    icon: Brain,
    route: '/coach',
    color: 'bg-purple-500',
    available: true,
  },
]
</script>

<template>
  <div class="max-w-6xl mx-auto">
    <!-- Welcome Section -->
    <div class="mb-8">
      <h1 class="text-3xl font-bold mb-2">
        Welcome back, {{ authStore.user?.username }}!
      </h1>
      <p class="text-muted-foreground">Choose a mode to start playing</p>
    </div>

    <!-- Stats Overview -->
    <div class="grid md:grid-cols-3 gap-4 mb-8">
      <Card>
        <CardContent class="pt-6">
          <div class="flex items-center gap-4">
            <div class="p-3 rounded-full bg-primary/10">
              <Trophy class="h-6 w-6 text-primary" />
            </div>
            <div>
              <p class="text-2xl font-bold">{{ authStore.user?.total_score || 0 }}</p>
              <p class="text-sm text-muted-foreground">Total Score</p>
            </div>
          </div>
        </CardContent>
      </Card>
      <Card>
        <CardContent class="pt-6">
          <div class="flex items-center gap-4">
            <div class="p-3 rounded-full bg-green-500/10">
              <Target class="h-6 w-6 text-green-500" />
            </div>
            <div>
              <p class="text-2xl font-bold">{{ authStore.user?.games_played || 0 }}</p>
              <p class="text-sm text-muted-foreground">Games Played</p>
            </div>
          </div>
        </CardContent>
      </Card>
      <Card>
        <CardContent class="pt-6">
          <div class="flex items-center gap-4">
            <div class="p-3 rounded-full bg-orange-500/10">
              <Flame class="h-6 w-6 text-orange-500" />
            </div>
            <div>
              <p class="text-2xl font-bold">0</p>
              <p class="text-sm text-muted-foreground">Day Streak</p>
            </div>
          </div>
        </CardContent>
      </Card>
    </div>

    <!-- Game Modes Grid -->
    <h2 class="text-xl font-semibold mb-4">Game Modes</h2>
    <div class="grid md:grid-cols-2 gap-4">
      <RouterLink
        v-for="mode in gameModes"
        :key="mode.name"
        :to="mode.route"
        class="block"
      >
        <Card class="h-full hover:border-primary transition-colors cursor-pointer group">
          <CardContent class="pt-6">
            <div class="flex items-start gap-4">
              <div :class="['p-3 rounded-lg text-white', mode.color]">
                <component :is="mode.icon" class="h-6 w-6" />
              </div>
              <div class="flex-1">
                <div class="flex items-center gap-2">
                  <h3 class="font-semibold group-hover:text-primary transition-colors">
                    {{ mode.name }}
                  </h3>
                  <Badge v-if="mode.name === 'Daily Brief'" variant="secondary">
                    New Today
                  </Badge>
                </div>
                <p class="text-sm text-muted-foreground mt-1">
                  {{ mode.description }}
                </p>
              </div>
            </div>
          </CardContent>
        </Card>
      </RouterLink>
    </div>
  </div>
</template>
