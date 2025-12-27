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

const username = ref('')
const email = ref('')
const password = ref('')
const confirmPassword = ref('')
const loading = ref(false)

async function handleSubmit() {
  if (!username.value || !email.value || !password.value) {
    uiStore.showToast('Please fill in all fields', 'error')
    return
  }

  if (password.value !== confirmPassword.value) {
    uiStore.showToast('Passwords do not match', 'error')
    return
  }

  if (password.value.length < 8) {
    uiStore.showToast('Password must be at least 8 characters', 'error')
    return
  }

  loading.value = true
  try {
    const response = await api.register(username.value, email.value, password.value)
    authStore.setAuth(response.token, response.player)
    uiStore.showToast('Account created successfully!', 'success')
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
        <CardTitle>Create Account</CardTitle>
        <p class="text-muted-foreground">Start your prompt engineering journey</p>
      </CardHeader>
      <CardContent>
        <form @submit.prevent="handleSubmit" class="space-y-4">
          <div class="space-y-2">
            <label class="text-sm font-medium">Username</label>
            <Input
              v-model="username"
              type="text"
              placeholder="promptmaster"
              :disabled="loading"
            />
          </div>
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
          <div class="space-y-2">
            <label class="text-sm font-medium">Confirm Password</label>
            <Input
              v-model="confirmPassword"
              type="password"
              placeholder="••••••••"
              :disabled="loading"
            />
          </div>
          <Button type="submit" class="w-full" :loading="loading">
            Create Account
          </Button>
        </form>
        <p class="text-center text-sm text-muted-foreground mt-4">
          Already have an account?
          <RouterLink to="/login" class="text-primary hover:underline">
            Sign in
          </RouterLink>
        </p>
      </CardContent>
    </Card>
  </div>
</template>
