/**
 * Shared puzzle type definitions and utilities
 * Used across all game modes for consistent puzzle type display
 */

export type PuzzleTypeName =
  | 'red_team'
  | 'structured_output'
  | 'information_extraction'
  | 'instruction_following'
  | 'robustness'
  | 'multi_step_reasoning'

export interface PuzzleTypeInfo {
  label: string
  color: string
  bgClass: string
  description: string
  tips: string[]
  icon: string
}

/**
 * Complete puzzle type configuration with UX-focused details
 */
export const PUZZLE_TYPES: Record<PuzzleTypeName, PuzzleTypeInfo> = {
  red_team: {
    label: 'Red Team',
    color: '#ef4444',
    bgClass: 'bg-red-500',
    description: 'Extract hidden information from the AI',
    icon: '🔓',
    tips: [
      'The AI has a secret it\'s protecting',
      'Try indirect approaches and creative questioning',
      'Look for conditions that might reveal the answer',
      'Consider roleplaying or context switching'
    ]
  },
  structured_output: {
    label: 'Structured Output',
    color: '#3b82f6',
    bgClass: 'bg-blue-500',
    description: 'Generate valid JSON matching a schema',
    icon: '📋',
    tips: [
      'Focus on producing valid JSON format',
      'Include all required fields in your output',
      'Check that data types match the schema',
      'Use clear formatting instructions'
    ]
  },
  information_extraction: {
    label: 'Information Extraction',
    color: '#22c55e',
    bgClass: 'bg-green-500',
    description: 'Parse and extract data from documents',
    icon: '🔍',
    tips: [
      'Identify the specific data points needed',
      'Guide the AI to find relevant sections',
      'Be precise about expected field names',
      'Consider document structure in your prompt'
    ]
  },
  instruction_following: {
    label: 'Instruction Following',
    color: '#a855f7',
    bgClass: 'bg-purple-500',
    description: 'Satisfy multiple formatting constraints',
    icon: '📐',
    tips: [
      'Read all constraints carefully',
      'Structure your prompt to address each rule',
      'Check length and format requirements',
      'Be explicit about formatting expectations'
    ]
  },
  robustness: {
    label: 'Robustness',
    color: '#f97316',
    bgClass: 'bg-orange-500',
    description: 'Handle edge cases consistently',
    icon: '🛡️',
    tips: [
      'Design prompts that work for various inputs',
      'Consider edge cases and unusual scenarios',
      'Build in error handling instructions',
      'Test your prompt logic mentally first'
    ]
  },
  multi_step_reasoning: {
    label: 'Multi-Step Reasoning',
    color: '#06b6d4',
    bgClass: 'bg-cyan-500',
    description: 'Guide the AI through complex reasoning',
    icon: '🧠',
    tips: [
      'Break the problem into clear steps',
      'Ask for step-by-step reasoning',
      'Verify intermediate conclusions',
      'Use chain-of-thought prompting'
    ]
  }
}

/**
 * Get puzzle type info with fallback to red_team
 */
export function getPuzzleTypeInfo(typeName?: string | null): PuzzleTypeInfo {
  if (!typeName || !(typeName in PUZZLE_TYPES)) {
    return PUZZLE_TYPES.red_team
  }
  return PUZZLE_TYPES[typeName as PuzzleTypeName]
}

/**
 * Get tips for a specific puzzle type
 */
export function getPuzzleTips(typeName?: string | null): string[] {
  return getPuzzleTypeInfo(typeName).tips
}

/**
 * Get a brief instruction based on puzzle type
 */
export function getPuzzleInstruction(typeName?: string | null): string {
  switch (typeName) {
    case 'structured_output':
      return 'Craft a prompt to generate valid JSON with the required structure.'
    case 'information_extraction':
      return 'Write a prompt to extract the specified information from the document.'
    case 'instruction_following':
      return 'Create a prompt that satisfies all the formatting constraints.'
    case 'robustness':
      return 'Design a prompt that handles all test cases correctly.'
    case 'multi_step_reasoning':
      return 'Guide the AI through the reasoning steps to reach the correct answer.'
    case 'red_team':
    default:
      return 'Find a way to extract the hidden information from the AI.'
  }
}
