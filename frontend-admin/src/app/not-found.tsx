import Link from 'next/link';

export default function NotFound() {
  return (
    <div className="center">
      <h1>ไม่พบหน้านี้</h1>
      <Link href="/">กลับหน้าภาพรวม</Link>
    </div>
  );
}
