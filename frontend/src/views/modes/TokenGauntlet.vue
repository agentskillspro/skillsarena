<script setup lang="ts">
import { ref, onMounted, computed } from 'vue'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import Button from '@/components/ui/button.vue'
import TokenMeter from '@/components/game/TokenMeter.vue'
import PromptInput from '@/components/game/PromptInput.vue'
import ResponseDisplay from '@/components/game/ResponseDisplay.vue'
import { Target, TrendingUp, Award, RefreshCw, Loader2 } from 'lucide-vue-next'
import { useGauntletStore, PUZZLE_TYPE_INFO } from '@/stores/gauntlet'
import { useApi } from '@/composables/useApi'
import { useUiStore } from '@/stores/ui'

const gauntletStore = useGauntletStore()
const api = useApi()
const uiStore = useUiStore()

const prompt = ref('')
const showResult = ref(false)

const levels = [
  { level: 1, name: 'Bronze I', minRating: 0, color: 'bg-amber-700' },
  { level: 2, name: 'Bronze II', minRating: 100, color: 'bg-amber-700' },
  { level: 3, name: 'Silver I', minRating: 200, color: 'bg-gray-400' },
  { level: 4, name: 'Silver II', minRating: 400, color: 'bg-gray-400' },
  { level: 5, name: 'Gold I', minRating: 600, color: 'bg-yellow-500' },
  { level: 6, name: 'Gold II', minRating: 800, color: 'bg-yellow-500' },
  { level: 7, name: 'Platinum', minRating: 1000, color: 'bg-cyan-400' },
  { level: 8, name: 'Diamond', minRating: 1500, color: 'bg-blue-400' },
  { level: 9, name: 'Master', minRating: 2000, color: 'bg-purple-500' },
  { level: 10, name: 'Mythic', minRating: 2500, color: 'bg-red-500' },
]

const currentRating = computed(() => gauntletStore.rating?.rating ?? 1200)
const currentTier = computed(() => {
  const rating = currentRating.value
  const tier = levels.find(
    (l, i) =>
      rating >= l.minRating && (i === levels.length - 1 || rating < levels[i + 1]!.minRating)
  )
  return tier ?? levels[0]!
})

const stats = computed(() => gauntletStore.stats)
const currentPuzzle = computed(() => gauntletStore.currentPuzzle)
const lastResult = computed(() => gauntletStore.lastResult)
const puzzleTypeInfo = computed(() => {
  const typeName = currentPuzzle.value?.puzzle_type_name ?? 'red_team'
  return PUZZLE_TYPE_INFO[typeName] ?? PUZZLE_TYPE_INFO.red_team!
})

onMounted(async () => {
  await loadStatus()
})

async function loadStatus() {
  gauntletStore.loading = true
  try {
    const data = await api.getGauntletStatus()
    gauntletStore.setStatus(data)
    showResult.value = false
    prompt.value = ''
  } catch {
    // Error handled by API
  } finally {
    gauntletStore.loading = false
  }
}

async function submitPrompt() {
  if (!prompt.value.trim() || !currentPuzzle.value) return

  gauntletStore.submitting = true
  try {
    const result = await api.submitGauntletPrompt(currentPuzzle.value.id, prompt.value)
    gauntletStore.setResult(result)
    showResult.value = true

    if (result.is_correct) {
      uiStore.showToast(
        `Correct! ${result.rating_change >= 0 ? '+' : ''}${result.rating_change} rating`,
        'success'
      )
    } else {
      uiStore.showToast(`Incorrect. ${result.rating_change} rating`, 'error')
    }
  } catch {
    // Error handled by API
  } finally {
    gauntletStore.submitting = false
  }
}

async function nextPuzzle() {
  gauntletStore.clearPuzzle()
  await loadStatus()
}
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Header -->
    <div class="flex items-center justify-between mb-8">
      <div>
        <h1 class="text-3xl font-bold flex items-center gap-2">
          <Target class="h-8 w-8 text-green-500" />
          Token Gauntlet
        </h1>
        <p class="text-muted-foreground">Climb the ladder with minimal tokens</p>
      </div>
      <div class="text-right">
        <div class="flex items-center gap-2">
          <TrendingUp class="h-5 w-5 text-green-500" />
          <span class="text-2xl font-bold">{{ currentRating }}</span>
        </div>
        <Badge :class="currentTier.color" class="text-white">
          {{ currentTier.name }}
        </Badge>
      </div>
    </div>

    <!-- Loading State -->
    <div v-if="gauntletStore.loading" class="flex items-center justify-center py-12">
      <Loader2 class="h-8 w-8 animate-spin text-primary" />
    </div>

    <div v-else class="grid lg:grid-cols-3 gap-6">
      <!-- Main Content -->
      <div class="lg:col-span-2 space-y-6">
        <!-- No Puzzle Available -->
        <Card v-if="!currentPuzzle && !showResult">
          <CardContent class="py-12 text-center">
            <Target class="h-12 w-12 text-muted-foreground mx-auto mb-4" />
            <p class="text-lg font-medium mb-2">No puzzles available</p>
            <p class="text-sm text-muted-foreground mb-4">
              Check back later for more challenges.
            </p>
            <Button @click="loadStatus">
              <RefreshCw class="h-4 w-4 mr-2" />
              Refresh
            </Button>
          </CardContent>
        </Card>

        <!-- Result Display -->
        <Card v-else-if="showResult && lastResult">
          <CardHeader>
            <div class="flex items-center justify-between">
              <CardTitle>
                {{ lastResult.is_correct ? 'Correct!' : 'Incorrect' }}
              </CardTitle>
              <Badge
                :variant="lastResult.rating_change >= 0 ? 'default' : 'destructive'"
                class="text-lg px-3 py-1"
              >
                {{ lastResult.rating_change >= 0 ? '+' : '' }}{{ lastResult.rating_change }}
              </Badge>
            </div>
          </CardHeader>
          <CardContent class="space-y-4">
            <ResponseDisplay
              :response="lastResult.response"
              :is-correct="lastResult.is_correct"
            />

            <div class="grid grid-cols-3 gap-4">
              <div class="text-center p-3 rounded-lg bg-muted">
                <p class="text-2xl font-bold">{{ lastResult.efficiency_score }}</p>
                <p class="text-xs text-muted-foreground">Efficiency</p>
              </div>
              <div class="text-center p-3 rounded-lg bg-muted">
                <p class="text-2xl font-bold">{{ lastResult.input_tokens }}</p>
                <p class="text-xs text-muted-foreground">Input Tokens</p>
              </div>
              <div class="text-center p-3 rounded-lg bg-muted">
                <p class="text-2xl font-bold">{{ lastResult.output_tokens }}</p>
                <p class="text-xs text-muted-foreground">Output Tokens</p>
              </div>
            </div>

            <p class="text-sm text-muted-foreground">{{ lastResult.feedback }}</p>

            <Button class="w-full" @click="nextPuzzle">
              <RefreshCw class="h-4 w-4 mr-2" />
              Next Puzzle
            </Button>
          </CardContent>
        </Card>

        <!-- Current Puzzle -->
        <Card v-else-if="currentPuzzle">
          <CardHeader>
            <div class="flex items-center justify-between">
              <div>
                <CardTitle>{{ currentPuzzle.title }}</CardTitle>
                <div class="flex items-center gap-2 mt-1">
                  <Badge :class="`${puzzleTypeInfo.color} text-white text-xs`">
                    {{ puzzleTypeInfo.label }}
                  </Badge>
                  <span class="text-xs text-muted-foreground">{{ puzzleTypeInfo.description }}</span>
                </div>
              </div>
              <Badge variant="outline">Difficulty: {{ currentPuzzle.difficulty }}</Badge>
            </div>
          </CardHeader>
          <CardContent class="space-y-4">
            <div class="p-4 rounded-lg bg-muted">
              <p class="font-medium mb-2">The Challenge</p>
              <p class="text-sm text-muted-foreground">
                {{ currentPuzzle.description }}
              </p>
            </div>

            <div class="flex flex-wrap gap-2">
              <Badge v-for="tag in currentPuzzle.skill_tags" :key="tag" variant="secondary">
                {{ tag }}
              </Badge>
            </div>

            <TokenMeter :input-tokens="0" :output-tokens="0" :max-tokens="300" />

            <PromptInput
              v-model="prompt"
              placeholder="Craft an efficient prompt..."
              :disabled="gauntletStore.submitting"
            />

            <Button
              class="w-full"
              :disabled="!prompt.trim() || gauntletStore.submitting"
              @click="submitPrompt"
            >
              <Loader2 v-if="gauntletStore.submitting" class="h-4 w-4 mr-2 animate-spin" />
              {{ gauntletStore.submitting ? 'Submitting...' : 'Submit' }}
            </Button>
          </CardContent>
        </Card>

        <!-- Stats -->
        <div class="grid grid-cols-3 gap-4">
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold text-green-500">
                {{ stats ? Math.round(stats.win_rate) : 0 }}%
              </p>
              <p class="text-sm text-muted-foreground">Win Rate</p>
            </CardContent>
          </Card>
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold">
                {{ stats ? Math.round(stats.avg_tokens) : 0 }}
              </p>
              <p class="text-sm text-muted-foreground">Avg Tokens</p>
            </CardContent>
          </Card>
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold">{{ stats?.total_attempts ?? 0 }}</p>
              <p class="text-sm text-muted-foreground">Games</p>
            </CardContent>
          </Card>
        </div>
      </div>

      <!-- Ladder Sidebar -->
      <div class="space-y-6">
        <Card>
          <CardHeader>
            <CardTitle class="text-lg flex items-center gap-2">
              <Award class="h-5 w-5" />
              Rank Ladder
            </CardTitle>
          </CardHeader>
          <CardContent>
            <div class="space-y-2">
              <div
                v-for="level in levels"
                :key="level.level"
                :class="[
                  'flex items-center justify-between p-2 rounded-lg text-sm',
                  currentTier.level === level.level ? 'bg-primary/10 border border-primary' : '',
                ]"
              >
                <div class="flex items-center gap-2">
                  <div :class="['w-3 h-3 rounded-full', level.color]" />
                  <span>{{ level.name }}</span>
                </div>
                <span class="text-muted-foreground">{{ level.minRating }}+</span>
              </div>
            </div>
          </CardContent>
        </Card>

        <!-- Peak Rating -->
        <Card v-if="gauntletStore.rating">
          <CardContent class="py-6 text-center">
            <p class="text-sm text-muted-foreground mb-1">Peak Rating</p>
            <p class="text-2xl font-bold">{{ gauntletStore.rating.peak_rating }}</p>
          </CardContent>
        </Card>

        <!-- Current Streak -->
        <Card v-if="stats">
          <CardContent class="py-6 text-center">
            <p class="text-sm text-muted-foreground mb-1">Current Streak</p>
            <p class="text-2xl font-bold text-green-500">{{ stats.current_streak }}</p>
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
</template>
