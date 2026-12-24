// Typed wrappers for the admin endpoints.

import type { ApiClient } from './api-client.ts';
import { readingsApi } from './readings-api.ts';
import { knowledgeApi } from './knowledge-api.ts';
import type {
  AdminDailyDocument,
  AdminReadingConfig,
  CardArtManifest,
  CardArtWrite,
  CardWrite,
  CategoryWrite,
  DailyCardWrite,
  DailyMetadata,
  DailyMetadataWrite,
  LoveStatusWrite,
  PositionWrite,
  SituationWrite,
  SuggestionCreate,
  SuggestionRecord,
} from './types.ts';

const seg = (value: string): string => encodeURIComponent(value);

export function adminApi(api: ApiClient) {
  return {
    knowledge: knowledgeApi(api),
    readings: readingsApi(api),
    cards: {
      list: () => api.request<CardWrite[]>('GET', '/v1/admin/cards'),
      create: (body: CardWrite) => api.request<CardWrite>('POST', '/v1/admin/cards', body),
      update: (id: string, body: CardWrite) => api.request<CardWrite>('PUT', `/v1/admin/cards/${seg(id)}`, body),
      remove: (id: string) => api.request<void>('DELETE', `/v1/admin/cards/${seg(id)}`),
    },
    cardArt: {
      list: () => api.request<CardArtManifest>('GET', '/v1/admin/card-art'),
      create: (body: CardArtWrite) => api.request<CardArtWrite>('POST', '/v1/admin/card-art', body),
      update: (id: string, body: CardArtWrite) => api.request<CardArtWrite>('PUT', `/v1/admin/card-art/${seg(id)}`, body),
      remove: (id: string) => api.request<void>('DELETE', `/v1/admin/card-art/${seg(id)}`),
    },
    daily: {
      get: () => api.request<AdminDailyDocument>('GET', '/v1/admin/daily-cards'),
      create: (body: DailyCardWrite) => api.request<DailyCardWrite>('POST', '/v1/admin/daily-cards', body),
      update: (id: string, body: DailyCardWrite) =>
        api.request<DailyCardWrite>('PUT', `/v1/admin/daily-cards/${seg(id)}`, body),
      remove: (id: string) => api.request<void>('DELETE', `/v1/admin/daily-cards/${seg(id)}`),
      updateMetadata: (body: DailyMetadataWrite) => api.request<DailyMetadata>('PUT', '/v1/admin/daily-metadata', body),
    },
    readingConfig: {
      get: () => api.request<AdminReadingConfig>('GET', '/v1/admin/reading-config'),
    },
    categories: crud<CategoryWrite>(api, 'categories'),
    situations: crud<SituationWrite>(api, 'situations'),
    positions: crud<PositionWrite>(api, 'positions'),
    loveStatuses: crud<LoveStatusWrite>(api, 'love-statuses'),
    suggestions: {
      create: (body: SuggestionCreate) => api.request<SuggestionRecord>('POST', '/v1/admin/suggestions', body),
      update: (id: string, body: SuggestionRecord) =>
        api.request<SuggestionRecord>('PUT', `/v1/admin/suggestions/${seg(id)}`, body),
      remove: (id: string) => api.request<void>('DELETE', `/v1/admin/suggestions/${seg(id)}`),
    },
  };
}

function crud<T>(api: ApiClient, resource: string) {
  return {
    create: (body: T) => api.request<T>('POST', `/v1/admin/${resource}`, body),
    update: (key: string, body: T) => api.request<T>('PUT', `/v1/admin/${resource}/${seg(key)}`, body),
    remove: (key: string) => api.request<void>('DELETE', `/v1/admin/${resource}/${seg(key)}`),
  };
}

export type AdminApi = ReturnType<typeof adminApi>;
