<script setup lang="ts">
import Card from '@/components/ui/card.vue'
import CardContent from '@/components/ui/card-content.vue'
import Button from '@/components/ui/button.vue'
import { RouterLink } from 'vue-router'
import {
  Zap,
  Target,
  Users,
  TrendingUp,
  Award,
  Brain,
  Shield,
  Sparkles,
} from 'lucide-vue-next'

const features = [
  {
    icon: Target,
    title: 'Real-World Skills',
    description:
      'Our puzzles are designed around actual prompt engineering challenges. The skills you develop here directly translate to building better AI applications.',
  },
  {
    icon: TrendingUp,
    title: 'Quantified Progress',
    description:
      'Track your improvement with detailed skill profiles, Elo ratings, and performance analytics. Know exactly where you stand and what to improve.',
  },
  {
    icon: Users,
    title: 'Competitive Community',
    description:
      'Compete on leaderboards, challenge others in real-time matches, and prove your skills in a community of prompt engineers.',
  },
  {
    icon: Brain,
    title: 'Adaptive Learning',
    description:
      'Our AI-powered coaching system identifies your weak areas and serves puzzles that challenge you at the right level.',
  },
]

const stats = [
  { value: '6', label: 'Puzzle Types' },
  { value: '4', label: 'Game Modes' },
  { value: '10', label: 'Rank Tiers' },
  { value: '24/7', label: 'Available' },
]
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Hero -->
    <div class="text-center mb-16">
      <div class="inline-flex items-center gap-2 px-4 py-2 rounded-full bg-primary/10 text-primary mb-6">
        <Zap class="h-4 w-4" />
        <span class="text-sm font-medium">The Prompt Engineering Arena</span>
      </div>
      <h1 class="text-4xl md:text-5xl font-bold mb-6">
        Master the Art of<br />
        <span class="text-primary">Prompt Engineering</span>
      </h1>
      <p class="text-xl text-muted-foreground max-w-2xl mx-auto mb-8">
        Prompt Arena is a competitive platform for developing and proving your prompt
        engineering skills. Through gamified challenges, you'll learn to communicate
        effectively with AI systems.
      </p>
      <div class="flex justify-center gap-4">
        <RouterLink to="/register">
          <Button size="lg">Get Started Free</Button>
        </RouterLink>
        <RouterLink to="/how-to-play">
          <Button variant="outline" size="lg">Learn More</Button>
        </RouterLink>
      </div>
    </div>

    <!-- Stats -->
    <div class="grid grid-cols-2 md:grid-cols-4 gap-4 mb-16">
      <Card v-for="stat in stats" :key="stat.label">
        <CardContent class="pt-6 text-center">
          <p class="text-3xl font-bold text-primary">{{ stat.value }}</p>
          <p class="text-sm text-muted-foreground">{{ stat.label }}</p>
        </CardContent>
      </Card>
    </div>

    <!-- Mission -->
    <section class="mb-16">
      <Card class="overflow-hidden">
        <div class="md:flex">
          <div class="md:w-1/3 bg-primary/5 p-8 flex items-center justify-center">
            <Award class="h-24 w-24 text-primary" />
          </div>
          <CardContent class="md:w-2/3 p-8">
            <h2 class="text-2xl font-bold mb-4">Our Mission</h2>
            <p class="text-muted-foreground mb-4">
              As AI becomes increasingly central to how we work and create, the ability to
              effectively communicate with AI systems becomes a critical skill. Yet there's
              been no good way to develop, measure, and prove this skill.
            </p>
            <p class="text-muted-foreground">
              Prompt Arena fills this gap by providing a structured, competitive environment
              where you can practice prompt engineering against real challenges, track your
              improvement, and demonstrate your abilities to employers and peers.
            </p>
          </CardContent>
        </div>
      </Card>
    </section>

    <!-- Features -->
    <section class="mb-16">
      <h2 class="text-2xl font-bold mb-8 text-center">Why Prompt Arena?</h2>
      <div class="grid md:grid-cols-2 gap-6">
        <Card v-for="feature in features" :key="feature.title">
          <CardContent class="pt-6">
            <div class="flex items-start gap-4">
              <div class="p-2 rounded-lg bg-primary/10">
                <component :is="feature.icon" class="h-6 w-6 text-primary" />
              </div>
              <div>
                <h3 class="font-semibold mb-2">{{ feature.title }}</h3>
                <p class="text-sm text-muted-foreground">{{ feature.description }}</p>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>
    </section>

    <!-- How It Works -->
    <section class="mb-16">
      <h2 class="text-2xl font-bold mb-8 text-center">How It Works</h2>
      <div class="relative">
        <div class="absolute left-1/2 top-0 bottom-0 w-px bg-border hidden md:block" />
        <div class="space-y-8">
          <div class="md:flex items-center gap-8">
            <div class="md:w-1/2 md:text-right mb-4 md:mb-0">
              <h3 class="font-semibold mb-2">1. Choose Your Challenge</h3>
              <p class="text-sm text-muted-foreground">
                Pick from four game modes: Daily Brief for casual play, Blitz for head-to-head
                competition, Gauntlet for ranked climbing, or Coach for personalized training.
              </p>
            </div>
            <div class="hidden md:flex h-8 w-8 rounded-full bg-primary text-primary-foreground items-center justify-center text-sm font-bold">
              1
            </div>
            <div class="md:w-1/2" />
          </div>
          <div class="md:flex items-center gap-8">
            <div class="md:w-1/2" />
            <div class="hidden md:flex h-8 w-8 rounded-full bg-primary text-primary-foreground items-center justify-center text-sm font-bold">
              2
            </div>
            <div class="md:w-1/2 mb-4 md:mb-0">
              <h3 class="font-semibold mb-2">2. Solve Puzzles</h3>
              <p class="text-sm text-muted-foreground">
                Each puzzle presents a scenario where you need to craft a prompt that makes
                the AI produce a specific output. The challenge varies by puzzle type.
              </p>
            </div>
          </div>
          <div class="md:flex items-center gap-8">
            <div class="md:w-1/2 md:text-right mb-4 md:mb-0">
              <h3 class="font-semibold mb-2">3. Get Scored</h3>
              <p class="text-sm text-muted-foreground">
                Your prompts are evaluated for correctness and efficiency. Use fewer tokens
                for a higher score. The AI evaluator provides feedback to help you improve.
              </p>
            </div>
            <div class="hidden md:flex h-8 w-8 rounded-full bg-primary text-primary-foreground items-center justify-center text-sm font-bold">
              3
            </div>
            <div class="md:w-1/2" />
          </div>
          <div class="md:flex items-center gap-8">
            <div class="md:w-1/2" />
            <div class="hidden md:flex h-8 w-8 rounded-full bg-primary text-primary-foreground items-center justify-center text-sm font-bold">
              4
            </div>
            <div class="md:w-1/2 mb-4 md:mb-0">
              <h3 class="font-semibold mb-2">4. Track & Improve</h3>
              <p class="text-sm text-muted-foreground">
                Monitor your skill profile, climb the leaderboards, and watch your rating
                grow as you master different puzzle types and prompt techniques.
              </p>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- Security -->
    <section class="mb-16">
      <Card>
        <CardContent class="pt-6">
          <div class="flex items-start gap-4">
            <div class="p-2 rounded-lg bg-green-500/10">
              <Shield class="h-6 w-6 text-green-500" />
            </div>
            <div>
              <h3 class="font-semibold mb-2">Fair Play & Security</h3>
              <p class="text-sm text-muted-foreground">
                All puzzles are evaluated by AI judges that understand semantic meaning,
                not just string matching. This ensures fair evaluation while preventing
                exploitation. Your data is encrypted and we never share your prompts
                with third parties.
              </p>
            </div>
          </div>
        </CardContent>
      </Card>
    </section>

    <!-- CTA -->
    <section class="text-center">
      <div class="inline-flex items-center gap-2 mb-4">
        <Sparkles class="h-5 w-5 text-yellow-500" />
        <span class="text-sm font-medium">Join thousands of prompt engineers</span>
      </div>
      <h2 class="text-2xl font-bold mb-4">Ready to Prove Your Skills?</h2>
      <p class="text-muted-foreground mb-6 max-w-xl mx-auto">
        Create your free account and start playing today. No credit card required.
      </p>
      <RouterLink to="/register">
        <Button size="lg">
          <Zap class="h-4 w-4 mr-2" />
          Start Playing Free
        </Button>
      </RouterLink>
    </section>
  </div>
</template>
