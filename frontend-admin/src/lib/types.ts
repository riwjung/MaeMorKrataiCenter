// Shared types of the admin API contract (docs/api/admin/openapi.yaml).
// Field names follow the wire format exactly.

export type Role = 'owner' | 'admin';

export interface TokenResponse {
  access_token: string;
  token_type: 'Bearer';
  expires_in: number;
  role: Role;
}

export interface Me {
  id: string;
  email: string;
  role: Role;
  is_active: boolean;
}

export interface ErrorEnvelope {
  request_id: string;
  code: string;
  message: string;
  details?: unknown;
}

/** Love-status key to text; null means "no text". */
export type LoveTextMap = Record<string, string | null>;

export interface CardWrite {
  id: string;
  name: string;
  keyword: string;
  art: string | null;
  meanings: LoveTextMap;
  details: LoveTextMap;
  sort_order: number;
}

export interface CardArtWrite {
  id: string;
  art: string;
  width: number;
  height: number;
  renderedWidth: number;
  renderedHeight: number;
  sha256: string;
  bytes: number;
}

export interface CardArtManifest {
  cards: CardArtWrite[];
}

export interface DailyCardWrite {
  card_id: string;
  name: string;
  arcana: 'major' | 'minor';
  reading_mode: string;
  time_horizon: string;
  orientation: string;
  content_status: string;
  approved_for_web: boolean;
  missing_fields?: string[];
  variants: {
    summary_theme: string | null;
    overview_theme: string | null;
  };
  content: {
    theme: string;
    overview: string;
    work: string;
    money: string;
    love_by_status: LoveTextMap;
    rabbit_message: string;
    colors: string;
    affirmation: string;
  };
  sort_order: number;
}

export interface DailyMetadataWrite {
  schema_version: number;
  status: string;
  scope: string;
  auto_fallback_to_general_or_spread: boolean;
}

export interface DailyMetadata extends DailyMetadataWrite {
  version: string;
  updated: string;
}

export interface AdminDailyDocument extends DailyMetadata {
  cards: DailyCardWrite[];
}

export interface CategoryWrite {
  key: string;
  label: string;
  icon: string;
  hint: string;
  sort_order: number;
}

export interface SituationWrite {
  key: string;
  category: string | null;
  label: string;
  sort_order: number;
}

export interface SuggestionCreate {
  category: string | null;
  text: string;
  sort_order: number;
}

export interface SuggestionRecord extends SuggestionCreate {
  id: string;
}

export interface PositionWrite {
  key: string;
  label: string;
  sort_order: number;
}

export interface LoveStatusWrite {
  key: string;
  daily_label: string;
  reading_label: string;
  daily_sort_order: number;
  reading_sort_order: number;
}

export interface AdminReadingConfig {
  categories: CategoryWrite[];
  situations: SituationWrite[];
  suggestions: SuggestionRecord[];
  positions: PositionWrite[];
  love_statuses: LoveStatusWrite[];
}
