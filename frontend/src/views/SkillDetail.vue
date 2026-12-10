<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { Copy, Trophy, Download, Lock, FileText } from 'lucide-vue-next'
import { api } from '@/lib/api'
import { renderMarkdown, splitFrontmatter } from '@/lib/markdown'
import { ago } from '@/lib/format'
import { useToasts } from '@/stores/toast'

const route = useRoute()
const toasts = useToasts()
const s = ref<any>(null)
const suites = ref<any[]>([])
const entering = ref('')

async function load() {
  s.value = await api.get(`/v1/skills/${route.params.handle}/${route.params.name}`)
  if (s.value.owned) suites.value = (await api.get('/v1/showdown')).suites.filter((x: any) => x.enabled)
}
onMounted(load)

const body = computed(() => (s.value?.latest ? renderMarkdown(splitFrontmatter(s.value.latest.skill_md).body) : ''))
const front = computed(() => (s.value?.latest ? splitFrontmatter(s.value.latest.skill_md).front : ''))

function copy(text: string) {
  navigator.clipboard?.writeText(text)
  toasts.push('Copied', 'success')
}

async function enter() {
  if (!entering.value) return
  try {
    await api.post(`/v1/skills/${route.params.handle}/${route.params.name}/showdown`, { suite: entering.value })
    toasts.push('Entered. Results appear when its runs finish.', 'success')
    await load()
  } catch (e) {
    toasts.error(e)
  }
}
</script>

<template>
  <div v-if="s" class="grid gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
    <div class="space-y-6">
      <header>
        <p class="text-sm text-muted-foreground"><RouterLink :to="`/u/${s.handle}`" class="hover:text-primary">@{{ s.handle }}</RouterLink> /</p>
        <h1 class="flex items-center gap-3 text-3xl font-bold tracking-tight">{{ s.name }} <Lock v-if="s.visibility === 'private'" class="h-5 w-5 text-muted-foreground" /></h1>
        <p class="mt-2 max-w-2xl text-muted-foreground">{{ s.description }}</p>
      </header>
      <section class="rounded-xl border bg-card">
        <div class="flex items-center justify-between border-b px-4 py-2 text-xs">
          <span class="font-mono text-muted-foreground">SKILL.md · {{ s.latest?.version }}</span>
          <button class="inline-flex items-center gap-1 text-muted-foreground hover:text-foreground" @click="copy(s.latest.skill_md)"><Copy class="h-3.5 w-3.5" /> Copy</button>
        </div>
        <pre v-if="front" class="overflow-x-auto whitespace-pre-wrap break-words border-b bg-muted/30 px-4 py-3 font-mono text-xs text-muted-foreground">---
{{ front }}
---</pre>
        <div class="prose-brief px-5 py-4" v-html="body" />
        <div v-if="s.latest?.files.length" class="border-t px-4 py-3 text-xs text-muted-foreground">
          <p class="mb-1 font-medium text-foreground">Files</p>
          <span v-for="f in s.latest.files" :key="f" class="mr-3 inline-flex items-center gap-1 font-mono"><FileText class="h-3 w-3" />{{ f }}</span>
        </div>
      </section>
    </div>

    <aside class="space-y-4">
      <section class="rounded-xl border bg-card p-4">
        <p class="mb-2 text-sm font-medium">Install</p>
        <button class="flex w-full items-center justify-between gap-2 rounded-lg bg-muted px-3 py-2 font-mono text-xs hover:bg-accent" @click="copy(s.install)">
          <span class="truncate">{{ s.install }}</span><Copy class="h-3.5 w-3.5 shrink-0" />
        </button>
        <a :href="`/v1/skills/${s.handle}/${s.name}/versions/latest/bundle`" class="mt-2 inline-flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground"><Download class="h-3.5 w-3.5" /> Download bundle (.tar.zst)</a>
        <div v-if="s.latest?.lint" class="mt-3 flex gap-4 border-t pt-3 text-xs text-muted-foreground">
          <span>quality <b class="text-foreground">{{ s.latest.lint.quality }}</b>/100</span>
          <span>{{ s.latest.lint.skill_tokens }} tokens</span>
        </div>
      </section>

      <section class="rounded-xl border bg-card p-4">
        <p class="mb-3 flex items-center gap-2 text-sm font-medium"><Trophy class="h-4 w-4 text-primary" /> Showdown</p>
        <ul v-if="s.showdown.length" class="space-y-2 text-sm">
          <li v-for="e in s.showdown" :key="e.suite">
            <RouterLink :to="`/showdown/${e.suite}`" class="flex items-center justify-between hover:text-primary">
              <span>{{ e.title }}</span>
              <span class="tabular-nums"><b>{{ e.rating ?? 1200 }}</b><span class="text-xs text-muted-foreground"> · {{ e.status === 'pending' ? 'running…' : `${e.wins ?? 0}W ${e.losses ?? 0}L` }}</span></span>
            </RouterLink>
          </li>
        </ul>
        <p v-else class="text-sm text-muted-foreground">Not entered in any Showdown.</p>
        <div v-if="s.owned && s.visibility === 'internal' && suites.length" class="mt-3 flex gap-2 border-t pt-3">
          <select v-model="entering" class="min-w-0 flex-1 rounded-md border bg-background px-2 py-1.5 text-sm" aria-label="Showdown suite">
            <option value="" disabled>Enter a suite…</option>
            <option v-for="x in suites" :key="x.id" :value="x.id">{{ x.title }}</option>
          </select>
          <button class="rounded-md bg-primary px-3 text-sm font-medium text-primary-foreground" @click="enter">Enter</button>
        </div>
      </section>

      <section class="rounded-xl border bg-card p-4">
        <p class="mb-2 text-sm font-medium">Versions</p>
        <ul class="space-y-1 text-xs">
          <li v-for="v in s.versions" :key="v.version" class="flex justify-between" :class="{ 'line-through opacity-50': v.yanked }">
            <span class="font-mono">{{ v.version }}</span><span class="text-muted-foreground">quality {{ v.quality }} · {{ ago(v.created_at) }}</span>
          </li>
        </ul>
      </section>
    </aside>
  </div>
</template>
