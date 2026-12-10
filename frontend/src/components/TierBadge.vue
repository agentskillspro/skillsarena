<script setup lang="ts">
defineProps<{ tier: { name: string; color: string }; rating?: number }>()
</script>

<template>
  <span class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs font-medium" :style="{ borderColor: tier.color + '66', color: tier.color }">
    <span class="h-2 w-2 rounded-full" :style="{ background: tier.color }" />
    {{ tier.name }}<span v-if="rating != null" class="tabular-nums text-foreground/80">· {{ rating }}</span>
  </span>
</template>
