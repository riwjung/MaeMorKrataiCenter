import type { ApiClient } from './api-client.ts';

export type Category = 'love' | 'work' | 'money' | 'life';
export type Intent = 'direction' | 'clarify' | 'commitment' | 'breakup' | 'reconcile' | 'contact' | 'feelings' | 'outcome';
type Position = 'past' | 'present' | 'future';

interface ReadingSummary {
  reading_id: string;
  started_at: number;
  release_id: string;
  category: Category;
  question_type: Intent;
  fourth_card_drawn: boolean;
  needs_owner: boolean;
}

export interface Stage {
  stage: 1 | 2;
  result: { state: 'ready' | 'needs_owner'; blocks?: string[] };
  advice_target?: Position;
  trace: {
    scores: number[];
    row_keys: string[];
    role: 'amplify' | 'cap' | 'confirm' | 'turn_after' | null;
    weights: { numerators: number[]; denominator: number } | null;
    verdict: {
      total_numerator: number;
      total_denominator: number;
      rounded_hundredths: number;
      level: number;
      level_before_turn: number | null;
    } | null;
    diagnostics: { record: string; field: string }[];
  };
}

interface ReadingTrace {
  reading_id: string;
  release_id: string;
  selection: { category: Category; question_type: Intent; relationship_status: string | null };
  cards: { card_key: string; position: Position | 'expansion'; display_name: string }[];
  stages: Stage[];
}

export interface AiQuota {
  as_of: number;
  policy: string | null;
  mode: 'closed' | 'typed' | 'predefined_only';
  limit: number;
  settled_today: number;
  pending_today: number;
  carried: number;
  pending_count: number;
  settled_count: number;
  remaining: number;
  per_call: number | null;
  calls_available: number;
  verified_usage: boolean;
  summary: SummaryQuota;
}

/** SPEC-006 summary cap, beside the Clef budget. Holds settle to the reported charge. */
export interface SummaryQuota {
  limit: number;
  per_call: number;
  settled_today: number;
  pending_today: number;
  carried: number;
  pending_count: number;
  settled_count: number;
  remaining: number;
  calls_available: number;
}

export function readingsApi(api: ApiClient) {
  const base = '/v1/admin/readings';
  return {
    quota: () => api.request<AiQuota>('GET', '/v1/admin/ai-quota'),
    list(needsOwner: boolean, cursor: string | null) {
      const query = new URLSearchParams({ needs_owner: String(needsOwner) });
      if (cursor) query.set('cursor', cursor);
      return api.request<{ readings: ReadingSummary[]; next_cursor?: string }>('GET', base + '?' + query);
    },
    trace: (id: string) => api.request<ReadingTrace>('GET', base + '/' + encodeURIComponent(id)),
  };
}
