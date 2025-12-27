<script setup lang="ts">
import { ref } from 'vue'
import { useRouter, RouterLink } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import { useApi } from '@/composables/useApi'
import { useUiStore } from '@/stores/ui'
import Button from '@/components/ui/button.vue'
import Input from '@/components/ui/input.vue'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'

const router = useRouter()
const authStore = useAuthStore()
const api = useApi()
const uiStore = useUiStore()

const email = ref('')
const password = ref('')
const loading = ref(false)

async function handleSubmit() {
  if (!email.value || !password.value) {
    uiStore.showToast('Please fill in all fields', 'error')
    return
  }

  loading.value = true
  try {
    const response = await api.login(email.value, password.value)
    authStore.setAuth(response.token, response.player)
    uiStore.showToast('Welcome back!', 'success')
    router.push('/dashboard')
  } catch {
    // Error already shown by API
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <div class="max-w-md mx-auto mt-16">
    <Card>
      <CardHeader class="text-center">
        <CardTitle>Welcome Back</CardTitle>
        <p class="text-muted-foreground">Sign in to your account</p>
      </CardHeader>
      <CardContent>
        <form @submit.prevent="handleSubmit" class="space-y-4">
          <div class="space-y-2">
            <label class="text-sm font-medium">Email</label>
            <Input
              v-model="email"
              type="email"
              placeholder="you@example.com"
              :disabled="loading"
            />
          </div>
          <div class="space-y-2">
            <label class="text-sm font-medium">Password</label>
            <Input
              v-model="password"
              type="password"
              placeholder="••••••••"
              :disabled="loading"
            />
          </div>
          <Button type="submit" class="w-full" :loading="loading">
            Sign In
          </Button>
        </form>
        <p class="text-center text-sm text-muted-foreground mt-4">
          Don't have an account?
          <RouterLink to="/register" class="text-primary hover:underline">
            Sign up
          </RouterLink>
        </p>
      </CardContent>
    </Card>
  </div>
</template>
