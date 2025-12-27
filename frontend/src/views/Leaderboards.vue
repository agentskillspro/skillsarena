<script setup lang="ts">
import { ref, onMounted, computed, watch } from 'vue'
import { useApi } from '@/composables/useApi'
import Card from '@/components/ui/card.vue'
import CardHeader from '@/components/ui/card-header.vue'
import CardTitle from '@/components/ui/card-title.vue'
import CardContent from '@/components/ui/card-content.vue'
import Badge from '@/components/ui/badge.vue'
import Button from '@/components/ui/button.vue'
import { Trophy, Medal, Calendar, Target, TrendingUp, RefreshCw, Crown } from 'lucide-vue-next'

type LeaderboardMode = 'daily' | 'gauntlet'
type TimePeriod = 'today' | 'week' | 'month' | 'all'

interface DailyEntry {
  rank: number
  player_id: string
  username: string
  score: number
  input_tokens: number
  output_tokens: number
}

interface AggregatedEntry {
  rank: number
  player_id: string
  username: string
  total_score: number
  puzzles_solved: number
  avg_score: number
}

interface GauntletEntry {
  rank: number
  player_id: string
  username: string
  rating: number
  games_played: number
  wins: number
  tier_name: string
}

const api = useApi()

const activeMode = ref<LeaderboardMode>('daily')
const activePeriod = ref<TimePeriod>('today')
const dailyLeaderboard = ref<DailyEntry[]>([])
const aggregatedLeaderboard = ref<AggregatedEntry[]>([])
const gauntletLeaderboard = ref<GauntletEntry[]>([])
const challengeDate = ref('')
const loading = ref(true)
const error = ref<string | null>(null)

const modes = [
  { id: 'daily' as LeaderboardMode, name: 'Daily Brief', icon: Calendar, color: 'text-blue-500' },
  { id: 'gauntlet' as LeaderboardMode, name: 'Token Gauntlet', icon: Target, color: 'text-green-500' },
]

const periods = [
  { id: 'today' as TimePeriod, name: 'Today', shortName: 'Today' },
  { id: 'week' as TimePeriod, name: 'This Week', shortName: 'Week' },
  { id: 'month' as TimePeriod, name: 'This Month', shortName: 'Month' },
  { id: 'all' as TimePeriod, name: 'All Time', shortName: 'All' },
]

onMounted(async () => {
  await loadLeaderboard()
})

watch([activeMode, activePeriod], async () => {
  await loadLeaderboard()
})

async function loadLeaderboard() {
  loading.value = true
  error.value = null

  try {
    if (activeMode.value === 'daily') {
      const data = await api.getLeaderboard(activePeriod.value)
      if (activePeriod.value === 'today') {
        dailyLeaderboard.value = data.entries
        aggregatedLeaderboard.value = []
        challengeDate.value = data.challenge_date || ''
      } else {
        aggregatedLeaderboard.value = data.entries
        dailyLeaderboard.value = []
        challengeDate.value = ''
      }
    } else if (activeMode.value === 'gauntlet') {
      const data = await api.getGauntletLeaderboard(activePeriod.value)
      gauntletLeaderboard.value = data.entries
    }
  } catch (e) {
    error.value = 'Failed to load leaderboard'
  } finally {
    loading.value = false
  }
}

const isAggregated = computed(() => activeMode.value === 'daily' && activePeriod.value !== 'today')

function getRankStyle(rank: number) {
  if (rank === 1) return 'text-yellow-500'
  if (rank === 2) return 'text-gray-400'
  if (rank === 3) return 'text-amber-600'
  return 'text-muted-foreground'
}

function getRankIcon(rank: number) {
  if (rank === 1) return Crown
  if (rank <= 3) return Medal
  return null
}

function getTierColor(tierName: string) {
  const colors: Record<string, string> = {
    'Bronze I': 'bg-amber-700',
    'Bronze II': 'bg-amber-700',
    'Silver I': 'bg-gray-400',
    'Silver II': 'bg-gray-400',
    'Gold I': 'bg-yellow-500',
    'Gold II': 'bg-yellow-500',
    'Platinum': 'bg-cyan-400',
    'Diamond': 'bg-blue-400',
    'Master': 'bg-purple-500',
    'Mythic': 'bg-red-500',
  }
  return colors[tierName] || 'bg-gray-500'
}

const currentLeaderboard = computed(() => {
  if (activeMode.value === 'daily') {
    return isAggregated.value ? aggregatedLeaderboard.value : dailyLeaderboard.value
  }
  if (activeMode.value === 'gauntlet') return gauntletLeaderboard.value
  return []
})

const isEmpty = computed(() => currentLeaderboard.value.length === 0)

const periodLabel = computed(() => {
  const p = periods.find(p => p.id === activePeriod.value)
  return p?.name || 'Today'
})
</script>

<template>
  <div class="max-w-4xl mx-auto">
    <!-- Header -->
    <div class="flex items-center justify-between mb-6">
      <div>
        <h1 class="text-3xl font-bold flex items-center gap-2">
          <Trophy class="h-8 w-8 text-yellow-500" />
          Leaderboards
        </h1>
        <p class="text-muted-foreground">
          See how you stack up against other players
        </p>
      </div>
      <Button variant="outline" size="sm" @click="loadLeaderboard" :disabled="loading">
        <RefreshCw :class="['h-4 w-4 mr-2', loading && 'animate-spin']" />
        Refresh
      </Button>
    </div>

    <!-- Mode Tabs -->
    <div class="flex flex-wrap gap-2 mb-4">
      <Button
        v-for="mode in modes"
        :key="mode.id"
        :variant="activeMode === mode.id ? 'default' : 'outline'"
        @click="activeMode = mode.id"
        class="flex items-center gap-2"
      >
        <component :is="mode.icon" :class="['h-4 w-4', activeMode === mode.id ? '' : mode.color]" />
        {{ mode.name }}
      </Button>
    </div>

    <!-- Time Period Tabs -->
    <div class="flex gap-1 mb-6 bg-muted p-1 rounded-lg w-fit">
      <button
        v-for="period in periods"
        :key="period.id"
        :class="[
          'px-3 py-1.5 text-sm font-medium rounded-md transition-colors',
          activePeriod === period.id
            ? 'bg-background text-foreground shadow-sm'
            : 'text-muted-foreground hover:text-foreground'
        ]"
        @click="activePeriod = period.id"
      >
        <span class="hidden sm:inline">{{ period.name }}</span>
        <span class="sm:hidden">{{ period.shortName }}</span>
      </button>
    </div>

    <!-- Daily Brief Leaderboard -->
    <Card v-if="activeMode === 'daily'">
      <CardHeader>
        <div class="flex items-center justify-between">
          <CardTitle class="flex items-center gap-2">
            <Calendar class="h-5 w-5 text-blue-500" />
            {{ isAggregated ? `Top Players - ${periodLabel}` : "Today's Top Players" }}
          </CardTitle>
          <Badge v-if="challengeDate" variant="secondary">{{ challengeDate }}</Badge>
        </div>
      </CardHeader>
      <CardContent>
        <div v-if="loading" class="text-center py-8 text-muted-foreground">
          <RefreshCw class="h-6 w-6 animate-spin mx-auto mb-2" />
          Loading...
        </div>
        <div v-else-if="error" class="text-center py-8 text-red-500">
          {{ error }}
        </div>
        <div v-else-if="isEmpty" class="text-center py-8 text-muted-foreground">
          {{ isAggregated ? 'No submissions in this period yet.' : 'No submissions yet today. Be the first!' }}
        </div>

        <!-- Today's single-day leaderboard -->
        <div v-else-if="!isAggregated" class="space-y-2">
          <div
            v-for="entry in dailyLeaderboard"
            :key="entry.player_id"
            class="flex items-center gap-4 p-3 rounded-lg hover:bg-muted/50 transition-colors"
          >
            <div :class="['text-2xl font-bold w-10 text-center', getRankStyle(entry.rank)]">
              <component
                v-if="getRankIcon(entry.rank)"
                :is="getRankIcon(entry.rank)"
                :class="['h-6 w-6 mx-auto', entry.rank === 1 && 'text-yellow-500']"
              />
              <span v-else>{{ entry.rank }}</span>
            </div>
            <div class="flex-1">
              <p class="font-medium">{{ entry.username }}</p>
              <p class="text-sm text-muted-foreground">
                {{ entry.input_tokens + entry.output_tokens }} tokens used
              </p>
            </div>
            <Badge variant="secondary" class="text-lg px-3 py-1">
              {{ entry.score }}
            </Badge>
          </div>
        </div>

        <!-- Aggregated multi-day leaderboard -->
        <div v-else class="space-y-2">
          <div
            v-for="entry in aggregatedLeaderboard"
            :key="entry.player_id"
            class="flex items-center gap-4 p-3 rounded-lg hover:bg-muted/50 transition-colors"
          >
            <div :class="['text-2xl font-bold w-10 text-center', getRankStyle(entry.rank)]">
              <component
                v-if="getRankIcon(entry.rank)"
                :is="getRankIcon(entry.rank)"
                :class="['h-6 w-6 mx-auto', entry.rank === 1 && 'text-yellow-500']"
              />
              <span v-else>{{ entry.rank }}</span>
            </div>
            <div class="flex-1">
              <p class="font-medium">{{ entry.username }}</p>
              <p class="text-sm text-muted-foreground">
                {{ entry.puzzles_solved }} puzzles &bull; avg {{ Math.round(entry.avg_score) }} pts
              </p>
            </div>
            <div class="text-right">
              <p class="text-xl font-bold">{{ entry.total_score }}</p>
              <p class="text-xs text-muted-foreground">total</p>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>

    <!-- Gauntlet Leaderboard -->
    <Card v-else-if="activeMode === 'gauntlet'">
      <CardHeader>
        <CardTitle class="flex items-center gap-2">
          <TrendingUp class="h-5 w-5 text-green-500" />
          {{ activePeriod === 'all' ? 'Rating Ladder' : `Active Players - ${periodLabel}` }}
        </CardTitle>
      </CardHeader>
      <CardContent>
        <div v-if="loading" class="text-center py-8 text-muted-foreground">
          <RefreshCw class="h-6 w-6 animate-spin mx-auto mb-2" />
          Loading...
        </div>
        <div v-else-if="error" class="text-center py-8 text-red-500">
          {{ error }}
        </div>
        <div v-else-if="isEmpty" class="text-center py-8 text-muted-foreground">
          No players on the ladder yet. Start playing to appear here!
        </div>
        <div v-else class="space-y-2">
          <div
            v-for="entry in gauntletLeaderboard"
            :key="entry.player_id"
            class="flex items-center gap-4 p-3 rounded-lg hover:bg-muted/50 transition-colors"
          >
            <div :class="['text-2xl font-bold w-10 text-center', getRankStyle(entry.rank)]">
              <component
                v-if="getRankIcon(entry.rank)"
                :is="getRankIcon(entry.rank)"
                :class="['h-6 w-6 mx-auto', entry.rank === 1 && 'text-yellow-500']"
              />
              <span v-else>{{ entry.rank }}</span>
            </div>
            <div class="flex-1">
              <div class="flex items-center gap-2">
                <p class="font-medium">{{ entry.username }}</p>
                <Badge :class="`${getTierColor(entry.tier_name)} text-white text-xs`">
                  {{ entry.tier_name }}
                </Badge>
              </div>
              <p class="text-sm text-muted-foreground">
                {{ entry.games_played }} games &bull; {{ entry.wins }} wins
              </p>
            </div>
            <div class="text-right">
              <p class="text-xl font-bold">{{ entry.rating }}</p>
              <p class="text-xs text-muted-foreground">rating</p>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>

    <!-- Mode Info -->
    <Card class="mt-6">
      <CardContent class="py-4">
        <div v-if="activeMode === 'daily'" class="flex items-start gap-3">
          <Calendar class="h-5 w-5 text-blue-500 mt-0.5" />
          <div>
            <p class="font-medium">About Daily Brief Rankings</p>
            <p v-if="activePeriod === 'today'" class="text-sm text-muted-foreground">
              Today's rankings are based on your efficiency score for today's puzzle.
              Higher scores mean you solved the puzzle with fewer tokens.
            </p>
            <p v-else class="text-sm text-muted-foreground">
              {{ periodLabel }} rankings show total accumulated scores across all daily puzzles.
              Players are ranked by total score, with average score as a tiebreaker.
            </p>
          </div>
        </div>
        <div v-else-if="activeMode === 'gauntlet'" class="flex items-start gap-3">
          <Target class="h-5 w-5 text-green-500 mt-0.5" />
          <div>
            <p class="font-medium">About Gauntlet Rankings</p>
            <p v-if="activePeriod === 'all'" class="text-sm text-muted-foreground">
              Gauntlet uses an Elo-style rating system. Your rating changes based on
              puzzle difficulty and your success rate. Climb through 10 tiers from
              Bronze to Mythic. Ratings are persistent and never reset.
            </p>
            <p v-else class="text-sm text-muted-foreground">
              Showing players who have been active {{ periodLabel.toLowerCase() }}. Rankings
              are based on current rating, filtered to show only recently active players.
            </p>
          </div>
        </div>
      </CardContent>
    </Card>
  </div>
</template>
