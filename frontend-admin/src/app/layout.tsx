import type { Metadata } from 'next';
import type { ReactNode } from 'react';
import { AuthProvider } from '@/components/auth.tsx';
import { Shell } from '@/components/ui.tsx';
import './globals.css';

export const metadata: Metadata = {
  title: 'หลังบ้าน · แม่หมอกระต่าย',
  robots: { index: false, follow: false },
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="th">
      <body>
        <AuthProvider>
          <Shell>{children}</Shell>
        </AuthProvider>
      </body>
    </html>
  );
}
