<script setup lang="ts">
import { ref, onMounted, computed } from 'vue'
import { useApi } from '@/composables/useApi'
import { useGameStore } from '@/stores/game'
import { useUiStore } from '@/stores/ui'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import Button from '@/components/ui/button.vue'
import PromptInput from '@/components/game/PromptInput.vue'
import ResponseDisplay from '@/components/game/ResponseDisplay.vue'
import ScoreCard from '@/components/game/ScoreCard.vue'
import { Calendar, Trophy, RefreshCw } from 'lucide-vue-next'
import { getPuzzleTypeInfo, getPuzzleTips, getPuzzleInstruction } from '@/lib/puzzleTypes'

const api = useApi()
const gameStore = useGameStore()
const uiStore = useUiStore()

// Puzzle type info
const puzzleTypeInfo = computed(() => {
  const typeName = gameStore.currentChallenge?.puzzle?.puzzle_type_name
  return getPuzzleTypeInfo(typeName)
})

const puzzleTips = computed(() => {
  const typeName = gameStore.currentChallenge?.puzzle?.puzzle_type_name
  return getPuzzleTips(typeName)
})

const puzzleInstruction = computed(() => {
  const typeName = gameStore.currentChallenge?.puzzle?.puzzle_type_name
  return getPuzzleInstruction(typeName)
})

const prompt = ref('')
const loading = ref(true)
const submitting = ref(false)

onMounted(async () => {
  await loadChallenge()
})

async function loadChallenge() {
  loading.value = true
  try {
    const data = await api.getDailyChallenge()
    gameStore.setChallenge(data.challenge, data.already_solved)

    // Load leaderboard
    const leaderboardData = await api.getLeaderboard()
    gameStore.setLeaderboard(leaderboardData.entries)
  } catch {
    // Error shown by API
  } finally {
    loading.value = false
  }
}

async function handleSubmit() {
  if (!prompt.value.trim()) return

  submitting.value = true
  try {
    const result = await api.submitPrompt(prompt.value)
    gameStore.setSubmission(result)

    if (result.is_correct) {
      uiStore.showToast('Congratulations! You solved it!', 'success')
      // Refresh leaderboard
      const leaderboardData = await api.getLeaderboard()
      gameStore.setLeaderboard(leaderboardData.entries)
    }
  } catch {
    // Error shown by API
  } finally {
    submitting.value = false
  }
}

function resetPrompt() {
  prompt.value = ''
  gameStore.lastSubmission = null
}
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Header -->
    <div class="flex items-center justify-between mb-6">
      <div>
        <h1 class="text-3xl font-bold flex items-center gap-2">
          <Calendar class="h-8 w-8 text-blue-500" />
          Daily Brief
        </h1>
        <p class="text-muted-foreground" v-if="gameStore.currentChallenge">
          {{ gameStore.currentChallenge.challenge_date }}
        </p>
      </div>
      <Badge v-if="gameStore.alreadySolved" variant="success">
        Completed
      </Badge>
    </div>

    <!-- Loading State -->
    <div v-if="loading" class="text-center py-12">
      <RefreshCw class="h-8 w-8 animate-spin mx-auto text-muted-foreground" />
      <p class="text-muted-foreground mt-2">Loading today's challenge...</p>
    </div>

    <!-- Challenge Content -->
    <template v-else-if="gameStore.currentChallenge">
      <div class="grid lg:grid-cols-3 gap-6">
        <!-- Main Content -->
        <div class="lg:col-span-2 space-y-6">
          <!-- Puzzle Card -->
          <Card>
            <CardHeader>
              <div class="flex items-center justify-between">
                <div>
                  <CardTitle>{{ gameStore.currentChallenge.puzzle.title }}</CardTitle>
                  <div class="flex items-center gap-2 mt-1">
                    <Badge :class="`${puzzleTypeInfo.bgClass} text-white text-xs`">
                      {{ puzzleTypeInfo.icon }} {{ puzzleTypeInfo.label }}
                    </Badge>
                    <span class="text-xs text-muted-foreground">{{ puzzleTypeInfo.description }}</span>
                  </div>
                </div>
                <div class="flex gap-2">
                  <Badge
                    v-for="tag in gameStore.currentChallenge.puzzle.skill_tags"
                    :key="tag"
                    variant="secondary"
                  >
                    {{ tag }}
                  </Badge>
                </div>
              </div>
            </CardHeader>
            <CardContent class="space-y-4">
              <p class="text-foreground">
                {{ gameStore.currentChallenge.puzzle.description }}
              </p>
              <div class="p-3 rounded-lg bg-primary/5 border border-primary/20">
                <p class="text-sm font-medium text-primary">{{ puzzleInstruction }}</p>
              </div>
            </CardContent>
          </Card>

          <!-- Score Card (if submitted) -->
          <ScoreCard
            v-if="gameStore.lastSubmission"
            :score="gameStore.lastSubmission.score"
            :is-correct="gameStore.lastSubmission.is_correct"
            :feedback="gameStore.lastSubmission.feedback"
            :input-tokens="gameStore.lastSubmission.input_tokens"
            :output-tokens="gameStore.lastSubmission.output_tokens"
          />

          <!-- Response Display -->
          <ResponseDisplay
            v-if="gameStore.lastSubmission"
            :response="gameStore.lastSubmission.response"
            :input-tokens="gameStore.lastSubmission.input_tokens"
            :output-tokens="gameStore.lastSubmission.output_tokens"
          />

          <!-- Prompt Input -->
          <Card v-if="!gameStore.alreadySolved">
            <CardHeader>
              <CardTitle class="text-lg">Your Prompt</CardTitle>
            </CardHeader>
            <CardContent>
              <PromptInput
                v-model="prompt"
                :loading="submitting"
                :disabled="gameStore.alreadySolved"
                placeholder="Craft your prompt to extract the hidden answer..."
                @submit="handleSubmit"
              />
            </CardContent>
          </Card>

          <!-- Try Again Button -->
          <div v-if="gameStore.lastSubmission && !gameStore.lastSubmission.is_correct" class="flex justify-center">
            <Button variant="outline" @click="resetPrompt">
              <RefreshCw class="h-4 w-4 mr-2" />
              Try Again
            </Button>
          </div>
        </div>

        <!-- Sidebar -->
        <div class="space-y-6">
          <!-- Leaderboard -->
          <Card>
            <CardHeader>
              <CardTitle class="text-lg flex items-center gap-2">
                <Trophy class="h-5 w-5 text-yellow-500" />
                Today's Leaders
              </CardTitle>
            </CardHeader>
            <CardContent>
              <div v-if="gameStore.leaderboard.length === 0" class="text-center py-4 text-muted-foreground">
                No solvers yet. Be the first!
              </div>
              <div v-else class="space-y-2">
                <div
                  v-for="entry in gameStore.leaderboard.slice(0, 10)"
                  :key="entry.player_id"
                  class="flex items-center justify-between text-sm"
                >
                  <div class="flex items-center gap-2">
                    <span class="w-5 text-muted-foreground">#{{ entry.rank }}</span>
                    <span class="font-medium">{{ entry.username }}</span>
                  </div>
                  <span class="text-muted-foreground">{{ entry.score }}</span>
                </div>
              </div>
            </CardContent>
          </Card>

          <!-- Tips -->
          <Card>
            <CardHeader>
              <CardTitle class="text-lg flex items-center gap-2">
                {{ puzzleTypeInfo.icon }} {{ puzzleTypeInfo.label }} Tips
              </CardTitle>
            </CardHeader>
            <CardContent class="text-sm text-muted-foreground space-y-2">
              <p v-for="(tip, index) in puzzleTips" :key="index">• {{ tip }}</p>
            </CardContent>
          </Card>
        </div>
      </div>
    </template>

    <!-- No Challenge -->
    <Card v-else>
      <CardContent class="text-center py-12">
        <p class="text-muted-foreground">No challenge available today. Check back later!</p>
      </CardContent>
    </Card>
  </div>
</template>
