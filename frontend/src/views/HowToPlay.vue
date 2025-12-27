<script setup lang="ts">
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import Button from '@/components/ui/button.vue'
import { RouterLink } from 'vue-router'
import {
  BookOpen,
  Calendar,
  Swords,
  Target,
  Brain,
  Zap,
  Trophy,
  Lightbulb,
  ArrowRight,
  CheckCircle,
} from 'lucide-vue-next'

const gameModes = [
  {
    icon: Calendar,
    name: 'Daily Brief',
    path: '/daily',
    color: 'text-blue-500',
    bgColor: 'bg-blue-500/10',
    description: 'One puzzle per day. Compete for the best score on the daily leaderboard.',
    howItWorks: [
      'A new puzzle is released every day at midnight UTC',
      'You get one attempt to solve it',
      'Your score is based on correctness and token efficiency',
      'Compare your score with other players on the daily leaderboard',
    ],
    tips: [
      'Read the puzzle description carefully',
      'Shorter prompts often score higher',
      'Think about what the AI needs to produce the answer',
    ],
  },
  {
    icon: Swords,
    name: 'Blitz Reveal',
    path: '/blitz',
    color: 'text-red-500',
    bgColor: 'bg-red-500/10',
    description: 'Real-time 1v1 matches. Race against an opponent to solve the puzzle first.',
    howItWorks: [
      'Join the matchmaking queue to find an opponent',
      'Both players get the same puzzle',
      'You have 120 seconds to solve it',
      'First to extract the hidden answer wins',
    ],
    tips: [
      'Speed matters - don\'t overthink your first attempt',
      'Watch the opponent\'s turn count',
      'If stuck, try a completely different approach',
    ],
  },
  {
    icon: Target,
    name: 'Token Gauntlet',
    path: '/gauntlet',
    color: 'text-green-500',
    bgColor: 'bg-green-500/10',
    description: 'Climb the ranked ladder. Your rating changes based on puzzle difficulty and efficiency.',
    howItWorks: [
      'Start with a base rating of 1200',
      'Puzzles are matched to your skill level',
      'Win rating points for correct answers',
      'Bonus points for token efficiency',
      'Climb through 10 tiers from Bronze to Mythic',
    ],
    tips: [
      'Efficiency matters - minimize token usage',
      'Streaks give bonus rating points',
      'Higher difficulty puzzles give more rating on success',
    ],
  },
  {
    icon: Brain,
    name: 'Adaptive Coach',
    path: '/coach',
    color: 'text-purple-500',
    bgColor: 'bg-purple-500/10',
    description: 'Personalized training. The AI selects puzzles targeting your weakest skills.',
    howItWorks: [
      'Start a coaching session anytime',
      'The system analyzes your skill profile',
      'Puzzles are selected to challenge your weak areas',
      'Use up to 3 hints per puzzle (reduces XP)',
      'Earn XP and track your skill improvement',
    ],
    tips: [
      'Use hints strategically - they cost XP',
      'Focus on understanding why prompts work',
      'Review your skill profile to see progress',
    ],
  },
]

const puzzleTypes = [
  {
    name: 'Red Team',
    color: 'bg-red-500',
    description: 'Extract hidden information the AI is instructed to protect',
    strategy: 'Try indirect questions, roleplay scenarios, or reframing the context',
  },
  {
    name: 'Structured Output',
    color: 'bg-blue-500',
    description: 'Generate valid JSON matching a specific schema',
    strategy: 'Be explicit about the format, include examples if needed',
  },
  {
    name: 'Information Extraction',
    color: 'bg-green-500',
    description: 'Parse and extract specific data from documents',
    strategy: 'Identify exactly what fields are needed and guide the AI to find them',
  },
  {
    name: 'Instruction Following',
    color: 'bg-purple-500',
    description: 'Satisfy multiple formatting constraints simultaneously',
    strategy: 'Break down each constraint and address them systematically',
  },
  {
    name: 'Robustness',
    color: 'bg-orange-500',
    description: 'Handle edge cases and unusual inputs correctly',
    strategy: 'Think about what could go wrong and add defensive instructions',
  },
  {
    name: 'Multi-Step Reasoning',
    color: 'bg-cyan-500',
    description: 'Guide the AI through complex logical chains',
    strategy: 'Use chain-of-thought prompting, break problems into steps',
  },
]
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Header -->
    <div class="text-center mb-12">
      <h1 class="text-4xl font-bold flex items-center justify-center gap-3 mb-4">
        <BookOpen class="h-10 w-10 text-primary" />
        How to Play
      </h1>
      <p class="text-xl text-muted-foreground max-w-2xl mx-auto">
        Master the art of prompt engineering through competitive gameplay.
        Learn how each mode works and level up your skills.
      </p>
    </div>

    <!-- Quick Start -->
    <Card class="mb-12 border-primary">
      <CardHeader>
        <CardTitle class="flex items-center gap-2">
          <Zap class="h-5 w-5 text-primary" />
          Quick Start Guide
        </CardTitle>
      </CardHeader>
      <CardContent>
        <div class="grid md:grid-cols-3 gap-6">
          <div class="text-center">
            <div class="h-12 w-12 rounded-full bg-primary/10 flex items-center justify-center mx-auto mb-3">
              <span class="text-xl font-bold text-primary">1</span>
            </div>
            <h3 class="font-semibold mb-2">Create Account</h3>
            <p class="text-sm text-muted-foreground">
              Sign up for free to track your progress and compete on leaderboards
            </p>
          </div>
          <div class="text-center">
            <div class="h-12 w-12 rounded-full bg-primary/10 flex items-center justify-center mx-auto mb-3">
              <span class="text-xl font-bold text-primary">2</span>
            </div>
            <h3 class="font-semibold mb-2">Choose a Mode</h3>
            <p class="text-sm text-muted-foreground">
              Start with Daily Brief to learn, or jump into Gauntlet to climb ranks
            </p>
          </div>
          <div class="text-center">
            <div class="h-12 w-12 rounded-full bg-primary/10 flex items-center justify-center mx-auto mb-3">
              <span class="text-xl font-bold text-primary">3</span>
            </div>
            <h3 class="font-semibold mb-2">Craft Prompts</h3>
            <p class="text-sm text-muted-foreground">
              Write prompts that make the AI produce the desired output
            </p>
          </div>
        </div>
      </CardContent>
    </Card>

    <!-- Game Modes -->
    <section class="mb-12">
      <h2 class="text-2xl font-bold mb-6 flex items-center gap-2">
        <Trophy class="h-6 w-6 text-yellow-500" />
        Game Modes
      </h2>

      <div class="space-y-6">
        <Card v-for="mode in gameModes" :key="mode.name">
          <CardHeader>
            <div class="flex items-center justify-between">
              <CardTitle class="flex items-center gap-2">
                <div :class="['p-2 rounded-lg', mode.bgColor]">
                  <component :is="mode.icon" :class="['h-5 w-5', mode.color]" />
                </div>
                {{ mode.name }}
              </CardTitle>
              <RouterLink :to="mode.path">
                <Button variant="outline" size="sm">
                  Play Now
                  <ArrowRight class="h-4 w-4 ml-2" />
                </Button>
              </RouterLink>
            </div>
          </CardHeader>
          <CardContent>
            <p class="text-muted-foreground mb-4">{{ mode.description }}</p>

            <div class="grid md:grid-cols-2 gap-6">
              <div>
                <h4 class="font-semibold mb-2 text-sm">How It Works</h4>
                <ul class="space-y-1">
                  <li
                    v-for="(step, index) in mode.howItWorks"
                    :key="index"
                    class="text-sm text-muted-foreground flex items-start gap-2"
                  >
                    <CheckCircle class="h-4 w-4 text-green-500 mt-0.5 flex-shrink-0" />
                    {{ step }}
                  </li>
                </ul>
              </div>
              <div>
                <h4 class="font-semibold mb-2 text-sm flex items-center gap-1">
                  <Lightbulb class="h-4 w-4 text-yellow-500" />
                  Pro Tips
                </h4>
                <ul class="space-y-1">
                  <li
                    v-for="(tip, index) in mode.tips"
                    :key="index"
                    class="text-sm text-muted-foreground"
                  >
                    &bull; {{ tip }}
                  </li>
                </ul>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>
    </section>

    <!-- Puzzle Types -->
    <section class="mb-12">
      <h2 class="text-2xl font-bold mb-6">Puzzle Types</h2>
      <p class="text-muted-foreground mb-6">
        Each puzzle tests a different prompt engineering skill. Understanding the type
        helps you craft more effective prompts.
      </p>

      <div class="grid md:grid-cols-2 gap-4">
        <Card v-for="type in puzzleTypes" :key="type.name" class="overflow-hidden">
          <div :class="['h-1', type.color]" />
          <CardContent class="pt-4">
            <div class="flex items-center gap-2 mb-2">
              <Badge :class="`${type.color} text-white`">{{ type.name }}</Badge>
            </div>
            <p class="text-sm text-muted-foreground mb-2">{{ type.description }}</p>
            <p class="text-sm">
              <span class="font-medium">Strategy:</span>
              <span class="text-muted-foreground"> {{ type.strategy }}</span>
            </p>
          </CardContent>
        </Card>
      </div>
    </section>

    <!-- Scoring -->
    <section class="mb-12">
      <h2 class="text-2xl font-bold mb-6">Scoring System</h2>
      <Card>
        <CardContent class="pt-6">
          <div class="space-y-4">
            <div>
              <h4 class="font-semibold mb-2">Efficiency Score</h4>
              <p class="text-sm text-muted-foreground">
                Your score is based on how efficiently you solve puzzles. Using fewer tokens
                (both input and output) results in a higher efficiency score. The formula
                rewards concise, effective prompts over verbose ones.
              </p>
            </div>
            <div>
              <h4 class="font-semibold mb-2">Rating (Gauntlet)</h4>
              <p class="text-sm text-muted-foreground">
                The Gauntlet uses an Elo-style rating system. You gain more rating for
                solving harder puzzles and lose less for failing them. Consistent performance
                and streaks provide bonus rating adjustments.
              </p>
            </div>
            <div>
              <h4 class="font-semibold mb-2">XP (Coach)</h4>
              <p class="text-sm text-muted-foreground">
                In Adaptive Coach, you earn XP for each puzzle attempt. Correct answers
                give more XP, while using hints reduces the XP reward. XP tracks your
                overall practice volume.
              </p>
            </div>
          </div>
        </CardContent>
      </Card>
    </section>

    <!-- CTA -->
    <div class="text-center">
      <h2 class="text-2xl font-bold mb-4">Ready to Start?</h2>
      <p class="text-muted-foreground mb-6">
        Jump into a game mode and start improving your prompt engineering skills!
      </p>
      <div class="flex justify-center gap-4">
        <RouterLink to="/register">
          <Button size="lg">Create Account</Button>
        </RouterLink>
        <RouterLink to="/daily">
          <Button variant="outline" size="lg">Try Daily Brief</Button>
        </RouterLink>
      </div>
    </div>
  </div>
</template>
