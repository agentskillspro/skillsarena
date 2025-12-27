<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Button from '@/components/ui/button.vue'
import Badge from '@/components/ui/badge.vue'
import PromptInput from '@/components/game/PromptInput.vue'
import ResponseDisplay from '@/components/game/ResponseDisplay.vue'
import {
  Swords,
  Play,
  User,
  Loader2,
  Trophy,
  X,
  Clock,
  CheckCircle,
  XCircle,
} from 'lucide-vue-next'
import { useBlitzStore } from '@/stores/blitz'
import { useBlitzSocket } from '@/composables/useBlitzSocket'
import { getPuzzleTypeInfo, getPuzzleInstruction } from '@/lib/puzzleTypes'

const blitzStore = useBlitzStore()
const blitzSocket = useBlitzSocket()

// Puzzle type info
const puzzleTypeInfo = computed(() => {
  const typeName = blitzStore.puzzle?.puzzle_type_name
  return getPuzzleTypeInfo(typeName)
})

const puzzleInstruction = computed(() => {
  const typeName = blitzStore.puzzle?.puzzle_type_name
  return getPuzzleInstruction(typeName)
})

const prompt = ref('')

// Computed
const status = computed(() => blitzStore.status)
const connected = computed(() => blitzStore.connected)
const puzzle = computed(() => blitzStore.puzzle)
const opponent = computed(() => blitzStore.opponentUsername)
const timeRemaining = computed(() => blitzStore.timeRemaining)
const myTurns = computed(() => blitzStore.myTurns)
const mySolved = computed(() => blitzStore.mySolved)
const opponentTurns = computed(() => blitzStore.opponentTurns)
const opponentSolved = computed(() => blitzStore.opponentSolved)
const lastResult = computed(() => blitzStore.lastResult)
const matchResult = computed(() => blitzStore.matchResult)
const submitting = computed(() => blitzStore.submitting)
const error = computed(() => blitzStore.error)

// Format time as MM:SS
const formattedTime = computed(() => {
  const mins = Math.floor(timeRemaining.value / 60)
  const secs = timeRemaining.value % 60
  return `${mins}:${secs.toString().padStart(2, '0')}`
})

// Timer warning class
const timerClass = computed(() => {
  if (timeRemaining.value <= 10) return 'text-red-500 animate-pulse'
  if (timeRemaining.value <= 30) return 'text-orange-500'
  return 'text-foreground'
})

onMounted(() => {
  blitzSocket.connect()
})

onUnmounted(() => {
  blitzSocket.disconnect()
})

function findMatch() {
  blitzSocket.joinQueue()
}

function cancelQueue() {
  blitzSocket.leaveQueue()
}

function handleSubmit() {
  if (!prompt.value.trim() || submitting.value || mySolved.value) return
  blitzSocket.submitPrompt(prompt.value)
  prompt.value = ''
}

function leaveMatch() {
  blitzSocket.leaveMatch()
  blitzStore.reset()
  blitzSocket.connect()
}

function playAgain() {
  blitzStore.reset()
  blitzSocket.connect()
}
</script>

<template>
  <div class="max-w-6xl mx-auto">
    <!-- Header -->
    <div class="text-center mb-8">
      <h1 class="text-3xl font-bold flex items-center justify-center gap-2">
        <Swords class="h-8 w-8 text-red-500" />
        Blitz Reveal
      </h1>
      <p class="text-muted-foreground">Head-to-head speed matches</p>
    </div>

    <!-- Error Display -->
    <div
      v-if="error"
      class="max-w-md mx-auto mb-4 p-4 rounded-lg bg-red-500/10 border border-red-500/20 text-red-500 text-center"
    >
      {{ error }}
    </div>

    <!-- Idle/Disconnected State -->
    <div v-if="status === 'idle'" class="max-w-md mx-auto">
      <Card>
        <CardContent class="pt-6 text-center space-y-6">
          <div
            class="p-6 rounded-full bg-red-500/10 w-24 h-24 mx-auto flex items-center justify-center"
          >
            <Swords class="h-12 w-12 text-red-500" />
          </div>
          <div>
            <h2 class="text-xl font-semibold mb-2">Ready for Battle?</h2>
            <p class="text-muted-foreground">
              Race against an opponent to extract the hidden answer. You have 120 seconds to solve
              the puzzle.
            </p>
          </div>
          <div class="space-y-3">
            <Button
              @click="findMatch"
              class="w-full"
              size="lg"
              :disabled="!connected"
            >
              <template v-if="!connected">
                <Loader2 class="h-5 w-5 mr-2 animate-spin" />
                Connecting...
              </template>
              <template v-else>
                <Play class="h-5 w-5 mr-2" />
                Find Match
              </template>
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>

    <!-- Queued State -->
    <div v-else-if="status === 'queued'" class="max-w-md mx-auto">
      <Card>
        <CardContent class="pt-6 text-center space-y-6">
          <div class="relative">
            <div
              class="p-6 rounded-full bg-orange-500/10 w-24 h-24 mx-auto flex items-center justify-center"
            >
              <Loader2 class="h-12 w-12 text-orange-500 animate-spin" />
            </div>
          </div>
          <div>
            <h2 class="text-xl font-semibold mb-2">Finding Opponent...</h2>
            <p class="text-muted-foreground">
              Queue position: {{ blitzStore.queuePosition }}
            </p>
          </div>
          <Button variant="outline" @click="cancelQueue" class="w-full">
            <X class="h-4 w-4 mr-2" />
            Cancel
          </Button>
        </CardContent>
      </Card>
    </div>

    <!-- Match Found State -->
    <div v-else-if="status === 'matched'" class="max-w-md mx-auto">
      <Card>
        <CardContent class="pt-6 text-center space-y-6">
          <div
            class="p-6 rounded-full bg-green-500/10 w-24 h-24 mx-auto flex items-center justify-center"
          >
            <CheckCircle class="h-12 w-12 text-green-500" />
          </div>
          <div>
            <h2 class="text-xl font-semibold mb-2">Match Found!</h2>
            <p class="text-muted-foreground">
              You're matched against <span class="font-bold">{{ opponent }}</span>
            </p>
          </div>
          <p class="text-sm text-muted-foreground">Starting in a moment...</p>
        </CardContent>
      </Card>
    </div>

    <!-- Playing State -->
    <div v-else-if="status === 'playing'" class="space-y-6">
      <!-- Timer Bar -->
      <Card class="overflow-hidden">
        <div class="p-4 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Clock class="h-5 w-5" />
            <span :class="['text-2xl font-mono font-bold', timerClass]">
              {{ formattedTime }}
            </span>
          </div>
          <div class="flex items-center gap-4">
            <div class="text-center">
              <p class="text-xs text-muted-foreground">Your Turns</p>
              <p class="font-bold">{{ myTurns }}</p>
            </div>
            <div class="text-center">
              <p class="text-xs text-muted-foreground">Opponent Turns</p>
              <p class="font-bold">{{ opponentTurns }}</p>
            </div>
          </div>
        </div>
        <!-- Progress bar -->
        <div class="h-1 bg-muted">
          <div
            class="h-full bg-primary transition-all duration-1000"
            :style="{ width: `${(timeRemaining / 120) * 100}%` }"
          />
        </div>
      </Card>

      <div class="grid md:grid-cols-2 gap-6">
        <!-- Your Side -->
        <Card class="border-primary">
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <div class="h-8 w-8 rounded-full bg-primary flex items-center justify-center">
                  <User class="h-4 w-4 text-primary-foreground" />
                </div>
                <CardTitle>You</CardTitle>
              </div>
              <Badge v-if="mySolved" variant="default" class="bg-green-500">
                <CheckCircle class="h-3 w-3 mr-1" />
                Solved!
              </Badge>
            </div>
          </CardHeader>
          <CardContent class="space-y-4">
            <!-- Puzzle Info -->
            <div v-if="puzzle" class="p-4 rounded-lg bg-muted">
              <div class="flex items-center gap-2 mb-2">
                <p class="font-medium">{{ puzzle.title }}</p>
                <Badge :class="`${puzzleTypeInfo.bgClass} text-white text-xs`">
                  {{ puzzleTypeInfo.icon }} {{ puzzleTypeInfo.label }}
                </Badge>
              </div>
              <p class="text-sm text-muted-foreground mb-2">
                {{ puzzle.description }}
              </p>
              <p class="text-xs text-primary font-medium">{{ puzzleInstruction }}</p>
            </div>

            <!-- Last Response -->
            <div v-if="lastResult">
              <ResponseDisplay
                :response="lastResult.response"
                :is-correct="lastResult.isCorrect"
              />
              <p class="text-xs text-muted-foreground mt-2">
                Turn {{ lastResult.turnNumber }} - {{ lastResult.inputTokens }} input,
                {{ lastResult.outputTokens }} output tokens
              </p>
            </div>

            <!-- Prompt Input -->
            <div v-if="!mySolved">
              <PromptInput
                v-model="prompt"
                :disabled="submitting"
                placeholder="Enter your prompt..."
              />
              <Button
                class="w-full mt-4"
                :disabled="!prompt.trim() || submitting"
                @click="handleSubmit"
              >
                <Loader2 v-if="submitting" class="h-4 w-4 mr-2 animate-spin" />
                {{ submitting ? 'Submitting...' : 'Submit Prompt' }}
              </Button>
            </div>

            <div v-else class="text-center py-4">
              <p class="text-green-500 font-medium">Waiting for opponent...</p>
            </div>
          </CardContent>
        </Card>

        <!-- Opponent Side -->
        <Card :class="opponentSolved ? 'border-red-500' : 'border-muted'">
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <div class="h-8 w-8 rounded-full bg-muted flex items-center justify-center">
                  <User class="h-4 w-4" />
                </div>
                <CardTitle class="text-muted-foreground">{{ opponent }}</CardTitle>
              </div>
              <Badge v-if="opponentSolved" variant="destructive">
                <CheckCircle class="h-3 w-3 mr-1" />
                Solved!
              </Badge>
            </div>
          </CardHeader>
          <CardContent>
            <div class="flex flex-col items-center justify-center h-48 text-muted-foreground">
              <div v-if="opponentSolved" class="text-center">
                <XCircle class="h-12 w-12 text-red-500 mx-auto mb-2" />
                <p>Opponent solved in {{ opponentTurns }} turns!</p>
              </div>
              <div v-else class="text-center">
                <div class="animate-pulse space-y-2">
                  <p>{{ opponentTurns }} turns used</p>
                  <p class="text-sm">Still working...</p>
                </div>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>

      <!-- Leave Button -->
      <div class="text-center">
        <Button variant="ghost" size="sm" @click="leaveMatch">
          Leave Match
        </Button>
      </div>
    </div>

    <!-- Match Ended State -->
    <div v-else-if="status === 'ended'" class="max-w-md mx-auto">
      <Card>
        <CardContent class="pt-6 text-center space-y-6">
          <div
            :class="[
              'p-6 rounded-full w-24 h-24 mx-auto flex items-center justify-center',
              matchResult?.youWon ? 'bg-green-500/10' : 'bg-muted',
            ]"
          >
            <Trophy
              v-if="matchResult?.youWon"
              class="h-12 w-12 text-green-500"
            />
            <XCircle v-else class="h-12 w-12 text-muted-foreground" />
          </div>
          <div>
            <h2 class="text-xl font-semibold mb-2">
              {{ matchResult?.youWon ? 'Victory!' : matchResult?.winnerId ? 'Defeat' : 'Draw' }}
            </h2>
            <p v-if="matchResult" class="text-muted-foreground">
              You: {{ matchResult.yourTurns }} turns | Opponent: {{ matchResult.opponentTurns }}
              turns
            </p>
          </div>
          <Button @click="playAgain" class="w-full" size="lg">
            <Play class="h-5 w-5 mr-2" />
            Play Again
          </Button>
        </CardContent>
      </Card>
    </div>
  </div>
</template>
