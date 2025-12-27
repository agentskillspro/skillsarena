<script setup lang="ts">
import { RouterView } from 'vue-router'
import Navbar from '@/components/layout/Navbar.vue'
import Footer from '@/components/layout/Footer.vue'
import ToastContainer from '@/components/layout/ToastContainer.vue'
</script>

<template>
  <div class="min-h-screen bg-background flex flex-col">
    <Navbar />
    <main class="container mx-auto px-4 py-8 flex-1">
      <RouterView />
    </main>
    <Footer />
    <ToastContainer />
  </div>
</template>
