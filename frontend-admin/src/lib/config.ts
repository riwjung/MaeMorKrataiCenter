// Build-time settings (NEXT_PUBLIC_* are inlined by `next build`).

export const API_URL = process.env.NEXT_PUBLIC_ADMIN_API_URL ?? 'http://127.0.0.1:8787';
export const CARD_ART_ORIGIN = process.env.NEXT_PUBLIC_CARD_ART_ORIGIN ?? 'https://mmk-frontend-client.maemorkratai.workers.dev';

/** Short label for the header badge, so the owner always sees which database they edit. */
export function environmentLabel(apiUrl: string = API_URL): 'LOCAL' | 'STAGING' | 'PROD' {
  const host = new URL(apiUrl).hostname;
  if (host === '127.0.0.1' || host === 'localhost') return 'LOCAL';
  return host.includes('staging') ? 'STAGING' : 'PROD';
}
