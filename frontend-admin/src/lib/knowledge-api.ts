import type { ApiClient } from './api-client.ts';

export const RELEASE_ID = /^[a-z0-9_-]{1,64}$/;
export const MAX_RELEASE_BYTES = 2_097_152;
export const CONFIRM_GROUPS = ['love', 'work', 'money', 'life', 'rules'] as const;
export const GEMINI_DRAFT_ID = 'gemini-draft-v0-3';
export const GEMINI_REVIEW_PREFIX = 'ai-draft-gemini-v0.3';
export const GEMINI_REVIEW_REF = GEMINI_REVIEW_PREFIX + '; owner-approved; reader review pending';

export type ConfirmationGroup = (typeof CONFIRM_GROUPS)[number];
export type ReleaseState = 'draft' | 'in_review' | 'published';

export interface ActiveRelease {
  release_id: string | null;
  generation: number;
}

export interface ReleaseRef {
  release_id: string;
  state: ReleaseState;
  revision: number;
}

export interface ReleaseList {
  active: ActiveRelease;
  releases: (ReleaseRef & { payload_bytes: number; digest: string })[];
}

export interface Diagnostic {
  code: string;
  record: string;
  field: string;
}

export interface Readiness {
  complete: number;
  missing: number;
  unconfirmed: number;
  issues: Diagnostic[];
}

export interface ReleaseView extends ReleaseRef {
  readiness: Readiness;
}

export interface Confirmation {
  revision: number;
  review_ref: string;
  records?: string[];
  groups?: ConfirmationGroup[];
}

type UploadTarget = { revision: number; source?: never } | { source?: string; revision?: never };

export interface UploadJob {
  upload_id: string;
  release_id: string;
  state: 'receiving' | 'validating' | 'verified' | 'committed' | 'cancelled' | 'failed';
  expires_at: number;
  payload_bytes: number;
  part_bytes: number;
  accepted_bytes: number;
  next_part: number;
  checkpoint: number;
  diagnostics: Diagnostic[];
  committed_revision: number | null;
}

const uploads = '/v1/admin/knowledge/uploads';
const jobPath = (id: string) => uploads + '/' + encodeURIComponent(id);
const base = '/v1/admin/knowledge/releases';
const releasePath = (id: string) => `${base}/${encodeURIComponent(id)}`;

export function knowledgeApi(api: ApiClient) {
  return {
    uploads: {
      list: () => api.request<UploadJob[]>('GET', uploads),
      get: (id: string) => api.request<UploadJob>('GET', jobPath(id)),
      start: (input: UploadTarget & { idempotency_key: string; release_id: string; payload_bytes: number; sha256: string }) =>
        api.request<UploadJob>('POST', uploads, input),
      part: (job: UploadJob, bytes: Blob) =>
        api.putBytes<UploadJob>(jobPath(job.upload_id) + '/parts/' + job.next_part, bytes),
      seal: (id: string) => api.request<UploadJob>('POST', jobPath(id) + '/seal'),
      advance: (job: UploadJob) =>
        api.request<UploadJob>('POST', jobPath(job.upload_id) + '/advance', { checkpoint: job.checkpoint }),
      cancel: (id: string) => api.request<UploadJob>('DELETE', jobPath(id)),
    },
    list: () => api.request<ReleaseList>('GET', base),
    get: (id: string) => api.request<ReleaseView>('GET', releasePath(id)),
    content: (id: string) => api.request<ReleaseRef & { release: Record<string, unknown> }>('GET', `${releasePath(id)}/content`),
    upload(id: string, json: string, target: UploadTarget) {
      const params = new URLSearchParams();
      if (target.revision !== undefined) params.set('revision', String(target.revision));
      if (target.source !== undefined) params.set('source', target.source);
      const query = params.toString();
      return api.requestJsonText<ReleaseRef>('PUT', `${releasePath(id)}${query ? `?${query}` : ''}`, json);
    },
    remove: (id: string, revision: number) => api.request<void>('DELETE', `${releasePath(id)}?revision=${revision}`),
    transition: (id: string, action: 'submit' | 'reopen', revision: number) =>
      api.request<ReleaseRef>('POST', `${releasePath(id)}/${action}`, { revision }),
    confirm: (id: string, input: Confirmation) =>
      api.request<{ release_id: string; revision: number; confirmed: number }>('POST', `${releasePath(id)}/confirmations`, input),
    publish: (id: string, revision: number, active: ActiveRelease) =>
      api.request<{ active: ActiveRelease }>('POST', `${releasePath(id)}/publish`, { revision, active }),
    rollback: (id: string, active: ActiveRelease) =>
      api.request<{ active: ActiveRelease }>('POST', `${releasePath(id)}/rollback`, { active }),
  };
}
