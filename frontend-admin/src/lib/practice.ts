export const categories = ['การเงิน', 'การงาน', 'ความรัก', 'ภาพรวมชีวิต'];
export const prompts = [
  ['จะได้เงินล้านไหม', 'มีโอกาสเก็บเงินได้ตามเป้าหมายไหม', 'รายได้จากงานเสริมจะเป็นอย่างไร'],
  [
    'ถ้าย้ายงานช่วงนี้จะเป็นอย่างไร',
    'งานที่สมัครไว้มีแนวโน้มอย่างไร',
    'ถ้าลองทำธุรกิจของตัวเองจะเป็นอย่างไร',
  ],
  ['ความสัมพันธ์ครั้งนี้จะพัฒนาไปอย่างไร', 'มีโอกาสกลับมาคุยกันอีกไหม', 'ควรเริ่มคุยเรื่องที่ค้างใจอย่างไร'],
  [
    'ช่วงนี้ควรให้ความสำคัญกับเรื่องไหน',
    'การเริ่มต้นใหม่ครั้งนี้จะเป็นอย่างไร',
    'อะไรจะช่วยให้ผ่านช่วงเปลี่ยนแปลงนี้ได้',
  ],
];
export const positions = ['อดีต', 'ปัจจุบัน', 'อนาคต', 'ไพ่ขยาย'];
export const dimensions = [
  ['ศักยภาพ', 'พื้นฐานและแรงสนับสนุนดีแค่ไหน'],
  ['โอกาส', 'มีช่องทางใหม่มากแค่ไหน'],
  ['การลงมือทำ', 'มีแรงทำต่อเนื่องแค่ไหน'],
  ['อุปสรรค', 'ยิ่งสูง ยิ่งมีสิ่งขัดขวางมาก'],
  ['ผลลัพธ์', 'ไพ่หนุนเป้าหมายแค่ไหน'],
] as const;
export const reviews = ['ตรงความหมายไพ่', 'ตรงคำถาม', 'อ่านเป็นธรรมชาติ', 'เหมือนสำนวนแม่หมอ'];
export const million = ['three-of-wands', 'ace-of-cups', 'six-of-swords', 'five-of-swords'];
export const steps = ['ตั้งโจทย์', 'อ่านไพ่', 'ให้คะแนน', 'เขียนคำตอบ'];
const levels = [
  'ยังไม่เห็นแรงสนับสนุน',
  'มีอุปสรรคสูง',
  'ค่อนข้างยาก ต้องปรับวิธี',
  'ยังไม่แน่นอน',
  'มีโอกาส แต่ต้องพยายาม',
  'ค่อนข้างดี',
  'ดีมาก',
  'โดดเด่นมาก',
];
export function level(score: number) {
  return levels[Math.min(7, Math.max(0, Math.floor(score / 10) - 2))];
}

export type Score = number | null;
export function cardNote(id: string) {
  return { id, symbol: '', meaning: '', score: null as Score };
}
export function practice(ids: string[], category: number, question: string) {
  return {
    id: crypto.randomUUID() as string,
    revision: 0,
    updated: Date.now(),
    step: 0,
    slot: 0,
    category,
    question,
    cards: ids.map(cardNote),
    dimensions: dimensions.map((): Score => null),
    total: null as Score,
    answer: '',
    original: '',
    ratings: reviews.map((): Score => null),
    complete: false,
  };
}
export type Practice = ReturnType<typeof practice>;

export function draw(deck: string[]) {
  const pool = [...new Set(deck)];
  if (pool.length < 4) throw new Error('ไพ่ไม่ครบสี่ใบ');
  return positions.map(() => pool.splice(Math.floor(Math.random() * pool.length), 1)[0]!);
}
export function missing(p: Practice) {
  if (!p.question.trim()) return { step: 0, slot: 0, message: 'ใส่คำถามก่อนนะคะ' };
  const slot = p.cards.findIndex((card) => !card.meaning.trim());
  if (slot >= 0) return { step: 1, slot, message: 'ยังขาดคำอ่านตำแหน่ง' + positions[slot] };
  const dim = p.dimensions.findIndex((v) => v === null);
  if (dim >= 0) return { step: 2, slot: 0, message: 'ยังขาดคะแนนด้าน' + dimensions[dim]![0] };
  if (p.total === null) return { step: 2, slot: 0, message: 'ยังขาดคะแนนภาพรวม' };
  if (!p.answer.trim()) return { step: 3, slot: 0, message: 'ใส่คำตอบในสำนวนแม่หมอก่อนนะคะ' };
  return null;
}
export function backup(rows: Practice[]) {
  return JSON.stringify({ format: 'mmk-practice-1', rows }, null, 2);
}
function validScore(value: unknown) {
  return (
    value === null || (typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 100)
  );
}
function words(value: unknown, max: number) {
  return typeof value === 'string' && value.length <= max;
}
export function restore(raw: string, deck: string[]): Practice[] {
  const doc = JSON.parse(raw);
  if (doc?.format !== 'mmk-practice-1' || !Array.isArray(doc.rows) || !doc.rows.length)
    throw new Error('format');
  const valid = new Set(deck);
  const seen = new Set<string>();
  return doc.rows.map((p: Practice) => {
    if (
      !p ||
      typeof p.id !== 'string' ||
      !/^[a-f0-9-]{36}$/.test(p.id) ||
      seen.has(p.id) ||
      !Number.isSafeInteger(p.updated) ||
      p.updated < 1 ||
      p.updated > 8640000000000000 ||
      ![p.slot, p.step, p.category].every((x) => Number.isInteger(x) && x >= 0 && x < 4) ||
      !words(p.question, 300) ||
      !words(p.answer, 6000) ||
      !words(p.original, 6000) ||
      typeof p.complete !== 'boolean' ||
      !validScore(p.total) ||
      !Array.isArray(p.dimensions) ||
      p.dimensions.length !== 5 ||
      !p.dimensions.every(validScore) ||
      !Array.isArray(p.ratings) ||
      p.ratings.length !== 4 ||
      !p.ratings.every((x) => x === null || (validScore(x) && x >= 1 && x <= 5)) ||
      !Array.isArray(p.cards) ||
      p.cards.length !== 4 ||
      new Set(p.cards.map((c) => c.id)).size !== 4 ||
      !p.cards.every(
        (c) => valid.has(c.id) && validScore(c.score) && words(c.symbol, 500) && words(c.meaning, 1500),
      ) ||
      (p.complete && missing(p))
    )
      throw new Error('invalid record');
    seen.add(p.id);
    return { ...p, revision: 0 };
  });
}
