import { Suspense } from 'react';
import { OwnerReadings } from './owner-readings.tsx';

export default function ReadingsPage() {
  return <Suspense fallback={<p>กำลังโหลดรายการคำทำนาย…</p>}><OwnerReadings /></Suspense>;
}
