import { Suspense } from 'react';
import { KnowledgeReleases } from './knowledge-releases.tsx';

export default function KnowledgeReleasesPage() {
  return (
    <Suspense fallback={<p className="muted">กำลังโหลดคลังความรู้…</p>}>
      <KnowledgeReleases />
    </Suspense>
  );
}
