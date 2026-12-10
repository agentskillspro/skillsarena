<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { UploadCloud, Terminal } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { useSession } from '@/stores/session'
import { useToasts } from '@/stores/toast'
import SkillEditor from '@/components/SkillEditor.vue'

const session = useSession()
const toasts = useToasts()
const router = useRouter()
const skillMd = ref(`---
name: my-skill
description: What this skill does, for whom, and when to use it. Use when the user asks to …
---

# My skill

Step-by-step instructions for the agent.
`)
const version = ref('')
const visibility = ref<'internal' | 'private'>('internal')
const suites = ref<any[]>([])
const chosen = ref<string[]>([])
const busy = ref(false)

onMounted(async () => {
  suites.value = (await api.get('/v1/showdown')).suites.filter((s: any) => s.enabled)
})

async function publish() {
  busy.value = true
  try {
    const r = await api.post('/v1/skills', { skill_md: skillMd.value, version: version.value || undefined, visibility: visibility.value, showdown: chosen.value })
    toasts.push(`Published ${r.ref} ${r.version}`, 'success')
    await session.refreshMe()
    const [h, n] = r.ref.slice(1).split('/')
    router.push(`/skills/${h}/${n}`)
  } catch (e) {
    toasts.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="grid gap-6 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
    <div>
      <h1 class="text-3xl font-bold tracking-tight">Publish a skill</h1>
      <p class="mb-6 mt-1 text-sm text-muted-foreground">It's published as <b class="text-foreground">@{{ session.me?.handle }}/&lt;name&gt;</b>, using the <code class="kbd">name</code> in its frontmatter. Versions can't be overwritten.</p>
      <SkillEditor v-model="skillMd" :rows="26" />
    </div>
    <aside class="space-y-4 lg:pt-20">
      <section class="space-y-4 rounded-xl border bg-card p-5">
        <label class="block text-sm">
          <span class="font-medium">Version</span>
          <input v-model="version" class="mt-1 w-full rounded-md border bg-background px-3 py-2 font-mono text-sm" placeholder="automatic (1.0.0, then next patch)" />
        </label>
        <fieldset class="text-sm">
          <legend class="font-medium">Who can see it</legend>
          <label class="mt-2 flex items-start gap-2"><input v-model="visibility" type="radio" value="internal" class="mt-1" /> <span>Everyone on this arena <span class="block text-xs text-muted-foreground">Colleagues can install it and it can enter Showdown.</span></span></label>
          <label class="mt-2 flex items-start gap-2"><input v-model="visibility" type="radio" value="private" class="mt-1" /> <span>Only me (and admins)</span></label>
        </fieldset>
        <fieldset v-if="visibility === 'internal' && suites.length" class="text-sm">
          <legend class="font-medium">Enter Showdown</legend>
          <p class="text-xs text-muted-foreground">Your skill runs on each suite's challenges and is ranked against other skills. A suite named after your skill is entered automatically.</p>
          <div class="mt-2 max-h-48 space-y-1 overflow-auto">
            <label v-for="s in suites" :key="s.id" class="flex items-center gap-2"><input v-model="chosen" type="checkbox" :value="s.id" /> {{ s.title }} <span class="text-xs text-muted-foreground">({{ s.entries }})</span></label>
          </div>
        </fieldset>
        <button class="flex w-full items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2.5 font-semibold text-primary-foreground disabled:opacity-50" :disabled="busy" @click="publish"><UploadCloud class="h-4 w-4" /> Publish</button>
      </section>
      <section class="rounded-xl border bg-card p-5 text-sm">
        <p class="mb-2 flex items-center gap-2 font-medium"><Terminal class="h-4 w-4" /> From a skill folder</p>
        <p class="text-muted-foreground">Skills with scripts or reference files publish best from the terminal:</p>
        <pre class="mt-2 rounded-md bg-muted p-3 font-mono text-xs">skillsarena login
skillsarena publish ./my-skill</pre>
      </section>
    </aside>
  </div>
</template>
