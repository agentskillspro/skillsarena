export function pct(v: number | undefined | null): string {
  return v == null ? '–' : `${Math.round(v * 100)}%`
}

export function ago(iso?: string | null): string {
  if (!iso) return ''
  const s = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000)
  if (s < 60) return 'just now'
  if (s < 3600) return `${Math.floor(s / 60)}m ago`
  if (s < 86400) return `${Math.floor(s / 3600)}h ago`
  return `${Math.floor(s / 86400)}d ago`
}

export function difficultyLabel(d: number): string {
  return ['', 'Warm-up', 'Easy', 'Medium', 'Hard', 'Expert'][d] ?? `${d}`
}

export const modeInfo: Record<string, { label: string; blurb: string }> = {
  daily: { label: 'Daily', blurb: 'One challenge for everyone, every day.' },
  ladder: { label: 'Ladder', blurb: 'Rated challenges at your level.' },
  live: { label: 'Head-to-head', blurb: 'Same challenge, same clock, best skill wins.' },
  coach: { label: 'Coach', blurb: 'Practice that targets your weak spots.' },
  showdown: { label: 'Showdown', blurb: 'Published skills compete for the top spot.' },
}

export function competencyLabel(c: string): string {
  return c.replace(/-/g, ' ').replace(/^./, (x) => x.toUpperCase())
}

/** The first paragraph of a Markdown brief, for previews. */
export function firstParagraph(md: string, max = 220): string {
  const paras = md
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter((p) => p && !p.startsWith('#') && !p.startsWith('```') && !p.startsWith('-') && !p.endsWith(':'))
  const p = (paras[0] ?? '').replace(/\s+/g, ' ')
  return p.length > max ? p.slice(0, max - 1) + '…' : p
}
