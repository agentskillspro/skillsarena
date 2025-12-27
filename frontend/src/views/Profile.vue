<script setup lang="ts">
import { useAuthStore } from '@/stores/auth'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import { User, Trophy, Target, TrendingUp } from 'lucide-vue-next'

const authStore = useAuthStore()

const averageScore = authStore.user?.games_played
  ? Math.round(authStore.user.total_score / authStore.user.games_played)
  : 0
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <Card class="mb-6">
      <CardContent class="pt-6">
        <div class="flex items-center gap-6">
          <div class="h-20 w-20 rounded-full bg-primary flex items-center justify-center">
            <User class="h-10 w-10 text-primary-foreground" />
          </div>
          <div>
            <h1 class="text-2xl font-bold">{{ authStore.user?.username }}</h1>
            <p class="text-muted-foreground">{{ authStore.user?.email }}</p>
          </div>
        </div>
      </CardContent>
    </Card>

    <div class="grid md:grid-cols-3 gap-4 mb-6">
      <Card>
        <CardHeader>
          <CardTitle class="text-lg flex items-center gap-2">
            <Trophy class="h-5 w-5 text-yellow-500" />
            Total Score
          </CardTitle>
        </CardHeader>
        <CardContent>
          <p class="text-3xl font-bold">{{ authStore.user?.total_score || 0 }}</p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle class="text-lg flex items-center gap-2">
            <Target class="h-5 w-5 text-green-500" />
            Games Played
          </CardTitle>
        </CardHeader>
        <CardContent>
          <p class="text-3xl font-bold">{{ authStore.user?.games_played || 0 }}</p>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle class="text-lg flex items-center gap-2">
            <TrendingUp class="h-5 w-5 text-blue-500" />
            Average Score
          </CardTitle>
        </CardHeader>
        <CardContent>
          <p class="text-3xl font-bold">{{ averageScore }}</p>
        </CardContent>
      </Card>
    </div>

    <Card>
      <CardHeader>
        <CardTitle>Recent Activity</CardTitle>
      </CardHeader>
      <CardContent>
        <p class="text-muted-foreground text-center py-8">
          Your recent games will appear here
        </p>
      </CardContent>
    </Card>
  </div>
</template>
