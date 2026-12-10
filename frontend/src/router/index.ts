import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import { useSession } from '@/stores/session'

const routes: RouteRecordRaw[] = [
  { path: '/', name: 'home', component: () => import('@/views/Home.vue') },
  { path: '/login', name: 'login', component: () => import('@/views/Login.vue'), meta: { public: true } },
  { path: '/device', name: 'device', component: () => import('@/views/Device.vue') },
  { path: '/daily', name: 'daily', component: () => import('@/views/Daily.vue') },
  { path: '/ladder', name: 'ladder', component: () => import('@/views/Ladder.vue') },
  { path: '/live', name: 'live', component: () => import('@/views/HeadToHead.vue') },
  { path: '/coach', name: 'coach', component: () => import('@/views/Coach.vue') },
  { path: '/challenges', name: 'challenges', component: () => import('@/views/Challenges.vue') },
  { path: '/play/:pack/:id', name: 'play', component: () => import('@/views/Play.vue') },
  { path: '/runs/:id', name: 'run', component: () => import('@/views/RunPage.vue') },
  { path: '/skills', name: 'skills', component: () => import('@/views/Skills.vue') },
  { path: '/skills/:handle/:name', name: 'skill', component: () => import('@/views/SkillDetail.vue') },
  { path: '/publish', name: 'publish', component: () => import('@/views/Publish.vue') },
  { path: '/showdown', name: 'showdown', component: () => import('@/views/Showdown.vue') },
  { path: '/showdown/:suite', name: 'suite', component: () => import('@/views/ShowdownSuite.vue') },
  { path: '/leaderboards', name: 'leaderboards', component: () => import('@/views/Leaderboards.vue') },
  { path: '/me', name: 'me', component: () => import('@/views/Profile.vue') },
  { path: '/u/:handle', name: 'user', component: () => import('@/views/Profile.vue') },
  { path: '/admin', name: 'admin', component: () => import('@/views/admin/Admin.vue'), meta: { admin: true } },
  { path: '/:pathMatch(.*)*', name: 'not-found', component: () => import('@/views/NotFound.vue'), meta: { public: true } },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
  scrollBehavior: (_to, _from, saved) => saved ?? { top: 0 },
})

router.beforeEach(async (to) => {
  const session = useSession()
  if (!session.loaded) {
    try {
      await session.load()
    } catch {
      // The API is down: show the page; it will show the error.
      return true
    }
  }
  // Connected arenas are internal: everything but the login page needs an account.
  if (!session.solo && !session.signedIn && !to.meta.public) {
    return { name: 'login', query: { next: to.fullPath } }
  }
  if (to.name === 'login' && session.signedIn) {
    return { path: (to.query.next as string) || '/' }
  }
  if (to.meta.admin && !session.isAdmin) {
    return { name: 'home' }
  }
  return true
})

export default router
