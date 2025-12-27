import { createRouter, createWebHistory } from 'vue-router'
import { useAuthStore } from '@/stores/auth'

const routes = [
  {
    path: '/',
    name: 'home',
    component: () => import('@/views/Home.vue'),
  },
  {
    path: '/login',
    name: 'login',
    component: () => import('@/views/Login.vue'),
  },
  {
    path: '/register',
    name: 'register',
    component: () => import('@/views/Register.vue'),
  },
  {
    path: '/dashboard',
    name: 'dashboard',
    component: () => import('@/views/Dashboard.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/profile',
    name: 'profile',
    component: () => import('@/views/Profile.vue'),
    meta: { requiresAuth: true },
  },
  // Game Modes
  {
    path: '/daily',
    name: 'daily',
    component: () => import('@/views/modes/DailyBrief.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/blitz',
    name: 'blitz',
    component: () => import('@/views/modes/BlitzReveal.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/gauntlet',
    name: 'gauntlet',
    component: () => import('@/views/modes/TokenGauntlet.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/coach',
    name: 'coach',
    component: () => import('@/views/modes/AdaptiveCoach.vue'),
    meta: { requiresAuth: true },
  },
  // Info Pages
  {
    path: '/leaderboards',
    name: 'leaderboards',
    component: () => import('@/views/Leaderboards.vue'),
  },
  {
    path: '/how-to-play',
    name: 'how-to-play',
    component: () => import('@/views/HowToPlay.vue'),
  },
  {
    path: '/about',
    name: 'about',
    component: () => import('@/views/About.vue'),
  },
  {
    path: '/faq',
    name: 'faq',
    component: () => import('@/views/FAQ.vue'),
  },
  // Admin
  {
    path: '/admin/puzzles',
    name: 'puzzle-generator',
    component: () => import('@/views/admin/PuzzleGenerator.vue'),
    meta: { requiresAuth: true },
  },
  // 404 Catch-all
  {
    path: '/:pathMatch(.*)*',
    name: 'not-found',
    component: () => import('@/views/NotFound.vue'),
  },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
  scrollBehavior(_to, _from, savedPosition) {
    if (savedPosition) {
      return savedPosition
    } else {
      return { top: 0 }
    }
  },
})

router.beforeEach(async (to, _from, next) => {
  const authStore = useAuthStore()

  // Try to fetch user if we have a token but no user data
  if (authStore.token && !authStore.user) {
    await authStore.fetchUser()
  }

  if (to.meta.requiresAuth && !authStore.isAuthenticated) {
    next({ name: 'login', query: { redirect: to.fullPath } })
  } else {
    next()
  }
})

export default router
