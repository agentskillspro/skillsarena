// The skillsarena API. Same-origin, cookie-authenticated; errors carry the
// server's message, which is always written for people.

export class ApiError extends Error {
  status: number
  code: string
  constructor(status: number, message: string, code = '') {
    super(message)
    this.status = status
    this.code = code
  }
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method,
    credentials: 'same-origin',
    headers: body === undefined ? {} : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const text = await res.text()
  let data: any = null
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    data = null
  }
  if (!res.ok) {
    throw new ApiError(res.status, data?.error ?? `${res.status} ${res.statusText}`, data?.code ?? '')
  }
  return data as T
}

export const api = {
  get: <T = any>(path: string) => request<T>('GET', path),
  post: <T = any>(path: string, body: unknown = {}) => request<T>('POST', path, body),
  patch: <T = any>(path: string, body: unknown) => request<T>('PATCH', path, body),
  del: <T = any>(path: string) => request<T>('DELETE', path),
}

// ---- Types for the shapes the views use ---------------------------------

export interface Task {
  id: string
  prompt: string
  files: string[]
}

export interface ChallengeView {
  id: string
  title: string
  difficulty: number
  brief: string
  starter: string | null
  budget: { skill_tokens: number; run_tokens: number }
  competencies: string[]
  tasks: Task[]
  hidden_tasks: number
}

export interface Grader {
  type: string
  status: 'pass' | 'fail' | 'error'
  score: number
  required: boolean
  detail: string
}

export interface TaskOutcome {
  task_id: string
  sample: number
  status: 'pass' | 'fail' | 'error'
  score: number
  graders: Grader[]
  tokens_in: number
  tokens_out: number
  latency_ms: number
  excerpt: string
  error?: string
  hidden?: boolean
}

export interface Breakdown {
  correctness: number
  routing?: number
  efficiency: number
  quality: number
  tasks_passed: number
  tasks_total: number
  skill_tokens: number
  run_tokens: number
}

export interface Report {
  challenge_id: string
  runner_profile: string
  judge_model?: string
  skill: { name: string; valid: boolean; quality: number; skill_tokens: number; errors: Finding[]; warnings: Finding[] }
  tasks: TaskOutcome[]
  routing?: { cases: { prompt: string; should_trigger: boolean; chosen: string; correct: boolean }[] }
  outcome: { status: 'scored' | 'rejected' | 'void'; points: number; breakdown: Breakdown; reason?: string }
  notes: string[]
}

export interface Finding {
  code: string
  message: string
  line?: number
}

export interface Run {
  id: string
  kind: string
  challenge_id: string
  challenge_title?: string
  status: 'queued' | 'running' | 'done' | 'error'
  queue_position?: number
  outcome?: 'scored' | 'rejected' | 'void'
  points?: number
  runner_profile?: string
  skill_md: string
  error?: string
  created_at: string
  finished_at?: string
  report?: Report
}

export interface Tier {
  name: string
  color: string
}
