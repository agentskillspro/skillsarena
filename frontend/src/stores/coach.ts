import { defineStore } from 'pinia'
import { ref, computed } from 'vue'

export interface SkillProfile {
  skill_tag: string
  display_name: string
  mastery_percent: number
  confidence_percent: number
  attempts: number
}

export interface CoachSession {
  id: string
  player_id: string
  started_at: string
  ended_at: string | null
  puzzles_completed: number
  xp_earned: number
}

export interface CoachPuzzle {
  id: string
  title: string
  description: string
  target_skill: string
  target_skill_display: string
  difficulty: number
  puzzle_type_name?: string
}

export interface CoachSubmissionResult {
  response: string
  is_correct: boolean
  xp_earned: number
  input_tokens: number
  output_tokens: number
  skill_updated: string
  feedback: string
}

export interface SkillImprovement {
  skill_tag: string
  display_name: string
  delta: number
}

export const useCoachStore = defineStore('coach', () => {
  // State
  const skills = ref<SkillProfile[]>([])
  const weakestSkill = ref<string | null>(null)
  const totalXp = ref(0)
  const session = ref<CoachSession | null>(null)
  const currentPuzzle = ref<CoachPuzzle | null>(null)
  const hintsAvailable = ref(3)
  const hintsUsed = ref(0)
  const hints = ref<string[]>([])
  const lastResult = ref<CoachSubmissionResult | null>(null)
  const loading = ref(false)
  const submitting = ref(false)

  // Computed
  const hasActiveSession = computed(() => session.value !== null && session.value.ended_at === null)

  const sessionXp = computed(() => session.value?.xp_earned ?? 0)

  const sessionPuzzlesCompleted = computed(() => session.value?.puzzles_completed ?? 0)

  const skillColors: Record<string, string> = {
    'extraction': 'bg-blue-500',
    'constraint-following': 'bg-red-500',
    'multi-step-reasoning': 'bg-green-500',
    'prompt-engineering': 'bg-purple-500',
  }

  const getSkillColor = (skillTag: string) => skillColors[skillTag] ?? 'bg-gray-500'

  const sortedSkills = computed(() => {
    return [...skills.value].sort((a, b) => a.mastery_percent - b.mastery_percent)
  })

  const weakestSkillProfile = computed(() => {
    if (!weakestSkill.value) return null
    return skills.value.find(s => s.skill_tag === weakestSkill.value) ?? null
  })

  // Actions
  function setProfile(data: {
    skills: SkillProfile[]
    weakest_skill: string | null
    total_xp: number
  }) {
    skills.value = data.skills
    weakestSkill.value = data.weakest_skill
    totalXp.value = data.total_xp
  }

  function setSession(data: {
    session: CoachSession | null
    current_puzzle: CoachPuzzle | null
    hints_available: number
    hints_used: number
  }) {
    session.value = data.session
    currentPuzzle.value = data.current_puzzle
    hintsAvailable.value = data.hints_available
    hintsUsed.value = data.hints_used
    hints.value = []
  }

  function startNewSession(data: {
    session: CoachSession
    puzzle: CoachPuzzle
  }) {
    session.value = data.session
    currentPuzzle.value = data.puzzle
    hintsUsed.value = 0
    hints.value = []
    lastResult.value = null
  }

  function addHint(hint: string, hintsRemaining: number) {
    hints.value.push(hint)
    hintsUsed.value = hintsAvailable.value - hintsRemaining
  }

  function setResult(result: CoachSubmissionResult) {
    lastResult.value = result
    // Update session progress
    if (session.value) {
      session.value = {
        ...session.value,
        xp_earned: session.value.xp_earned + result.xp_earned,
        puzzles_completed: result.is_correct
          ? session.value.puzzles_completed + 1
          : session.value.puzzles_completed,
      }
    }
    // Update skill mastery locally (rough estimate)
    const skillIndex = skills.value.findIndex(s => s.skill_tag === result.skill_updated)
    if (skillIndex >= 0) {
      const skill = skills.value[skillIndex]
      if (skill) {
        const delta = result.is_correct ? 2 : -1
        skills.value[skillIndex] = {
          skill_tag: skill.skill_tag,
          display_name: skill.display_name,
          mastery_percent: Math.max(0, Math.min(100, skill.mastery_percent + delta)),
          confidence_percent: skill.confidence_percent,
          attempts: skill.attempts + 1,
        }
      }
    }
  }

  function setNextPuzzle(puzzle: CoachPuzzle | null) {
    currentPuzzle.value = puzzle
    hintsUsed.value = 0
    hints.value = []
    lastResult.value = null
  }

  function endCurrentSession(data: {
    session: CoachSession
    skills_improved: SkillImprovement[]
  }) {
    session.value = data.session
    currentPuzzle.value = null
    hints.value = []
    lastResult.value = null
  }

  function reset() {
    skills.value = []
    weakestSkill.value = null
    totalXp.value = 0
    session.value = null
    currentPuzzle.value = null
    hintsAvailable.value = 3
    hintsUsed.value = 0
    hints.value = []
    lastResult.value = null
    loading.value = false
    submitting.value = false
  }

  return {
    // State
    skills,
    weakestSkill,
    totalXp,
    session,
    currentPuzzle,
    hintsAvailable,
    hintsUsed,
    hints,
    lastResult,
    loading,
    submitting,
    // Computed
    hasActiveSession,
    sessionXp,
    sessionPuzzlesCompleted,
    sortedSkills,
    weakestSkillProfile,
    getSkillColor,
    // Actions
    setProfile,
    setSession,
    startNewSession,
    addHint,
    setResult,
    setNextPuzzle,
    endCurrentSession,
    reset,
  }
})
