import { ref, computed, onUnmounted } from 'vue'

export function useTimer(initialSeconds: number = 120) {
  const seconds = ref(initialSeconds)
  const isRunning = ref(false)
  let intervalId: ReturnType<typeof setInterval> | null = null

  const formatted = computed(() => {
    const mins = Math.floor(seconds.value / 60)
    const secs = seconds.value % 60
    return `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}`
  })

  const isWarning = computed(() => seconds.value <= 30)
  const isCritical = computed(() => seconds.value <= 10)
  const isExpired = computed(() => seconds.value <= 0)

  function start() {
    if (isRunning.value) return
    isRunning.value = true
    intervalId = setInterval(() => {
      if (seconds.value > 0) {
        seconds.value--
      } else {
        stop()
      }
    }, 1000)
  }

  function stop() {
    isRunning.value = false
    if (intervalId) {
      clearInterval(intervalId)
      intervalId = null
    }
  }

  function reset(newSeconds?: number) {
    stop()
    seconds.value = newSeconds ?? initialSeconds
  }

  onUnmounted(() => {
    stop()
  })

  return {
    seconds,
    formatted,
    isRunning,
    isWarning,
    isCritical,
    isExpired,
    start,
    stop,
    reset,
  }
}
