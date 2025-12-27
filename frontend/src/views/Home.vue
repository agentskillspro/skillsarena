<script setup lang="ts">
import { RouterLink } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import Button from '@/components/ui/button.vue'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import { Zap, Calendar, Swords, Target, Brain } from 'lucide-vue-next'

const authStore = useAuthStore()

const gameModes = [
  {
    name: 'Daily Brief',
    description: 'One puzzle per day. Compete for the top spot on the daily leaderboard.',
    icon: Calendar,
    route: '/daily',
    color: 'text-blue-500',
  },
  {
    name: 'Blitz Reveal',
    description: 'Head-to-head matches. 120 seconds. 2 prompts. First to extract the answer wins.',
    icon: Swords,
    route: '/blitz',
    color: 'text-red-500',
  },
  {
    name: 'Token Gauntlet',
    description: 'Climb the ladder. Minimize tokens. Maximize efficiency. Your Elo awaits.',
    icon: Target,
    route: '/gauntlet',
    color: 'text-green-500',
  },
  {
    name: 'Adaptive Coach',
    description: 'Personalized training. Target your weaknesses. Build real skills.',
    icon: Brain,
    route: '/coach',
    color: 'text-purple-500',
  },
]
</script>

<template>
  <div class="max-w-6xl mx-auto">
    <!-- Hero Section -->
    <div class="text-center py-16">
      <div class="flex justify-center mb-6">
        <div class="p-4 rounded-full bg-primary/10">
          <Zap class="h-16 w-16 text-primary" />
        </div>
      </div>
      <h1 class="text-5xl font-bold mb-4">Prompt Arena</h1>
      <p class="text-xl text-muted-foreground max-w-2xl mx-auto mb-8">
        The competitive playground for prompt engineers. Train, compete, and prove your skills
        in fast-paced prompt engineering challenges.
      </p>
      <div class="flex gap-4 justify-center">
        <template v-if="!authStore.isAuthenticated">
          <RouterLink to="/register">
            <Button size="lg">Get Started</Button>
          </RouterLink>
          <RouterLink to="/login">
            <Button variant="outline" size="lg">Login</Button>
          </RouterLink>
        </template>
        <template v-else>
          <RouterLink to="/dashboard">
            <Button size="lg">Go to Dashboard</Button>
          </RouterLink>
        </template>
      </div>
    </div>

    <!-- Game Modes -->
    <div class="py-12">
      <h2 class="text-3xl font-bold text-center mb-8">Choose Your Arena</h2>
      <div class="grid md:grid-cols-2 gap-6">
        <RouterLink
          v-for="mode in gameModes"
          :key="mode.name"
          :to="authStore.isAuthenticated ? mode.route : '/login'"
          class="block"
        >
          <Card class="h-full hover:border-primary transition-colors cursor-pointer">
            <CardHeader>
              <div class="flex items-center gap-3">
                <div :class="['p-2 rounded-lg bg-muted', mode.color]">
                  <component :is="mode.icon" class="h-6 w-6" />
                </div>
                <CardTitle>{{ mode.name }}</CardTitle>
              </div>
            </CardHeader>
            <CardContent>
              <p class="text-muted-foreground">{{ mode.description }}</p>
            </CardContent>
          </Card>
        </RouterLink>
      </div>
    </div>

    <!-- Features -->
    <div class="py-12 text-center">
      <h2 class="text-3xl font-bold mb-8">Why Prompt Arena?</h2>
      <div class="grid md:grid-cols-3 gap-8">
        <div>
          <div class="text-4xl mb-4">🎯</div>
          <h3 class="text-lg font-semibold mb-2">Real Skills</h3>
          <p class="text-muted-foreground">
            Practice extraction, constraint-following, jailbreak defense, and more.
          </p>
        </div>
        <div>
          <div class="text-4xl mb-4">📊</div>
          <h3 class="text-lg font-semibold mb-2">Quantified Progress</h3>
          <p class="text-muted-foreground">
            Track your improvement with detailed analytics and skill ratings.
          </p>
        </div>
        <div>
          <div class="text-4xl mb-4">🏆</div>
          <h3 class="text-lg font-semibold mb-2">Prove It</h3>
          <p class="text-muted-foreground">
            Build a portfolio that hiring companies can trust.
          </p>
        </div>
      </div>
    </div>
  </div>
</template>
