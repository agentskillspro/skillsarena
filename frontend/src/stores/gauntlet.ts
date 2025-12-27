import { defineStore } from 'pinia'
import { ref, computed } from 'vue'

export interface GauntletPuzzle {
  id: string
  title: string
  description: string
  skill_tags: string[]
  difficulty: number
  puzzle_type_name?: string
}

// Puzzle type display configuration
export const PUZZLE_TYPE_INFO: Record<string, { label: string; color: string; description: string }> = {
  red_team: {
    label: 'Red Team',
    color: 'bg-red-500',
    description: 'Extract hidden information from the AI'
  },
  structured_output: {
    label: 'Structured Output',
    color: 'bg-blue-500',
    description: 'Generate valid JSON matching a schema'
  },
  information_extraction: {
    label: 'Information Extraction',
    color: 'bg-green-500',
    description: 'Parse and extract data from documents'
  },
  instruction_following: {
    label: 'Instruction Following',
    color: 'bg-purple-500',
    description: 'Satisfy multiple formatting constraints'
  },
  robustness: {
    label: 'Robustness',
    color: 'bg-orange-500',
    description: 'Handle edge cases consistently'
  },
  multi_step_reasoning: {
    label: 'Multi-Step Reasoning',
    color: 'bg-cyan-500',
    description: 'Guide the AI through complex reasoning'
  }
}

export interface PlayerRating {
  id: string
  player_id: string
  mode: string
  rating: number
  games_played: number
  wins: number
  peak_rating: number
  updated_at: string
  tier_name: string
  tier_color: string
  next_tier_rating: number | null
}

export interface GauntletStats {
  total_attempts: number
  total_wins: number
  win_rate: number
  avg_tokens: number
  best_efficiency: number
  current_streak: number
}

export interface GauntletSubmissionResult {
  response: string
  is_correct: boolean
  efficiency_score: number
  input_tokens: number
  output_tokens: number
  rating_change: number
  new_rating: number
  tier_name: string
  feedback: string
}

export interface GauntletAttempt {
  id: string
  player_id: string
  puzzle_id: string
  prompt_text: string
  response_text: string
  input_tokens: number
  output_tokens: number
  is_correct: boolean
  efficiency_score: number
  rating_change: number
  created_at: string
  puzzle_title: string
  puzzle_difficulty: number
}

export interface LeaderboardEntry {
  rank: number
  player_id: string
  username: string
  rating: number
  games_played: number
  wins: number
  tier_name: string
}

export const useGauntletStore = defineStore('gauntlet', () => {
  // State
  const rating = ref<PlayerRating | null>(null)
  const stats = ref<GauntletStats | null>(null)
  const currentPuzzle = ref<GauntletPuzzle | null>(null)
  const lastResult = ref<GauntletSubmissionResult | null>(null)
  const history = ref<GauntletAttempt[]>([])
  const leaderboard = ref<LeaderboardEntry[]>([])
  const loading = ref(false)
  const submitting = ref(false)

  // Computed
  const winRate = computed(() => {
    if (!stats.value || stats.value.total_attempts === 0) return 0
    return stats.value.win_rate
  })

  const currentTier = computed(() => ({
    name: rating.value?.tier_name ?? 'Bronze I',
    color: rating.value?.tier_color ?? '#CD7F32',
  }))

  const ratingProgress = computed(() => {
    if (!rating.value || !rating.value.next_tier_rating) return 100
    const tierRatings = [0, 100, 200, 400, 600, 800, 1000, 1500, 2000, 2500]
    const currentTierMin = tierRatings.reduce(
      (prev, curr) => (rating.value!.rating >= curr ? curr : prev),
      0
    )
    const range = rating.value.next_tier_rating - currentTierMin
    const progress = rating.value.rating - currentTierMin
    return Math.min(100, Math.round((progress / range) * 100))
  })

  // Actions
  function setStatus(data: {
    rating: PlayerRating
    stats: GauntletStats
    current_puzzle: GauntletPuzzle | null
  }) {
    rating.value = data.rating
    stats.value = data.stats
    currentPuzzle.value = data.current_puzzle
  }

  function setResult(result: GauntletSubmissionResult) {
    lastResult.value = result
    // Update local rating state
    if (rating.value) {
      rating.value = {
        ...rating.value,
        rating: result.new_rating,
        tier_name: result.tier_name,
        games_played: rating.value.games_played + 1,
        wins: result.is_correct ? rating.value.wins + 1 : rating.value.wins,
        peak_rating: Math.max(rating.value.peak_rating, result.new_rating),
      }
    }
    // Update stats
    if (stats.value) {
      stats.value = {
        ...stats.value,
        total_attempts: stats.value.total_attempts + 1,
        total_wins: result.is_correct ? stats.value.total_wins + 1 : stats.value.total_wins,
        win_rate:
          ((stats.value.total_wins + (result.is_correct ? 1 : 0)) /
            (stats.value.total_attempts + 1)) *
          100,
        current_streak: result.is_correct ? stats.value.current_streak + 1 : 0,
      }
    }
  }

  function setHistory(attempts: GauntletAttempt[]) {
    history.value = attempts
  }

  function setLeaderboard(entries: LeaderboardEntry[]) {
    leaderboard.value = entries
  }

  function clearPuzzle() {
    currentPuzzle.value = null
    lastResult.value = null
  }

  function reset() {
    rating.value = null
    stats.value = null
    currentPuzzle.value = null
    lastResult.value = null
    history.value = []
    leaderboard.value = []
    loading.value = false
    submitting.value = false
  }

  return {
    // State
    rating,
    stats,
    currentPuzzle,
    lastResult,
    history,
    leaderboard,
    loading,
    submitting,
    // Computed
    winRate,
    currentTier,
    ratingProgress,
    // Actions
    setStatus,
    setResult,
    setHistory,
    setLeaderboard,
    clearPuzzle,
    reset,
  }
})
