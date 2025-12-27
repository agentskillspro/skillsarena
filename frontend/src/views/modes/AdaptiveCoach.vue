<script setup lang="ts">
import { ref, onMounted, computed } from 'vue'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Button from '@/components/ui/button.vue'
import Badge from '@/components/ui/badge.vue'
import PromptInput from '@/components/game/PromptInput.vue'
import { Brain, Lightbulb, Target, ChevronRight, HelpCircle, Play, Square, Loader2, CheckCircle, XCircle } from 'lucide-vue-next'
import { useApi } from '@/composables/useApi'
import { useCoachStore } from '@/stores/coach'
import { useUiStore } from '@/stores/ui'
import { getPuzzleTypeInfo, getPuzzleInstruction } from '@/lib/puzzleTypes'

const api = useApi()
const coachStore = useCoachStore()
const uiStore = useUiStore()

// Puzzle type info
const puzzleTypeInfo = computed(() => {
  const typeName = coachStore.currentPuzzle?.puzzle_type_name
  return getPuzzleTypeInfo(typeName)
})

const puzzleInstruction = computed(() => {
  const typeName = coachStore.currentPuzzle?.puzzle_type_name
  return getPuzzleInstruction(typeName)
})

const prompt = ref('')
const maxHints = 3

// Load initial data
onMounted(async () => {
  await loadProfile()
  await loadSession()
})

async function loadProfile() {
  coachStore.loading = true
  try {
    const data = await api.getCoachProfile()
    coachStore.setProfile(data)
  } catch (error) {
    console.error('Failed to load profile:', error)
  } finally {
    coachStore.loading = false
  }
}

async function loadSession() {
  try {
    const data = await api.getCoachSession()
    coachStore.setSession(data)
  } catch (error) {
    console.error('Failed to load session:', error)
  }
}

async function startSession() {
  coachStore.loading = true
  try {
    const data = await api.startCoachSession()
    coachStore.startNewSession(data)
    uiStore.showToast('Coaching session started!', 'success')
  } catch (error) {
    console.error('Failed to start session:', error)
  } finally {
    coachStore.loading = false
  }
}

async function endSession() {
  coachStore.loading = true
  try {
    const data = await api.endCoachSession()
    coachStore.endCurrentSession(data)
    uiStore.showToast(`Session ended! Earned ${data.session.xp_earned} XP`, 'success')
    // Reload profile to get updated skill scores
    await loadProfile()
  } catch (error) {
    console.error('Failed to end session:', error)
  } finally {
    coachStore.loading = false
  }
}

async function useHint() {
  if (!coachStore.currentPuzzle) return
  if (coachStore.hintsUsed >= maxHints) return

  try {
    const data = await api.getCoachHint(
      coachStore.currentPuzzle.id,
      coachStore.hintsUsed + 1
    )
    coachStore.addHint(data.hint, data.hints_remaining)
  } catch (error) {
    console.error('Failed to get hint:', error)
  }
}

async function submitPrompt() {
  if (!coachStore.currentPuzzle || !prompt.value.trim()) return

  coachStore.submitting = true
  try {
    const data = await api.submitCoachAttempt(
      coachStore.currentPuzzle.id,
      prompt.value,
      coachStore.hintsUsed
    )
    coachStore.setResult(data)
    prompt.value = ''
  } catch (error) {
    console.error('Failed to submit:', error)
  } finally {
    coachStore.submitting = false
  }
}

async function nextPuzzle() {
  coachStore.loading = true
  try {
    const puzzle = await api.getNextCoachPuzzle()
    coachStore.setNextPuzzle(puzzle)
  } catch (error) {
    console.error('Failed to get next puzzle:', error)
  } finally {
    coachStore.loading = false
  }
}

const hintsRemaining = computed(() => maxHints - coachStore.hintsUsed)

const currentSkillColor = computed(() => {
  if (!coachStore.currentPuzzle) return 'bg-purple-500'
  return coachStore.getSkillColor(coachStore.currentPuzzle.target_skill)
})
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Header -->
    <div class="flex items-center justify-between mb-8">
      <div>
        <h1 class="text-3xl font-bold flex items-center gap-2">
          <Brain class="h-8 w-8 text-purple-500" />
          Adaptive Coach
        </h1>
        <p class="text-muted-foreground">Personalized training powered by Bayesian skill tracking</p>
      </div>
      <div class="flex items-center gap-4">
        <div class="text-right">
          <span class="text-sm text-muted-foreground">Total XP</span>
          <p class="font-bold text-purple-500">{{ coachStore.totalXp }}</p>
        </div>
        <Button
          v-if="!coachStore.hasActiveSession"
          @click="startSession"
          :disabled="coachStore.loading"
        >
          <Play class="h-4 w-4 mr-2" />
          Start Session
        </Button>
        <Button
          v-else
          variant="outline"
          @click="endSession"
          :disabled="coachStore.loading"
        >
          <Square class="h-4 w-4 mr-2" />
          End Session
        </Button>
      </div>
    </div>

    <!-- Loading State -->
    <div v-if="coachStore.loading && !coachStore.currentPuzzle" class="flex items-center justify-center py-20">
      <Loader2 class="h-8 w-8 animate-spin text-purple-500" />
    </div>

    <!-- No Session State -->
    <div v-else-if="!coachStore.hasActiveSession" class="grid lg:grid-cols-3 gap-6">
      <div class="lg:col-span-2">
        <Card class="text-center py-12">
          <CardContent>
            <Brain class="h-16 w-16 mx-auto text-purple-500 mb-4" />
            <h2 class="text-xl font-bold mb-2">Start Your Training</h2>
            <p class="text-muted-foreground mb-6 max-w-md mx-auto">
              The adaptive coach analyzes your skill profile and selects puzzles
              optimized for your learning using Thompson Sampling.
            </p>
            <Button @click="startSession" :disabled="coachStore.loading">
              <Play class="h-4 w-4 mr-2" />
              Begin Coaching Session
            </Button>
          </CardContent>
        </Card>
      </div>

      <!-- Skills Sidebar (always show) -->
      <div>
        <Card>
          <CardHeader>
            <CardTitle class="text-lg">Skill Profile</CardTitle>
          </CardHeader>
          <CardContent>
            <div v-if="coachStore.skills.length === 0" class="text-center text-muted-foreground py-4">
              Complete puzzles to build your skill profile
            </div>
            <div v-else class="space-y-4">
              <div v-for="skill in coachStore.sortedSkills" :key="skill.skill_tag" class="space-y-1">
                <div class="flex justify-between text-sm">
                  <span>{{ skill.display_name }}</span>
                  <span class="text-muted-foreground">{{ skill.mastery_percent }}%</span>
                </div>
                <div class="h-2 bg-muted rounded-full overflow-hidden">
                  <div
                    :class="['h-full transition-all', coachStore.getSkillColor(skill.skill_tag)]"
                    :style="{ width: `${skill.mastery_percent}%` }"
                  />
                </div>
                <div class="flex justify-between text-xs text-muted-foreground">
                  <span>{{ skill.attempts }} attempts</span>
                  <span>{{ skill.confidence_percent }}% confident</span>
                </div>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>

    <!-- Active Session -->
    <div v-else class="grid lg:grid-cols-3 gap-6">
      <!-- Main Content -->
      <div class="lg:col-span-2 space-y-6">
        <!-- Current Puzzle -->
        <Card v-if="coachStore.currentPuzzle" class="border-purple-500">
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <Target class="h-5 w-5 text-purple-500" />
                <CardTitle>{{ coachStore.currentPuzzle.title }}</CardTitle>
              </div>
              <div class="flex items-center gap-2">
                <Badge :class="`${puzzleTypeInfo.bgClass} text-white text-xs`">
                  {{ puzzleTypeInfo.icon }} {{ puzzleTypeInfo.label }}
                </Badge>
                <Badge :class="currentSkillColor" variant="secondary">
                  {{ coachStore.currentPuzzle.target_skill_display }}
                </Badge>
              </div>
            </div>
          </CardHeader>
          <CardContent class="space-y-4">
            <div class="p-4 rounded-lg bg-muted">
              <p class="text-sm text-muted-foreground">
                {{ coachStore.currentPuzzle.description }}
              </p>
              <div class="mt-2 flex items-center gap-2">
                <Badge variant="outline">Difficulty: {{ coachStore.currentPuzzle.difficulty }}</Badge>
              </div>
            </div>
            <div class="p-3 rounded-lg bg-primary/5 border border-primary/20">
              <p class="text-sm font-medium text-primary">{{ puzzleInstruction }}</p>
            </div>

            <!-- Hint System -->
            <div class="flex items-center justify-between p-3 rounded-lg bg-yellow-500/10 border border-yellow-500/20">
              <div class="flex items-center gap-2">
                <Lightbulb class="h-5 w-5 text-yellow-500" />
                <span class="text-sm">Hints available: {{ hintsRemaining }}/{{ maxHints }}</span>
                <span class="text-xs text-muted-foreground">(XP penalty: 25% per hint)</span>
              </div>
              <Button
                variant="outline"
                size="sm"
                :disabled="coachStore.hintsUsed >= maxHints || coachStore.lastResult !== null"
                @click="useHint"
              >
                <HelpCircle class="h-4 w-4 mr-1" />
                Get Hint
              </Button>
            </div>

            <!-- Displayed Hints -->
            <div v-if="coachStore.hints.length > 0" class="space-y-2">
              <div
                v-for="(hint, index) in coachStore.hints"
                :key="index"
                class="p-3 rounded-lg bg-muted text-sm"
              >
                <span class="font-medium">Hint {{ index + 1 }}:</span> {{ hint }}
              </div>
            </div>

            <!-- Result Display -->
            <div v-if="coachStore.lastResult" class="space-y-3">
              <div
                :class="[
                  'p-4 rounded-lg border',
                  coachStore.lastResult.is_correct
                    ? 'bg-green-500/10 border-green-500/20'
                    : 'bg-red-500/10 border-red-500/20'
                ]"
              >
                <div class="flex items-center gap-2 mb-2">
                  <CheckCircle v-if="coachStore.lastResult.is_correct" class="h-5 w-5 text-green-500" />
                  <XCircle v-else class="h-5 w-5 text-red-500" />
                  <span class="font-medium">{{ coachStore.lastResult.feedback }}</span>
                </div>
                <p class="text-sm text-muted-foreground">
                  AI Response: {{ coachStore.lastResult.response }}
                </p>
                <div class="mt-2 flex gap-4 text-xs text-muted-foreground">
                  <span>Input: {{ coachStore.lastResult.input_tokens }} tokens</span>
                  <span>Output: {{ coachStore.lastResult.output_tokens }} tokens</span>
                </div>
              </div>

              <Button @click="nextPuzzle" class="w-full" :disabled="coachStore.loading">
                <ChevronRight class="h-4 w-4 mr-2" />
                Next Puzzle
              </Button>
            </div>

            <!-- Prompt Input (only show if no result yet) -->
            <div v-else>
              <PromptInput
                v-model="prompt"
                :placeholder="`Practice your ${coachStore.currentPuzzle.target_skill_display} skills...`"
                :disabled="coachStore.submitting"
              />
              <Button
                class="w-full mt-4"
                @click="submitPrompt"
                :disabled="!prompt.trim() || coachStore.submitting"
              >
                <Loader2 v-if="coachStore.submitting" class="h-4 w-4 mr-2 animate-spin" />
                Submit
              </Button>
            </div>
          </CardContent>
        </Card>

        <!-- No Puzzle Available -->
        <Card v-else class="text-center py-12">
          <CardContent>
            <p class="text-muted-foreground">No more puzzles available. Great work!</p>
            <Button variant="outline" class="mt-4" @click="endSession">
              End Session
            </Button>
          </CardContent>
        </Card>

        <!-- Session Stats -->
        <div class="grid grid-cols-3 gap-4">
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold text-purple-500">+{{ coachStore.sessionXp }}</p>
              <p class="text-sm text-muted-foreground">XP This Session</p>
            </CardContent>
          </Card>
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold">{{ coachStore.sessionPuzzlesCompleted }}</p>
              <p class="text-sm text-muted-foreground">Puzzles Completed</p>
            </CardContent>
          </Card>
          <Card>
            <CardContent class="pt-6 text-center">
              <p class="text-3xl font-bold text-green-500">{{ coachStore.hintsUsed }}</p>
              <p class="text-sm text-muted-foreground">Hints Used</p>
            </CardContent>
          </Card>
        </div>
      </div>

      <!-- Skills Sidebar -->
      <div class="space-y-6">
        <Card>
          <CardHeader>
            <CardTitle class="text-lg">Skill Profile</CardTitle>
          </CardHeader>
          <CardContent>
            <div v-if="coachStore.skills.length === 0" class="text-center text-muted-foreground py-4">
              Complete puzzles to build your skill profile
            </div>
            <div v-else class="space-y-4">
              <div v-for="skill in coachStore.sortedSkills" :key="skill.skill_tag" class="space-y-1">
                <div class="flex justify-between text-sm">
                  <span>{{ skill.display_name }}</span>
                  <span class="text-muted-foreground">{{ skill.mastery_percent }}%</span>
                </div>
                <div class="h-2 bg-muted rounded-full overflow-hidden">
                  <div
                    :class="['h-full transition-all', coachStore.getSkillColor(skill.skill_tag)]"
                    :style="{ width: `${skill.mastery_percent}%` }"
                  />
                </div>
              </div>
            </div>
          </CardContent>
        </Card>

        <!-- Focus Area -->
        <Card v-if="coachStore.weakestSkillProfile">
          <CardHeader>
            <CardTitle class="text-lg flex items-center gap-2">
              <Target class="h-4 w-4 text-red-500" />
              Focus Area
            </CardTitle>
          </CardHeader>
          <CardContent>
            <p class="text-sm text-muted-foreground mb-2">
              Based on your performance, we recommend focusing on:
            </p>
            <div class="p-3 rounded-lg bg-muted">
              <p class="font-medium">{{ coachStore.weakestSkillProfile.display_name }}</p>
              <p class="text-sm text-muted-foreground">
                {{ coachStore.weakestSkillProfile.mastery_percent }}% mastery
              </p>
            </div>
          </CardContent>
        </Card>

        <!-- Session Info -->
        <Card>
          <CardHeader>
            <CardTitle class="text-lg">Current Session</CardTitle>
          </CardHeader>
          <CardContent class="space-y-2 text-sm">
            <div class="flex justify-between">
              <span class="text-muted-foreground">Status</span>
              <Badge variant="secondary" class="bg-green-500/20 text-green-500">Active</Badge>
            </div>
            <div class="flex justify-between">
              <span class="text-muted-foreground">Puzzles</span>
              <span>{{ coachStore.sessionPuzzlesCompleted }}</span>
            </div>
            <div class="flex justify-between">
              <span class="text-muted-foreground">XP Earned</span>
              <span class="text-purple-500">{{ coachStore.sessionXp }}</span>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
</template>
