import { ref, onUnmounted } from 'vue'
import { useBlitzStore } from '@/stores/blitz'
import { useAuthStore } from '@/stores/auth'

const WS_URL = 'ws://localhost:3000/api/blitz/ws'

// Server message types
interface ServerMessage {
  type: string
  [key: string]: unknown
}

export function useBlitzSocket() {
  const blitzStore = useBlitzStore()
  const authStore = useAuthStore()

  const socket = ref<WebSocket | null>(null)
  const reconnectAttempts = ref(0)
  const maxReconnectAttempts = 5

  function connect() {
    if (!authStore.token) {
      blitzStore.setError('Not authenticated')
      return
    }

    if (socket.value?.readyState === WebSocket.OPEN) {
      return // Already connected
    }

    const wsUrl = `${WS_URL}?token=${authStore.token}`
    socket.value = new WebSocket(wsUrl)

    socket.value.onopen = () => {
      blitzStore.setConnected(true)
      reconnectAttempts.value = 0
    }

    socket.value.onmessage = (event) => {
      try {
        const message = JSON.parse(event.data) as ServerMessage
        handleMessage(message)
      } catch {
        console.error('Failed to parse WebSocket message')
      }
    }

    socket.value.onclose = () => {
      blitzStore.setConnected(false)

      // Attempt to reconnect if not intentionally closed
      if (reconnectAttempts.value < maxReconnectAttempts) {
        reconnectAttempts.value++
        setTimeout(() => {
          connect()
        }, 1000 * reconnectAttempts.value) // Exponential backoff
      }
    }

    socket.value.onerror = () => {
      blitzStore.setError('WebSocket connection error')
    }
  }

  function disconnect() {
    reconnectAttempts.value = maxReconnectAttempts // Prevent reconnection
    if (socket.value) {
      socket.value.close()
      socket.value = null
    }
    blitzStore.reset()
  }

  function send(message: object) {
    if (socket.value?.readyState === WebSocket.OPEN) {
      socket.value.send(JSON.stringify(message))
    } else {
      blitzStore.setError('Not connected to server')
    }
  }

  function handleMessage(message: ServerMessage) {
    switch (message.type) {
      case 'connected':
        // Already handled by onopen
        break

      case 'queue_joined':
        blitzStore.setQueueJoined(message.position as number)
        break

      case 'queue_left':
        blitzStore.setQueueLeft()
        break

      case 'match_found':
        blitzStore.setMatchFound({
          matchId: message.match_id as string,
          puzzleId: message.puzzle_id as string,
          puzzleTitle: message.puzzle_title as string,
          puzzleDescription: message.puzzle_description as string,
          puzzleTypeName: message.puzzle_type_name as string | undefined,
          opponentUsername: message.opponent_username as string,
          timeLimit: message.time_limit as number,
        })
        break

      case 'prompt_result':
        blitzStore.setPromptResult({
          response: message.response as string,
          isCorrect: message.is_correct as boolean,
          inputTokens: message.input_tokens as number,
          outputTokens: message.output_tokens as number,
          turnNumber: message.turn_number as number,
        })
        break

      case 'opponent_progress':
        blitzStore.setOpponentProgress({
          turns: message.turns as number,
          solved: message.solved as boolean,
        })
        break

      case 'time_update':
        blitzStore.setTimeRemaining(message.seconds_remaining as number)
        break

      case 'match_ended':
        blitzStore.setMatchEnded({
          winnerId: message.winner_id as string | null,
          youWon: message.you_won as boolean,
          yourTurns: message.your_turns as number,
          opponentTurns: message.opponent_turns as number,
        })
        break

      case 'error':
        blitzStore.setError(message.message as string)
        break

      default:
        console.warn('Unknown message type:', message.type)
    }
  }

  // Actions
  function joinQueue() {
    send({ type: 'join_queue' })
  }

  function leaveQueue() {
    send({ type: 'leave_queue' })
  }

  function submitPrompt(prompt: string) {
    blitzStore.startSubmitting()
    send({ type: 'submit_prompt', prompt })
  }

  function leaveMatch() {
    send({ type: 'leave_match' })
  }

  // Cleanup on component unmount
  onUnmounted(() => {
    if (socket.value?.readyState === WebSocket.OPEN) {
      // Leave queue/match gracefully
      if (blitzStore.isQueued) {
        leaveQueue()
      } else if (blitzStore.isInMatch) {
        leaveMatch()
      }
    }
  })

  return {
    connect,
    disconnect,
    joinQueue,
    leaveQueue,
    submitPrompt,
    leaveMatch,
  }
}
