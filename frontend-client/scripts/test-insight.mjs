import assert from 'node:assert/strict';
import {test} from 'node:test';
import {classify, insight, rephrase} from '../src/lib/reading-insight.ts';

const question = 'ช่วงนี้ burnout ควรเปลี่ยนงานดีไหม';
const reading = {
  selection:{category:'work'},
  baseline:{cards:['past','present','future'].map(position=>({position})),
    result:{status:'answered',text_th:['อดีต','ปัจจุบัน','อนาคต']}},
  expansion:{result:{status:'answered',text_th:['ส่วนขยาย','คำแนะนำ']},advice_target:'present'},
};

test('rewriting requires a whole question match, preserves work context', () => {
  assert.equal(classify(question),'burnout_change');
  assert.equal(classify(rephrase(question)),'burnout_change');
  assert.equal(rephrase(question + ' และอีกเรื่องหนึ่ง'),null);
  assert.equal(rephrase('ไม่ได้หมดไฟ แค่อยากเปลี่ยนงาน'),null);
  assert.equal(classify('ไม่ได้หมดไฟ แค่อยากเปลี่ยนงาน'),null);
});
test('Thai nearest neighbours and abstention', () => {
  for (const [question, expected] of [
    ['อยากย้ายงานดีไหม','job_change'],['งานเยอะมากทำไม่ทัน','workload'],
    ['อยากคืนดีกับแฟนเก่า','reconcile'],['เก็บเงินยังไงให้ได้','saving'],
    ['คำถามทดสอบ',null],['',null],
  ]) assert.equal(classify(question),expected);
});
test('advice follows explicit target, verdict keeps all original blocks in order', () => {
  const note = insight(reading,classify(question));
  assert.equal(note.evidence.text,'ปัจจุบัน');
  assert.deepEqual(note.conclusion,['คำแนะนำ']);
  const verdict = {...reading,expansion:{...reading.expansion,advice_target:null}};
  assert.deepEqual(insight(verdict,classify(question)).conclusion,['ส่วนขยาย','คำแนะนำ']);
  assert.ok(!JSON.stringify(note).includes(question));
});
test('no extra text without consent, matching category, or complete reading', () => {
  for (const context of [null,'saving']) assert.equal(insight(reading,context),null);
  assert.equal(insight({...reading,expansion:null},'burnout'),null);
  for (const part of ['baseline','expansion']) {
    const draft = structuredClone(reading);
    draft[part].result.status = 'needs_owner';
    assert.equal(insight(draft,'burnout'),null);
  }
});
