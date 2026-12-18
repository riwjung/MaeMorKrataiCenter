import examples from './reading-topics.json' with {type:'json'};
import type {Pair, Saved} from './reading-api';

type Topic = keyof typeof examples;
type Context = Topic | 'burnout_change';
type Voice = {category: Pair['category']; label: string; intro: string; reflection: string};
export const voices: Record<Context, Voice> = {
  burnout_change: {
    category:'work', label:'หมดไฟและกำลังคิดเรื่องเปลี่ยนงาน',
    intro:'ถ้าความรู้สึกหมดไฟทำให้คุณเริ่มคิดเรื่องย้ายงาน แม่หมออยากชวนแยกสองเรื่องนี้ออกจากกันสักนิดค่ะ',
    reflection:'ลองนึกว่าถ้าได้พักเต็มที่แล้ว คุณยังอยากย้ายงานอยู่ไหมคะ ถ้ายังอยากย้าย ลองจดสิ่งที่อยากให้ต่างไปจากเดิมสักข้อ แล้วใช้ข้อนั้นมองหางานที่เหมาะกับคุณค่ะ',
  },
  burnout: {
    category:'work', label:'ความรู้สึกหมดไฟกับงาน',
    intro:'วันที่รู้สึกหมดไฟ แค่เริ่มงานชิ้นเดิมก็อาจใช้แรงใจมากกว่าที่เคยนะคะ',
    reflection:'แม่หมออยากชวนทบทวนว่า สัปดาห์นี้งานส่วนไหนดึงพลังคุณไปมากที่สุด แล้วมีตรงไหนที่พอแบ่งเบาให้ตัวเองได้บ้างคะ',
  },
  job_change: {
    category:'work', label:'การเปลี่ยนงาน',
    intro:'ถ้าคุณกำลังชั่งใจเรื่องงานใหม่ ลองใช้คำอ่านนี้มองสิ่งที่คุณต้องการจากงานครั้งต่อไปนะคะ',
    reflection:'งานเดิมมีอะไรที่คุณยังอยากเก็บไว้ และมีอะไรที่อยากเปลี่ยนที่สุดคะ ลองใช้สองข้อนี้ตั้งคำถามกับที่ใหม่ก่อนตัดสินใจค่ะ',
  },
  workload: {
    category:'work', label:'การจัดการภาระงาน',
    intro:'พองานเข้ามาพร้อมกันหลายทาง การเลือกว่าจะเริ่มตรงไหนก็กลายเป็นงานอีกชิ้นได้เลยค่ะ',
    reflection:'จากงานทั้งหมดตรงหน้า มีชิ้นไหนที่ต้องทำวันนี้จริง ๆ และชิ้นไหนที่พอคุยเรื่องกำหนดส่งได้บ้างคะ',
  },
  reconcile: {
    category:'love', label:'การกลับมาคุยกันอีกครั้ง',
    intro:'ถ้าคุณกำลังคิดถึงโอกาสที่จะกลับมาคุยกัน แม่หมออยากให้เผื่อที่ให้ความรู้สึกของทั้งสองฝ่ายด้วยนะคะ',
    reflection:'ก่อนเริ่มบทสนทนาอีกครั้ง ลองถามตัวเองว่าเรื่องไหนที่อยากให้เราเข้าใจกันมากกว่าเดิม และอีกฝ่ายพร้อมคุยด้วยไหมคะ',
  },
  communication: {
    category:'love', label:'การสื่อสารความรู้สึก',
    intro:'เรื่องที่อยู่ในใจ บางครั้งก็ยากตรงประโยคแรกที่จะพูดออกมานะคะ',
    reflection:'ถ้าพูดได้เพียงประโยคเดียว คุณอยากให้อีกฝ่ายเข้าใจความรู้สึกอะไรของคุณมากที่สุดคะ',
  },
  saving: {
    category:'money', label:'การเก็บเงิน',
    intro:'สำหรับเรื่องเก็บเงิน แม่หมออยากชวนคุณมองจังหวะที่เข้ากับชีวิตประจำวันค่ะ',
    reflection:'ถ้าจะเริ่มทีละนิด มีค่าใช้จ่ายส่วนไหนที่พอปรับได้โดยไม่กระทบสิ่งจำเป็นบ้างคะ',
  },
  direction: {
    category:'life', label:'ทิศทางชีวิต',
    intro:'เวลาเส้นทางข้างหน้ายังไม่ชัด คุณค่อย ๆ มองทีละก้าวได้นะคะ',
    reflection:'หากเลือกทดลองได้หนึ่งอย่างในสัปดาห์นี้ คุณอยากลองอะไรเพื่อรู้จักใจตัวเองมากขึ้นคะ',
  },
};

// A deliberately narrow, editable suggestion. Never discard qualifiers from a longer question.
export function rephrase(text: string) {
  if (/^ช่วงนี้\s*burn\s*out\s*ควรเปลี่ยนงานดีไหม(?:คะ|ครับ)?[?？]?$/iu.test(text.trim()))
    return 'ช่วงนี้รู้สึก burnout อยากย้ายงาน จะดีไหมคะ';
  return null;
}

// Character n-grams work without a Thai word segmenter. Fit neighbours once per tab.
function features(text: string) {
  const s = text.normalize().toLowerCase().replace(/burn\s*out/g,'หมดไฟ')
    .replace(/ช่วงนี้|ดีไหม|ยังไง|อย่างไร|ครับ|ค่ะ|คะ|ควร|รู้สึก|อยาก|\s|[?？]/g,'');
  const grams = new Set<string>();
  for (let n=3; n<=5; n++) for (let i=0; i<=s.length-n; i++) grams.add(s.slice(i,i+n));
  return grams;
}
const samples = (Object.keys(examples) as Topic[]).flatMap(topic =>
  examples[topic].map(text => ({topic, grams:features(text)})));

function similarity(a: Set<string>, b: Set<string>) {
  let count = 0;
  for (const part of a) if (b.has(part)) count++;
  return count / (Math.sqrt(a.size*b.size) || 1);
}

export function classify(text: string): Context | null {
  if (!text || /ไม่ได้หมดไฟ|ไม่ได้\s*burn|ไม่อยากย้ายงาน|ไม่อยากเปลี่ยนงาน/i.test(text)) return null;
  if (/หมดไฟ|burn\s*out/i.test(text)) return /เปลี่ยนงาน|ย้ายงาน|งานใหม่/.test(text) ? 'burnout_change' : 'burnout';
  const query = features(text);
  const nearest = samples.map(({topic, grams}) => ({topic, score:similarity(query,grams)}))
    .sort((a,b) => b.score-a.score).slice(0,5);
  const votes = new Map<Topic, number>();
  for (const {topic, score} of nearest) votes.set(topic,(votes.get(topic) ?? 0) + score**2);
  const [first,second] = [...votes].sort((a,b) => b[1]-a[1]);
  if (nearest[0].score < .28 || first[1] < (second?.[1] ?? 0)*1.5) return null;
  return first[0];
}

export type ReadingContext = Context | null;
export function insight(reading: Saved, context: ReadingContext) {
  const {baseline, expansion, selection} = reading;
  if (!expansion || expansion.result.status !== 'answered' || baseline.result.status !== 'answered') return null;
  const voice = context && voices[context].category === selection.category ? voices[context] : null;
  if (!voice) return null;
  const lines = expansion.result.text_th.filter(line => line.trim());
  if (!lines.length) return null;
  // Preserve the engine's ordering. A verdict can be embedded in any block.
  const target = expansion.advice_target;
  const corpus = baseline.result.text_th.map(features);
  const topic = features(voice.label + voice.reflection);
  const expansionWords = features(lines.join(' '));
  const ranked = corpus.map((words, i) => ({
    i, score:similarity(words, topic) + similarity(words, expansionWords),
  })).sort((a,b) => b.score-a.score);
  // Explicit advice targets always outrank textual similarity.
  const focus = target ? baseline.cards.findIndex(c => c.position === target)
    : ranked[0]?.score > .08 ? ranked[0].i : -1;
  const card = baseline.cards[focus];
  const evidence = card && baseline.result.text_th.length === 3
    ? {card, text:baseline.result.text_th[focus]} : null;
  const conclusion = target ? lines.slice(-1) : lines;
  return {voice, evidence, conclusion};
}
