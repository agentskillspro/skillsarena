<script setup lang="ts">
import { ref } from 'vue'
import Card from '@/components/ui/card.vue'
import CardContent from '@/components/ui/card-content.vue'
import Button from '@/components/ui/button.vue'
import { RouterLink } from 'vue-router'
import { HelpCircle, ChevronDown, ChevronUp, MessageCircle } from 'lucide-vue-next'

interface FAQItem {
  question: string
  answer: string
  category: string
}

const faqs: FAQItem[] = [
  // Getting Started
  {
    category: 'Getting Started',
    question: 'What is Prompt Arena?',
    answer:
      'Prompt Arena is a competitive platform for developing and proving your prompt engineering skills. Through gamified challenges across multiple game modes, you learn to communicate effectively with AI systems while competing on leaderboards and tracking your progress.',
  },
  {
    category: 'Getting Started',
    question: 'Is Prompt Arena free to use?',
    answer:
      'Yes! Prompt Arena is completely free to play. Create an account and start solving puzzles immediately. All game modes and features are available to all users.',
  },
  {
    category: 'Getting Started',
    question: 'Do I need prior experience with AI or prompt engineering?',
    answer:
      'No prior experience is required. The puzzles range from beginner-friendly to expert-level. The Adaptive Coach mode is especially helpful for beginners as it provides hints and targets your specific skill gaps.',
  },
  // Game Modes
  {
    category: 'Game Modes',
    question: 'What is the Daily Brief?',
    answer:
      'Daily Brief is a once-per-day puzzle that all players attempt. A new puzzle is released at midnight UTC. You get one attempt to solve it, and your score is compared against other players on the daily leaderboard.',
  },
  {
    category: 'Game Modes',
    question: 'How does Blitz Reveal matchmaking work?',
    answer:
      'When you join the Blitz queue, the system looks for an opponent close to your rating. If no exact match is found, it gradually expands the rating range. Both players get the same puzzle and race to solve it within 120 seconds.',
  },
  {
    category: 'Game Modes',
    question: 'What are the rating tiers in Token Gauntlet?',
    answer:
      'There are 10 tiers: Bronze I, Bronze II, Silver I, Silver II, Gold I, Gold II, Platinum, Diamond, Master, and Mythic. You start at 1200 rating (Silver I) and move up or down based on your performance.',
  },
  {
    category: 'Game Modes',
    question: 'How does the Adaptive Coach select puzzles?',
    answer:
      'The coach uses a Bayesian skill tracking system (Thompson Sampling) to identify your weakest areas and select puzzles that will challenge and improve those specific skills. The more you play, the better it understands your skill profile.',
  },
  // Scoring & Rating
  {
    category: 'Scoring & Rating',
    question: 'How is my score calculated?',
    answer:
      'Your score is based on two factors: correctness and efficiency. Correct answers receive a base score, which is then adjusted based on token efficiency. Using fewer input and output tokens results in a higher score.',
  },
  {
    category: 'Scoring & Rating',
    question: 'What are tokens?',
    answer:
      'Tokens are the basic units that language models use to process text. Roughly, 1 token equals about 4 characters or 0.75 words. Both your prompt (input tokens) and the AI response (output tokens) count toward your efficiency score.',
  },
  {
    category: 'Scoring & Rating',
    question: 'How does the Elo rating system work?',
    answer:
      'Similar to chess, your rating changes based on puzzle difficulty and outcome. Solving a hard puzzle gains more rating than an easy one. Failing an easy puzzle loses more rating than failing a hard one. New players have more volatile ratings that stabilize over time.',
  },
  {
    category: 'Scoring & Rating',
    question: 'Do hints affect my score?',
    answer:
      'Yes, in Adaptive Coach mode. Each hint used reduces your XP reward by 25%. Using all 3 hints means you earn only 25% of the base XP for that puzzle. In other modes, there are no hints.',
  },
  // Puzzles
  {
    category: 'Puzzles',
    question: 'What types of puzzles are there?',
    answer:
      'There are 6 puzzle types: Red Team (extracting hidden info), Structured Output (generating valid JSON), Information Extraction (parsing documents), Instruction Following (meeting constraints), Robustness (handling edge cases), and Multi-Step Reasoning (complex logic chains).',
  },
  {
    category: 'Puzzles',
    question: 'How are puzzles evaluated?',
    answer:
      'Puzzles are evaluated by an AI judge that understands semantic meaning. This means your answer needs to be correct in substance, not just match an exact string. The evaluator provides feedback explaining why your answer was right or wrong.',
  },
  {
    category: 'Puzzles',
    question: 'Can I practice the same puzzle multiple times?',
    answer:
      'In Adaptive Coach, you may encounter the same puzzle again after some time. In Token Gauntlet, the system tries to avoid repeating recent puzzles. Daily Brief is one attempt only per day.',
  },
  // Technical
  {
    category: 'Technical',
    question: 'What AI model powers the puzzles?',
    answer:
      'The platform uses state-of-the-art language models for both gameplay (responding to your prompts) and evaluation (judging your answers). The specific model may vary but is optimized for fair and consistent evaluation.',
  },
  {
    category: 'Technical',
    question: 'Is there a character limit for prompts?',
    answer:
      'Yes, prompts are limited to 2000 characters. This is intentional - part of the skill is being concise. If you find yourself hitting the limit, try to express your instructions more efficiently.',
  },
  {
    category: 'Technical',
    question: 'Why did my answer get marked wrong when it seems correct?',
    answer:
      'The AI evaluator is designed to be strict but fair. Common issues include: the AI refused to reveal the answer (meaning your prompt didn\'t extract it), the format didn\'t match requirements, or the answer was incomplete. Check the feedback for specific guidance.',
  },
]

const categories = [...new Set(faqs.map((f) => f.category))]
const expandedItems = ref<Set<number>>(new Set())

function toggleItem(index: number) {
  if (expandedItems.value.has(index)) {
    expandedItems.value.delete(index)
  } else {
    expandedItems.value.add(index)
  }
}

function isExpanded(index: number): boolean {
  return expandedItems.value.has(index)
}

function getFaqsByCategory(category: string): { faq: FAQItem; index: number }[] {
  return faqs
    .map((faq, index) => ({ faq, index }))
    .filter(({ faq }) => faq.category === category)
}
</script>

<template>
  <div class="max-w-3xl mx-auto">
    <!-- Header -->
    <div class="text-center mb-12">
      <h1 class="text-4xl font-bold flex items-center justify-center gap-3 mb-4">
        <HelpCircle class="h-10 w-10 text-primary" />
        FAQ
      </h1>
      <p class="text-xl text-muted-foreground">
        Frequently asked questions about Prompt Arena
      </p>
    </div>

    <!-- FAQ Sections -->
    <div class="space-y-8">
      <section v-for="category in categories" :key="category">
        <h2 class="text-lg font-semibold mb-4 text-primary">{{ category }}</h2>
        <div class="space-y-2">
          <Card
            v-for="{ faq, index } in getFaqsByCategory(category)"
            :key="index"
            class="cursor-pointer hover:bg-muted/50 transition-colors"
            @click="toggleItem(index)"
          >
            <CardContent class="py-4">
              <div class="flex items-start justify-between gap-4">
                <div class="flex-1">
                  <h3 class="font-medium">{{ faq.question }}</h3>
                  <div
                    v-if="isExpanded(index)"
                    class="mt-3 text-sm text-muted-foreground"
                  >
                    {{ faq.answer }}
                  </div>
                </div>
                <component
                  :is="isExpanded(index) ? ChevronUp : ChevronDown"
                  class="h-5 w-5 text-muted-foreground flex-shrink-0"
                />
              </div>
            </CardContent>
          </Card>
        </div>
      </section>
    </div>

    <!-- Still have questions -->
    <Card class="mt-12">
      <CardContent class="py-8 text-center">
        <MessageCircle class="h-12 w-12 text-muted-foreground mx-auto mb-4" />
        <h3 class="text-lg font-semibold mb-2">Still have questions?</h3>
        <p class="text-muted-foreground mb-4">
          Can't find what you're looking for? Check out our detailed guide or get in touch.
        </p>
        <div class="flex justify-center gap-4">
          <RouterLink to="/how-to-play">
            <Button variant="outline">How to Play Guide</Button>
          </RouterLink>
          <a href="https://github.com/anthropics/claude-code/issues" target="_blank" rel="noopener">
            <Button>Report an Issue</Button>
          </a>
        </div>
      </CardContent>
    </Card>
  </div>
</template>
