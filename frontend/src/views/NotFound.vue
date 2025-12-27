<script setup lang="ts">
import Button from '@/components/ui/button.vue'
import { RouterLink } from 'vue-router'
import { Home, ArrowLeft } from 'lucide-vue-next'
</script>

<template>
  <div class="min-h-[60vh] flex items-center justify-center">
    <div class="text-center max-w-md mx-auto px-4">
      <div class="mb-8">
        <span class="text-8xl font-bold text-primary/20">404</span>
      </div>
      <h1 class="text-2xl font-bold mb-4">Page Not Found</h1>
      <p class="text-muted-foreground mb-8">
        The page you're looking for doesn't exist or has been moved.
        Maybe you were looking for one of our game modes?
      </p>
      <div class="flex flex-col sm:flex-row gap-4 justify-center">
        <RouterLink to="/">
          <Button class="w-full sm:w-auto">
            <Home class="h-4 w-4 mr-2" />
            Go Home
          </Button>
        </RouterLink>
        <RouterLink to="/dashboard">
          <Button variant="outline" class="w-full sm:w-auto">
            <ArrowLeft class="h-4 w-4 mr-2" />
            Dashboard
          </Button>
        </RouterLink>
      </div>
      <div class="mt-8 pt-8 border-t">
        <p class="text-sm text-muted-foreground mb-4">Popular destinations:</p>
        <div class="flex flex-wrap justify-center gap-2">
          <RouterLink to="/daily" class="text-sm text-primary hover:underline">Daily Brief</RouterLink>
          <span class="text-muted-foreground">&bull;</span>
          <RouterLink to="/gauntlet" class="text-sm text-primary hover:underline">Token Gauntlet</RouterLink>
          <span class="text-muted-foreground">&bull;</span>
          <RouterLink to="/leaderboards" class="text-sm text-primary hover:underline">Leaderboards</RouterLink>
          <span class="text-muted-foreground">&bull;</span>
          <RouterLink to="/how-to-play" class="text-sm text-primary hover:underline">How to Play</RouterLink>
        </div>
      </div>
    </div>
  </div>
</template>
