import { useAuthStore } from '@/stores/auth'
import { useUiStore } from '@/stores/ui'

const API_BASE = 'http://localhost:3000/api'

interface ApiOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE'
  body?: unknown
  requiresAuth?: boolean
}

export function useApi() {
  const authStore = useAuthStore()
  const uiStore = useUiStore()

  async function request<T>(endpoint: string, options: ApiOptions = {}): Promise<T> {
    const { method = 'GET', body, requiresAuth = true } = options

    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
    }

    if (requiresAuth && authStore.token) {
      headers['Authorization'] = `Bearer ${authStore.token}`
    }

    try {
      const response = await fetch(`${API_BASE}${endpoint}`, {
        method,
        headers,
        body: body ? JSON.stringify(body) : undefined,
      })

      const data = await response.json()

      if (!response.ok) {
        const message = data.error || 'An error occurred'
        uiStore.showToast(message, 'error')
        throw new Error(message)
      }

      return data
    } catch (error) {
      if (error instanceof Error) {
        throw error
      }
      throw new Error('Network error')
    }
  }

  // Auth endpoints
  async function register(username: string, email: string, password: string) {
    return request<{ token: string; player: any }>('/auth/register', {
      method: 'POST',
      body: { username, email, password },
      requiresAuth: false,
    })
  }

  async function login(email: string, password: string) {
    return request<{ token: string; player: any }>('/auth/login', {
      method: 'POST',
      body: { email, password },
      requiresAuth: false,
    })
  }

  // Daily Brief endpoints
  async function getDailyChallenge() {
    return request<{ challenge: any; already_solved: boolean }>('/daily')
  }

  async function submitPrompt(prompt: string) {
    return request<any>('/daily/submit', {
      method: 'POST',
      body: { prompt },
    })
  }

  type LeaderboardPeriod = 'today' | 'week' | 'month' | 'all'

  async function getLeaderboard(period: LeaderboardPeriod = 'today') {
    return request<{
      challenge_date?: string
      entries: any[]
      period: string
    }>(`/daily/leaderboard?period=${period}`)
  }

  // Player endpoints
  async function getPlayerStats(playerId: string) {
    return request<any>(`/players/${playerId}/stats`)
  }

  // Token Gauntlet endpoints
  async function getGauntletStatus() {
    return request<{
      rating: any
      stats: any
      current_puzzle: any | null
    }>('/gauntlet/status')
  }

  async function submitGauntletPrompt(puzzleId: string, prompt: string) {
    return request<{
      response: string
      is_correct: boolean
      efficiency_score: number
      input_tokens: number
      output_tokens: number
      rating_change: number
      new_rating: number
      tier_name: string
      feedback: string
    }>('/gauntlet/submit', {
      method: 'POST',
      body: { puzzle_id: puzzleId, prompt },
    })
  }

  async function getGauntletLeaderboard(period: LeaderboardPeriod = 'all') {
    return request<{
      entries: any[]
      period: string
    }>(`/gauntlet/leaderboard?period=${period}`)
  }

  async function getGauntletHistory() {
    return request<{ attempts: any[] }>('/gauntlet/history')
  }

  // Adaptive Coach endpoints
  async function getCoachProfile() {
    return request<{
      skills: any[]
      weakest_skill: string | null
      total_xp: number
    }>('/coach/profile')
  }

  async function getCoachSession() {
    return request<{
      session: any | null
      current_puzzle: any | null
      hints_available: number
      hints_used: number
    }>('/coach/session')
  }

  async function startCoachSession() {
    return request<{
      session: any
      puzzle: any
    }>('/coach/start', {
      method: 'POST',
      body: {},
    })
  }

  async function getCoachHint(puzzleId: string, hintNumber: number) {
    return request<{
      hint: string
      hints_remaining: number
    }>('/coach/hint', {
      method: 'POST',
      body: { puzzle_id: puzzleId, hint_number: hintNumber },
    })
  }

  async function submitCoachAttempt(puzzleId: string, prompt: string, hintsUsed: number) {
    return request<{
      response: string
      is_correct: boolean
      xp_earned: number
      input_tokens: number
      output_tokens: number
      skill_updated: string
      feedback: string
    }>('/coach/submit', {
      method: 'POST',
      body: { puzzle_id: puzzleId, prompt, hints_used: hintsUsed },
    })
  }

  async function getNextCoachPuzzle() {
    return request<any | null>('/coach/next')
  }

  async function endCoachSession() {
    return request<{
      session: any
      skills_improved: any[]
    }>('/coach/end', {
      method: 'POST',
      body: {},
    })
  }

  // Puzzle Generation endpoints
  interface GenerationRequest {
    skill_focus?: string
    difficulty_target: number
    theme?: string
    avoid_answers?: string[]
  }

  interface GeneratedPuzzle {
    title: string
    description: string
    system_prompt: string
    hidden_answer: string
    skill_tags: string[]
    difficulty: number
    hints: string[]
  }

  interface SolvabilityResult {
    is_solvable: boolean
    solution_prompt: string
    llm_response: string
    evaluation_result: {
      is_correct: boolean
      confidence: number
      reasoning: string
      partial_credit?: number
    }
  }

  async function generatePuzzle(params: GenerationRequest) {
    return request<{
      puzzle: GeneratedPuzzle
      solvability: SolvabilityResult | null
    }>('/puzzles/generate', {
      method: 'POST',
      body: params,
    })
  }

  async function generatePuzzleBatch(count: number, params: GenerationRequest) {
    return request<{
      puzzles: Array<{
        puzzle: GeneratedPuzzle
        solvability: SolvabilityResult | null
      }>
      failed_attempts: number
    }>('/puzzles/generate-batch', {
      method: 'POST',
      body: { count, ...params },
    })
  }

  async function testPuzzleSolvability(puzzleId: string) {
    return request<{
      puzzle_id: string
      solvability: SolvabilityResult
    }>(`/puzzles/${puzzleId}/test`, {
      method: 'POST',
      body: {},
    })
  }

  async function getPuzzlePoolStatus() {
    return request<{
      total_puzzles: number
      by_difficulty: {
        easy: number
        medium: number
        hard: number
        expert: number
      }
      by_skill: Array<{
        skill_tag: string
        count: number
      }>
      needs_restocking: boolean
    }>('/puzzles/pool-status')
  }

  async function saveGeneratedPuzzle(puzzle: GeneratedPuzzle, verified: boolean, model?: string) {
    return request<any>('/puzzles/save', {
      method: 'POST',
      body: { puzzle, verified, model },
    })
  }

  return {
    request,
    register,
    login,
    getDailyChallenge,
    submitPrompt,
    getLeaderboard,
    getPlayerStats,
    getGauntletStatus,
    submitGauntletPrompt,
    getGauntletLeaderboard,
    getGauntletHistory,
    getCoachProfile,
    getCoachSession,
    startCoachSession,
    getCoachHint,
    submitCoachAttempt,
    getNextCoachPuzzle,
    endCoachSession,
    // Puzzle generation
    generatePuzzle,
    generatePuzzleBatch,
    testPuzzleSolvability,
    getPuzzlePoolStatus,
    saveGeneratedPuzzle,
  }
}
