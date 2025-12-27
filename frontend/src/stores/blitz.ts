import { defineStore } from 'pinia'
import { ref, computed } from 'vue'

export type BlitzStatus = 'idle' | 'queued' | 'matched' | 'playing' | 'ended'

export interface BlitzPuzzle {
  id: string
  title: string
  description: string
  puzzle_type_name?: string
}

export interface PromptResult {
  response: string
  isCorrect: boolean
  inputTokens: number
  outputTokens: number
  turnNumber: number
}

export interface MatchResult {
  winnerId: string | null
  youWon: boolean
  yourTurns: number
  opponentTurns: number
}

export interface OpponentProgress {
  turns: number
  solved: boolean
}

export const useBlitzStore = defineStore('blitz', () => {
  // Connection state
  const status = ref<BlitzStatus>('idle')
  const connected = ref(false)
  const error = ref<string | null>(null)

  // Queue state
  const queuePosition = ref(0)

  // Match state
  const matchId = ref<string | null>(null)
  const puzzle = ref<BlitzPuzzle | null>(null)
  const opponentUsername = ref<string | null>(null)
  const timeLimit = ref(120)
  const timeRemaining = ref(120)

  // Game state
  const myTurns = ref(0)
  const mySolved = ref(false)
  const opponentTurns = ref(0)
  const opponentSolved = ref(false)
  const lastResult = ref<PromptResult | null>(null)
  const matchResult = ref<MatchResult | null>(null)

  // Prompt history for current match
  const promptHistory = ref<PromptResult[]>([])

  // Loading states
  const submitting = ref(false)

  // Computed
  const isInMatch = computed(() => status.value === 'matched' || status.value === 'playing')
  const isQueued = computed(() => status.value === 'queued')
  const matchEnded = computed(() => status.value === 'ended')

  // Actions
  function setConnected(value: boolean) {
    connected.value = value
    if (!value) {
      status.value = 'idle'
    }
  }

  function setQueueJoined(position: number) {
    status.value = 'queued'
    queuePosition.value = position
    error.value = null
  }

  function setQueueLeft() {
    status.value = 'idle'
    queuePosition.value = 0
  }

  function setMatchFound(data: {
    matchId: string
    puzzleId: string
    puzzleTitle: string
    puzzleDescription: string
    puzzleTypeName?: string
    opponentUsername: string
    timeLimit: number
  }) {
    status.value = 'matched'
    matchId.value = data.matchId
    puzzle.value = {
      id: data.puzzleId,
      title: data.puzzleTitle,
      description: data.puzzleDescription,
      puzzle_type_name: data.puzzleTypeName,
    }
    opponentUsername.value = data.opponentUsername
    timeLimit.value = data.timeLimit
    timeRemaining.value = data.timeLimit
    myTurns.value = 0
    mySolved.value = false
    opponentTurns.value = 0
    opponentSolved.value = false
    lastResult.value = null
    matchResult.value = null
    promptHistory.value = []
    error.value = null

    // Switch to playing after a brief "match found" display
    setTimeout(() => {
      if (status.value === 'matched') {
        status.value = 'playing'
      }
    }, 2000)
  }

  function setPromptResult(result: PromptResult) {
    lastResult.value = result
    myTurns.value = result.turnNumber
    if (result.isCorrect) {
      mySolved.value = true
    }
    promptHistory.value.push(result)
    submitting.value = false
  }

  function setOpponentProgress(progress: OpponentProgress) {
    opponentTurns.value = progress.turns
    opponentSolved.value = progress.solved
  }

  function setTimeRemaining(seconds: number) {
    timeRemaining.value = seconds
  }

  function setMatchEnded(result: MatchResult) {
    status.value = 'ended'
    matchResult.value = result
  }

  function setError(message: string) {
    error.value = message
    submitting.value = false
  }

  function startSubmitting() {
    submitting.value = true
    error.value = null
  }

  function reset() {
    status.value = 'idle'
    connected.value = false
    error.value = null
    queuePosition.value = 0
    matchId.value = null
    puzzle.value = null
    opponentUsername.value = null
    timeLimit.value = 120
    timeRemaining.value = 120
    myTurns.value = 0
    mySolved.value = false
    opponentTurns.value = 0
    opponentSolved.value = false
    lastResult.value = null
    matchResult.value = null
    promptHistory.value = []
    submitting.value = false
  }

  return {
    // State
    status,
    connected,
    error,
    queuePosition,
    matchId,
    puzzle,
    opponentUsername,
    timeLimit,
    timeRemaining,
    myTurns,
    mySolved,
    opponentTurns,
    opponentSolved,
    lastResult,
    matchResult,
    promptHistory,
    submitting,
    // Computed
    isInMatch,
    isQueued,
    matchEnded,
    // Actions
    setConnected,
    setQueueJoined,
    setQueueLeft,
    setMatchFound,
    setPromptResult,
    setOpponentProgress,
    setTimeRemaining,
    setMatchEnded,
    setError,
    startSubmitting,
    reset,
  }
})
