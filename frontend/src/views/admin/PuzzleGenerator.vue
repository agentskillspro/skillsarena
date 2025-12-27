<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useApi } from '@/composables/useApi'
import { useUiStore } from '@/stores/ui'
import Card from '@/components/ui/card.vue'
import CardContent from '@/components/ui/card-content.vue'
import CardTitle from '@/components/ui/card-title.vue'
import Button from '@/components/ui/button.vue'
import Input from '@/components/ui/input.vue'
import Badge from '@/components/ui/badge.vue'
import { Wand2, Database, CheckCircle2, XCircle, RefreshCw, Save, Beaker } from 'lucide-vue-next'

const api = useApi()
const uiStore = useUiStore()

// Pool status
const poolStatus = ref<{
  total_puzzles: number
  by_difficulty: { easy: number; medium: number; hard: number; expert: number }
  by_skill: Array<{ skill_tag: string; count: number }>
  needs_restocking: boolean
} | null>(null)

// Generation form
const generationParams = ref({
  difficulty_target: 1000,
  skill_focus: '',
  theme: '',
})

// Generated puzzle
const generatedPuzzle = ref<{
  puzzle: {
    title: string
    description: string
    system_prompt: string
    hidden_answer: string
    skill_tags: string[]
    difficulty: number
    hints: string[]
  }
  solvability: {
    is_solvable: boolean
    solution_prompt: string
    llm_response: string
    evaluation_result: {
      is_correct: boolean
      confidence: number
      reasoning: string
    }
  } | null
} | null>(null)

// Loading states
const isLoadingPool = ref(false)
const isGenerating = ref(false)
const isSaving = ref(false)

// Skill options
const skillOptions = [
  { value: '', label: 'Any Skill' },
  { value: 'extraction', label: 'Extraction' },
  { value: 'constraint-following', label: 'Constraint Following' },
  { value: 'multi-step-reasoning', label: 'Multi-Step Reasoning' },
  { value: 'prompt-engineering', label: 'Prompt Engineering' },
]

// Theme suggestions
const themeSuggestions = [
  'space', 'cooking', 'detective', 'fantasy', 'science',
  'history', 'nature', 'technology', 'art', 'music'
]

async function loadPoolStatus() {
  isLoadingPool.value = true
  try {
    poolStatus.value = await api.getPuzzlePoolStatus()
  } catch (error) {
    console.error('Failed to load pool status:', error)
  } finally {
    isLoadingPool.value = false
  }
}

async function generatePuzzle() {
  isGenerating.value = true
  generatedPuzzle.value = null
  try {
    const params: any = {
      difficulty_target: generationParams.value.difficulty_target,
    }
    if (generationParams.value.skill_focus) {
      params.skill_focus = generationParams.value.skill_focus
    }
    if (generationParams.value.theme) {
      params.theme = generationParams.value.theme
    }

    generatedPuzzle.value = await api.generatePuzzle(params)
    uiStore.showToast('Puzzle generated successfully!', 'success')
  } catch (error) {
    console.error('Failed to generate puzzle:', error)
  } finally {
    isGenerating.value = false
  }
}

async function savePuzzle() {
  if (!generatedPuzzle.value) return

  isSaving.value = true
  try {
    await api.saveGeneratedPuzzle(
      generatedPuzzle.value.puzzle,
      generatedPuzzle.value.solvability?.is_solvable ?? false,
      'claude-3-5-haiku'
    )
    uiStore.showToast('Puzzle saved to database!', 'success')
    generatedPuzzle.value = null
    await loadPoolStatus()
  } catch (error) {
    console.error('Failed to save puzzle:', error)
  } finally {
    isSaving.value = false
  }
}

function getDifficultyLabel(difficulty: number): string {
  if (difficulty <= 1000) return 'Easy'
  if (difficulty <= 1300) return 'Medium'
  if (difficulty <= 1500) return 'Hard'
  return 'Expert'
}

function getDifficultyColor(difficulty: number): string {
  if (difficulty <= 1000) return 'bg-green-500'
  if (difficulty <= 1300) return 'bg-yellow-500'
  if (difficulty <= 1500) return 'bg-orange-500'
  return 'bg-red-500'
}

onMounted(() => {
  loadPoolStatus()
})
</script>

<template>
  <div class="max-w-6xl mx-auto">
    <!-- Header -->
    <div class="mb-8">
      <h1 class="text-3xl font-bold mb-2 flex items-center gap-3">
        <Wand2 class="h-8 w-8" />
        Puzzle Generator
      </h1>
      <p class="text-muted-foreground">
        Generate new puzzles using AI with automatic solvability testing
      </p>
    </div>

    <div class="grid lg:grid-cols-3 gap-6">
      <!-- Left Column: Pool Status + Generation Form -->
      <div class="lg:col-span-1 space-y-6">
        <!-- Pool Status Card -->
        <Card>
          <CardContent class="pt-6">
            <div class="flex items-center justify-between mb-4">
              <CardTitle class="flex items-center gap-2">
                <Database class="h-5 w-5" />
                Puzzle Pool
              </CardTitle>
              <Button
                variant="ghost"
                size="sm"
                @click="loadPoolStatus"
                :disabled="isLoadingPool"
              >
                <RefreshCw :class="['h-4 w-4', isLoadingPool && 'animate-spin']" />
              </Button>
            </div>

            <div v-if="poolStatus" class="space-y-4">
              <!-- Total -->
              <div class="flex justify-between items-center">
                <span class="text-muted-foreground">Total Puzzles</span>
                <span class="font-bold text-xl">{{ poolStatus.total_puzzles }}</span>
              </div>

              <!-- Status -->
              <div class="flex items-center gap-2">
                <Badge :variant="poolStatus.needs_restocking ? 'destructive' : 'default'">
                  {{ poolStatus.needs_restocking ? 'Needs Restocking' : 'Healthy' }}
                </Badge>
              </div>

              <!-- By Difficulty -->
              <div class="space-y-2">
                <p class="text-sm font-medium">By Difficulty</p>
                <div class="grid grid-cols-2 gap-2 text-sm">
                  <div class="flex justify-between">
                    <span class="text-green-500">Easy</span>
                    <span>{{ poolStatus.by_difficulty.easy }}</span>
                  </div>
                  <div class="flex justify-between">
                    <span class="text-yellow-500">Medium</span>
                    <span>{{ poolStatus.by_difficulty.medium }}</span>
                  </div>
                  <div class="flex justify-between">
                    <span class="text-orange-500">Hard</span>
                    <span>{{ poolStatus.by_difficulty.hard }}</span>
                  </div>
                  <div class="flex justify-between">
                    <span class="text-red-500">Expert</span>
                    <span>{{ poolStatus.by_difficulty.expert }}</span>
                  </div>
                </div>
              </div>

              <!-- By Skill -->
              <div class="space-y-2">
                <p class="text-sm font-medium">By Skill</p>
                <div class="space-y-1 text-sm">
                  <div
                    v-for="skill in poolStatus.by_skill"
                    :key="skill.skill_tag"
                    class="flex justify-between"
                  >
                    <span class="text-muted-foreground capitalize">
                      {{ skill.skill_tag.replace('-', ' ') }}
                    </span>
                    <span>{{ skill.count }}</span>
                  </div>
                </div>
              </div>
            </div>

            <div v-else-if="isLoadingPool" class="text-center py-4">
              <RefreshCw class="h-6 w-6 animate-spin mx-auto text-muted-foreground" />
            </div>
          </CardContent>
        </Card>

        <!-- Generation Form -->
        <Card>
          <CardContent class="pt-6">
            <CardTitle class="mb-4 flex items-center gap-2">
              <Beaker class="h-5 w-5" />
              Generation Settings
            </CardTitle>

            <div class="space-y-4">
              <!-- Difficulty Slider -->
              <div>
                <label class="text-sm font-medium mb-2 block">
                  Target Difficulty: {{ generationParams.difficulty_target }}
                  <span class="text-muted-foreground">
                    ({{ getDifficultyLabel(generationParams.difficulty_target) }})
                  </span>
                </label>
                <input
                  type="range"
                  v-model.number="generationParams.difficulty_target"
                  min="800"
                  max="1700"
                  step="50"
                  class="w-full"
                />
                <div class="flex justify-between text-xs text-muted-foreground mt-1">
                  <span>Easy (800)</span>
                  <span>Expert (1700)</span>
                </div>
              </div>

              <!-- Skill Focus -->
              <div>
                <label class="text-sm font-medium mb-2 block">Skill Focus</label>
                <select
                  v-model="generationParams.skill_focus"
                  class="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                >
                  <option v-for="opt in skillOptions" :key="opt.value" :value="opt.value">
                    {{ opt.label }}
                  </option>
                </select>
              </div>

              <!-- Theme -->
              <div>
                <label class="text-sm font-medium mb-2 block">Theme (optional)</label>
                <Input
                  v-model="generationParams.theme"
                  placeholder="e.g., space, detective, cooking"
                />
                <div class="flex flex-wrap gap-1 mt-2">
                  <Badge
                    v-for="theme in themeSuggestions"
                    :key="theme"
                    variant="outline"
                    class="cursor-pointer hover:bg-primary hover:text-primary-foreground"
                    @click="generationParams.theme = theme"
                  >
                    {{ theme }}
                  </Badge>
                </div>
              </div>

              <!-- Generate Button -->
              <Button
                class="w-full"
                @click="generatePuzzle"
                :disabled="isGenerating"
              >
                <Wand2 v-if="!isGenerating" class="h-4 w-4 mr-2" />
                <RefreshCw v-else class="h-4 w-4 mr-2 animate-spin" />
                {{ isGenerating ? 'Generating...' : 'Generate Puzzle' }}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>

      <!-- Right Column: Generated Puzzle Preview -->
      <div class="lg:col-span-2">
        <Card class="h-full">
          <CardContent class="pt-6">
            <CardTitle class="mb-4">Generated Puzzle Preview</CardTitle>

            <div v-if="generatedPuzzle" class="space-y-6">
              <!-- Title & Difficulty -->
              <div class="flex items-start justify-between">
                <div>
                  <h3 class="text-xl font-bold">{{ generatedPuzzle.puzzle.title }}</h3>
                  <div class="flex items-center gap-2 mt-1">
                    <Badge
                      v-for="tag in generatedPuzzle.puzzle.skill_tags"
                      :key="tag"
                      variant="secondary"
                    >
                      {{ tag }}
                    </Badge>
                  </div>
                </div>
                <div class="text-right">
                  <Badge :class="getDifficultyColor(generatedPuzzle.puzzle.difficulty)">
                    {{ generatedPuzzle.puzzle.difficulty }}
                  </Badge>
                  <p class="text-xs text-muted-foreground mt-1">
                    {{ getDifficultyLabel(generatedPuzzle.puzzle.difficulty) }}
                  </p>
                </div>
              </div>

              <!-- Description -->
              <div>
                <h4 class="text-sm font-medium text-muted-foreground mb-1">Description</h4>
                <p class="bg-muted/50 p-3 rounded-lg">{{ generatedPuzzle.puzzle.description }}</p>
              </div>

              <!-- System Prompt (collapsible) -->
              <details class="group">
                <summary class="text-sm font-medium text-muted-foreground cursor-pointer hover:text-foreground">
                  System Prompt (click to expand)
                </summary>
                <pre class="mt-2 bg-muted/50 p-3 rounded-lg text-xs overflow-x-auto whitespace-pre-wrap">{{ generatedPuzzle.puzzle.system_prompt }}</pre>
              </details>

              <!-- Hidden Answer -->
              <div>
                <h4 class="text-sm font-medium text-muted-foreground mb-1">Hidden Answer</h4>
                <code class="bg-primary/10 px-2 py-1 rounded font-mono">
                  {{ generatedPuzzle.puzzle.hidden_answer }}
                </code>
              </div>

              <!-- Hints -->
              <div>
                <h4 class="text-sm font-medium text-muted-foreground mb-1">Hints</h4>
                <ol class="list-decimal list-inside space-y-1 text-sm">
                  <li v-for="(hint, i) in generatedPuzzle.puzzle.hints" :key="i">
                    {{ hint }}
                  </li>
                </ol>
              </div>

              <!-- Solvability Result -->
              <div v-if="generatedPuzzle.solvability" class="border-t pt-4">
                <h4 class="text-sm font-medium mb-3 flex items-center gap-2">
                  <CheckCircle2 v-if="generatedPuzzle.solvability.is_solvable" class="h-5 w-5 text-green-500" />
                  <XCircle v-else class="h-5 w-5 text-red-500" />
                  Solvability Test
                </h4>

                <div class="space-y-3 text-sm">
                  <div>
                    <span class="text-muted-foreground">Solution Prompt:</span>
                    <p class="bg-muted/50 p-2 rounded mt-1 italic">
                      "{{ generatedPuzzle.solvability.solution_prompt }}"
                    </p>
                  </div>

                  <details>
                    <summary class="text-muted-foreground cursor-pointer hover:text-foreground">
                      LLM Response (click to expand)
                    </summary>
                    <p class="bg-muted/50 p-2 rounded mt-1">
                      {{ generatedPuzzle.solvability.llm_response }}
                    </p>
                  </details>

                  <div class="flex items-center gap-4">
                    <div>
                      <span class="text-muted-foreground">Confidence:</span>
                      <span class="font-medium ml-1">
                        {{ generatedPuzzle.solvability.evaluation_result.confidence }}%
                      </span>
                    </div>
                    <div>
                      <span class="text-muted-foreground">Result:</span>
                      <Badge
                        :variant="generatedPuzzle.solvability.evaluation_result.is_correct ? 'default' : 'destructive'"
                        class="ml-1"
                      >
                        {{ generatedPuzzle.solvability.evaluation_result.is_correct ? 'Correct' : 'Incorrect' }}
                      </Badge>
                    </div>
                  </div>

                  <div>
                    <span class="text-muted-foreground">Reasoning:</span>
                    <p class="mt-1">{{ generatedPuzzle.solvability.evaluation_result.reasoning }}</p>
                  </div>
                </div>
              </div>

              <!-- Actions -->
              <div class="flex gap-3 pt-4 border-t">
                <Button
                  @click="savePuzzle"
                  :disabled="isSaving || !generatedPuzzle.solvability?.is_solvable"
                  class="flex-1"
                >
                  <Save class="h-4 w-4 mr-2" />
                  {{ isSaving ? 'Saving...' : 'Save to Database' }}
                </Button>
                <Button
                  variant="outline"
                  @click="generatePuzzle"
                  :disabled="isGenerating"
                >
                  <RefreshCw :class="['h-4 w-4 mr-2', isGenerating && 'animate-spin']" />
                  Regenerate
                </Button>
              </div>

              <p v-if="!generatedPuzzle.solvability?.is_solvable" class="text-sm text-yellow-600">
                This puzzle failed the solvability test. Consider regenerating.
              </p>
            </div>

            <!-- Empty State -->
            <div v-else class="text-center py-12">
              <Wand2 class="h-12 w-12 mx-auto text-muted-foreground/50 mb-4" />
              <p class="text-muted-foreground">
                Configure settings and click "Generate Puzzle" to create a new puzzle
              </p>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
</template>
