import { defineStore } from 'pinia'
import { ref } from 'vue'

export interface Puzzle {
  id: string
  title: string
  description: string
  skill_tags: string[]
  difficulty: number
  puzzle_type_name?: string
}

export interface DailyChallenge {
  challenge_id: string
  challenge_date: string
  puzzle: Puzzle
}

export interface Submission {
  response: string
  is_correct: boolean
  score: number
  input_tokens: number
  output_tokens: number
  feedback: string
}

export interface LeaderboardEntry {
  rank: number
  player_id: string
  username: string
  score: number
  input_tokens: number
  output_tokens: number
  solved_at: string
}

export const useGameStore = defineStore('game', () => {
  const currentChallenge = ref<DailyChallenge | null>(null)
  const alreadySolved = ref(false)
  const lastSubmission = ref<Submission | null>(null)
  const leaderboard = ref<LeaderboardEntry[]>([])
  const loading = ref(false)

  function setChallenge(challenge: DailyChallenge, solved: boolean) {
    currentChallenge.value = challenge
    alreadySolved.value = solved
  }

  function setSubmission(submission: Submission) {
    lastSubmission.value = submission
    if (submission.is_correct) {
      alreadySolved.value = true
    }
  }

  function setLeaderboard(entries: LeaderboardEntry[]) {
    leaderboard.value = entries
  }

  function reset() {
    currentChallenge.value = null
    alreadySolved.value = false
    lastSubmission.value = null
    leaderboard.value = []
  }

  return {
    currentChallenge,
    alreadySolved,
    lastSubmission,
    leaderboard,
    loading,
    setChallenge,
    setSubmission,
    setLeaderboard,
    reset,
  }
})
