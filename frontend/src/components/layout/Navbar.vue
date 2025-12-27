<script setup lang="ts">
import { RouterLink } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import Button from '@/components/ui/button.vue'
import { Zap, User, LogOut, Trophy, Home, Wand2, BookOpen, HelpCircle, Menu, X } from 'lucide-vue-next'
import { ref } from 'vue'

const authStore = useAuthStore()
const mobileMenuOpen = ref(false)

function handleLogout() {
  authStore.logout()
  mobileMenuOpen.value = false
}

function closeMobileMenu() {
  mobileMenuOpen.value = false
}
</script>

<template>
  <nav class="border-b bg-card sticky top-0 z-50">
    <div class="container mx-auto px-4">
      <div class="flex h-16 items-center justify-between">
        <!-- Logo -->
        <RouterLink to="/" class="flex items-center gap-2 text-xl font-bold text-primary">
          <Zap class="h-6 w-6" />
          Prompt Arena
        </RouterLink>

        <!-- Desktop Navigation Links -->
        <div class="hidden md:flex items-center gap-6">
          <RouterLink
            to="/dashboard"
            class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            <Home class="h-4 w-4" />
            Dashboard
          </RouterLink>
          <RouterLink
            to="/leaderboards"
            class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            <Trophy class="h-4 w-4" />
            Leaderboards
          </RouterLink>
          <RouterLink
            to="/how-to-play"
            class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            <BookOpen class="h-4 w-4" />
            How to Play
          </RouterLink>
          <RouterLink
            to="/faq"
            class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            <HelpCircle class="h-4 w-4" />
            FAQ
          </RouterLink>
          <RouterLink
            v-if="authStore.isAuthenticated"
            to="/admin/puzzles"
            class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground transition-colors"
          >
            <Wand2 class="h-4 w-4" />
            Generator
          </RouterLink>
        </div>

        <!-- Desktop Auth Section -->
        <div class="hidden md:flex items-center gap-4">
          <template v-if="authStore.isAuthenticated">
            <RouterLink to="/profile" class="flex items-center gap-2 text-sm">
              <div class="h-8 w-8 rounded-full bg-primary flex items-center justify-center">
                <User class="h-4 w-4 text-primary-foreground" />
              </div>
              <span class="text-muted-foreground">
                {{ authStore.user?.username }}
              </span>
            </RouterLink>
            <Button variant="ghost" size="sm" @click="handleLogout">
              <LogOut class="h-4 w-4" />
            </Button>
          </template>
          <template v-else>
            <RouterLink to="/login">
              <Button variant="ghost" size="sm">Login</Button>
            </RouterLink>
            <RouterLink to="/register">
              <Button size="sm">Sign Up</Button>
            </RouterLink>
          </template>
        </div>

        <!-- Mobile Menu Button -->
        <button
          class="md:hidden p-2 text-muted-foreground hover:text-foreground"
          @click="mobileMenuOpen = !mobileMenuOpen"
        >
          <Menu v-if="!mobileMenuOpen" class="h-6 w-6" />
          <X v-else class="h-6 w-6" />
        </button>
      </div>

      <!-- Mobile Menu -->
      <div
        v-if="mobileMenuOpen"
        class="md:hidden border-t py-4 space-y-4"
      >
        <div class="space-y-2">
          <RouterLink
            to="/dashboard"
            class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg transition-colors"
            @click="closeMobileMenu"
          >
            <Home class="h-4 w-4" />
            Dashboard
          </RouterLink>
          <RouterLink
            to="/leaderboards"
            class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg transition-colors"
            @click="closeMobileMenu"
          >
            <Trophy class="h-4 w-4" />
            Leaderboards
          </RouterLink>
          <RouterLink
            to="/how-to-play"
            class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg transition-colors"
            @click="closeMobileMenu"
          >
            <BookOpen class="h-4 w-4" />
            How to Play
          </RouterLink>
          <RouterLink
            to="/faq"
            class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg transition-colors"
            @click="closeMobileMenu"
          >
            <HelpCircle class="h-4 w-4" />
            FAQ
          </RouterLink>
          <RouterLink
            v-if="authStore.isAuthenticated"
            to="/admin/puzzles"
            class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg transition-colors"
            @click="closeMobileMenu"
          >
            <Wand2 class="h-4 w-4" />
            Generator
          </RouterLink>
        </div>

        <div class="border-t pt-4">
          <template v-if="authStore.isAuthenticated">
            <RouterLink
              to="/profile"
              class="flex items-center gap-2 px-2 py-2 text-sm hover:bg-muted rounded-lg"
              @click="closeMobileMenu"
            >
              <div class="h-8 w-8 rounded-full bg-primary flex items-center justify-center">
                <User class="h-4 w-4 text-primary-foreground" />
              </div>
              <span>{{ authStore.user?.username }}</span>
            </RouterLink>
            <button
              class="flex items-center gap-2 px-2 py-2 text-sm text-muted-foreground hover:text-foreground hover:bg-muted rounded-lg w-full"
              @click="handleLogout"
            >
              <LogOut class="h-4 w-4" />
              Logout
            </button>
          </template>
          <template v-else>
            <div class="flex gap-2">
              <RouterLink to="/login" class="flex-1" @click="closeMobileMenu">
                <Button variant="outline" class="w-full">Login</Button>
              </RouterLink>
              <RouterLink to="/register" class="flex-1" @click="closeMobileMenu">
                <Button class="w-full">Sign Up</Button>
              </RouterLink>
            </div>
          </template>
        </div>
      </div>
    </div>
  </nav>
</template>
