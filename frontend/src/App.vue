<script setup lang="ts">
import { RouterView } from 'vue-router'
import NavBar from '@/components/layout/NavBar.vue'
import ToastContainer from '@/components/layout/ToastContainer.vue'
import { useSession } from '@/stores/session'

const session = useSession()
</script>

<template>
  <div class="flex min-h-screen flex-col">
    <NavBar />
    <div v-if="session.loaded && session.instance && !session.instance.ready" class="border-b border-warning/30 bg-[hsl(var(--warning))]/10 px-4 py-2 text-center text-sm">
      No model is configured yet, so challenges can't run.
      <span v-if="session.isAdmin">Set <code class="kbd">SKILLSARENA_LLM</code> (for example <code class="kbd">anthropic/claude-opus-5-5</code>, or a local model with <code class="kbd">openai-compatible/…</code>) and restart.</span>
      <span v-else>Ask an arena admin to set one up.</span>
    </div>
    <main class="mx-auto w-full max-w-7xl flex-1 px-4 py-8">
      <RouterView />
    </main>
    <footer class="border-t py-6 text-center text-xs text-muted-foreground">
      skillsarena {{ session.instance?.version }} · part of
      <a href="https://www.agentskillspro.com" class="underline underline-offset-2 hover:text-foreground" target="_blank" rel="noopener">AgentSkillsPro</a>
      · <a href="https://skillsarena.agentskillspro.com/docs/" class="underline underline-offset-2 hover:text-foreground" target="_blank" rel="noopener">docs</a>
    </footer>
    <ToastContainer />
  </div>
</template>
