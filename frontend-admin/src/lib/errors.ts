// API errors and their Thai explanations.

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId: string | null;
  readonly serverMessage: string;
  readonly details: unknown;

  constructor(status: number, code: string, serverMessage: string, requestId: string | null, details?: unknown) {
    super(`${status} ${code}: ${serverMessage}`);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.serverMessage = serverMessage;
    this.requestId = requestId;
    this.details = details;
  }
}

const BY_CODE: Record<string, string> = {
  VALIDATION_FAILED: 'ข้อมูลไม่ผ่านการตรวจ ยังไม่มีอะไรถูกบันทึก',
  INVALID_REFERENCE: 'อ้างถึงข้อมูลที่ไม่มีอยู่ (ไพ่ หมวด หรือสถานะความรัก) ยังไม่มีอะไรถูกบันทึก',
  CONFLICT:
    'ทำไม่ได้: key ซ้ำ หรือข้อมูลนี้ยังถูกใช้อยู่ (เช่น ไพ่ที่ยังมีข้อมูลรูปหรือไพ่รายวัน, สถานะความรักที่ยังมีข้อความ, เปลี่ยนรูปไพ่ที่มีข้อมูลรูปอยู่)',
  NOT_FOUND: 'ไม่พบข้อมูลนี้ อาจถูกลบไปแล้ว ลองโหลดใหม่',
  PAYLOAD_TOO_LARGE: 'ข้อมูลใหญ่เกิน 64 KB',
  RATE_LIMITED: 'ลองบ่อยเกินไป รอสักครู่แล้วลองใหม่',
  SERVICE_UNAVAILABLE: 'ฐานข้อมูลไม่พร้อมชั่วคราว ไม่มีอะไรถูกบันทึก ลองใหม่อีกครั้ง',
  INTERNAL_ERROR: 'เซิร์ฟเวอร์ผิดพลาด ลองใหม่อีกครั้ง',
  METHOD_NOT_ALLOWED: 'เซิร์ฟเวอร์ไม่รองรับคำสั่งนี้',
  FORBIDDEN: 'บัญชีนี้ไม่มีสิทธิ์ หรือถูกปิดใช้งาน หรือเว็บนี้ยังไม่อยู่ในรายชื่อที่ API อนุญาต',
  UNAUTHORIZED: 'หมดเวลาเข้าสู่ระบบ กรุณาเข้าสู่ระบบใหม่',
  NETWORK: 'เชื่อมต่อเซิร์ฟเวอร์ไม่ได้ ตรวจอินเทอร์เน็ตหรือที่อยู่ API',
};

/** Thai text for any error thrown by the API client or the app. */
export function thaiError(error: unknown, context: 'login' | 'other' = 'other'): string {
  if (error instanceof ApiError) {
    if (context === 'login' && error.status === 401) return 'อีเมลหรือรหัสผ่านไม่ถูกต้อง';
    const base = BY_CODE[error.code] ?? `เกิดข้อผิดพลาด (${error.status} ${error.code})`;
    const detail = error.code === 'VALIDATION_FAILED' || error.code === 'INVALID_REFERENCE' ? ` — ${error.serverMessage}` : '';
    return base + detail;
  }
  return 'เกิดข้อผิดพลาดที่ไม่คาดคิด';
}
