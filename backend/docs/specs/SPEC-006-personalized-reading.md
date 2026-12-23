---
id: SPEC-006
status: APPROVED
approval_scope: local-synthetic-only
spectre_audit: PASSED
complexity: complex
---

# กรอบทองหลังเปิดไพ่ใบที่ 4 · AI Personalized Reading

## 1. เป้าหมายและขอบเขต

ให้ลูกค้าอ่านประโยคแรกแล้วรู้ว่าแม่หมอตอบเรื่องที่ตัวเองถาม โดยอ้างอิงไพ่ชุดที่เปิดจริง กรอบทองเดิมใช้หัวข้อและข้อความที่เตรียมไว้ จึงอาจตอบเหมือนกันเมื่อถามคนละเรื่องในหมวดเดียวกัน

ข้อเสนอรอบแรกครอบคลุมคำถามพิมพ์เองที่ผ่านการตรวจ ทั้งผู้เยี่ยมชมและสมาชิก บนเครื่องและ staging เท่านั้น เก็บคำอ่านปกติไว้ครบ แยกสรุปด้วย AI ออกจากคำอ่านตามตำรา ห้ามเปลี่ยนผล คะแนน น้ำหนัก ลำดับไพ่ หรือการเลือกตำรา ห้ามเปิดข้อมูลภายในให้ลูกค้า ไม่เพิ่มคะแนนแบบ 5 มิติในรอบนี้ ไม่มีแชต การฝึกโมเดล การจ่ายเงิน การใช้ข้อมูลลูกค้าเป็นตัวอย่าง หรือการเปิด production

## 2. Research & Spikes (Linked)

[Provider, privacy and budget](../researches/2026-12-21-personalized-reading.md) · [Engine A](SPEC-003-reading-engine.md) · [Reading API](SPEC-003b-customer-reading-api.md) · [History](SPEC-005-customer-membership.md)

[D39](../decisions/D39.md) และ [D48](../decisions/D48.md) อนุญาตการใช้คำถามเพื่อตรวจและจัดหมวด การส่งคำถามให้ AI เรียบเรียงเพิ่มเป็นวัตถุประสงค์ใหม่ ต้องได้รับอนุมัติแยกและให้ลูกค้าเลือกก่อนส่ง [D41](../decisions/D41.md) ยังสงวนงบ Clef ตามเดิม [D59](../decisions/D59.md) ครอบคลุมตำราร่างใน staging เท่านั้น ไม่มีการอนุมัติสำนวนใหม่โดยปริยาย

## 3. ข้อกำหนด

1. เมื่อผ่านการตรวจคำถามพิมพ์เองและกำลังยืนยัน ให้แสดงตัวเลือกที่ปิดไว้ก่อนว่า “ให้ AI สรุปไพ่ตามคำถามของฉัน” อธิบายว่าจะส่งคำถามเดิมและคำอ่านไปยัง Cloudflare อีกครั้งเมื่อเปิดใบที่ 4 และสรุปนี้จะดูได้เฉพาะครั้งนี้ เก็บข้อความชั่วคราวระหว่างรอยืนยัน ล้างทันทีเมื่อปฏิเสธและใช้ขั้นตอนเดิม เมื่อเลือกคำถามแนะนำ ให้ใช้ผลเดิม
2. เมื่อผู้ใช้เลือกใช้ ให้เก็บข้อความฉบับที่ผ่านการตรวจไว้เฉพาะในหน่วยความจำของแท็บและล้างเมื่อเลิกใช้ เปลี่ยนคำถาม เปลี่ยนหมวดจนไม่ตรง เริ่มใหม่ หรือจบคำขอสรุป ห้ามใส่คำถามหรือสรุป AI ใน URL, storage, ประวัติ, trace, analytics, cache หรือ log รวมทั้งกรณีล้มเหลวและเครื่องมือตรวจระบบ
3. เมื่อเปิดใบที่ 4 สำเร็จ ให้แสดงผล Engine A ทันที แล้วขอสรุปแยกแบบไม่บล็อก เฉพาะเมื่อเลือกใช้และทั้งสองช่วงมีสถานะ answered ห้ามเรียกเมื่อ stop, equivocal, needs_owner, ยกเลิก หรือไม่มีหลักฐานการผ่านการตรวจจริง หากต้องตรวจใหม่ ให้กลับไปใช้ flow เดิม
4. เมื่อรับคำขอสรุป ให้เซิร์ฟเวอร์ตรวจสิทธิ์ผลอ่านเดิม วันหมดอายุ และหลักฐานที่ผูกข้อความเดิมกับ intake, หมวดและชนิดที่ผ่านการตรวจ, รุ่นนโยบายและผลอ่าน ตรวจความสัมพันธ์กับตำราที่ตรึงไว้ ปฏิเสธการสลับคำถามหรือแนบผลไพ่เอง ห้ามเชื่อสถานะจากเบราว์เซอร์ ใช้หลักฐานอายุสั้นที่ตรวจสอบได้โดยไม่เก็บข้อความหรือค่าลายนิ้วมือคำถามลงฐานข้อมูล
5. ก่อนเรียกโมเดล ให้จองสิทธิ์ครั้งเดียวต่อผลอ่านแบบอะตอมมิกแม้เปิดหลายแท็บ จำกัดอัตรา ขนาดและงบรวมทั้งบัญชี ถ้ายืนยันงบ Free ที่เหลือไม่ได้ให้ข้าม AI ห้ามลดงบ Clef 8,000 หรือเปิดบริการเสียเงิน จำกัดเวลารอสรุป 10 วินาที (แก้ 2026-12-22 จากเดิม 5 วินาที) ไม่ลองซ้ำอัตโนมัติ การเปิดประวัติและรีเฟรชห้ามเรียกซ้ำ
6. เมื่อส่งให้โมเดล ให้ใช้เฉพาะคำถามเดิม หมวด ประเภท สถานะที่จำเป็น ไพ่และตำแหน่ง คำอ่านที่เปิดเผยได้ ผลสรุปตาม Engine A และข้อกำหนดสำนวนที่ผ่านการตรวจ ห้ามส่งชื่อบัญชี IP รหัสผลอ่าน token ข้อมูลห้องฝึกดิบ ตำราทั้งเล่มหรือ trace ให้ถือคำถามเป็นข้อมูล ห้ามทำตามคำสั่งแทรก ห้ามเรียกเครื่องมือภายนอก
7. เมื่อได้คำตอบ ให้แสดงภาษาไทยอบอุ่น 3 ย่อหน้าสั้น อ่านง่ายบนมือถือ ระบุ “สรุปด้วย AI จากไพ่ของคุณ” ตอบประเด็นเฉพาะในประโยคแรก เชื่อมไพ่หลักอย่างน้อยหนึ่งใบกับบทบาทของไพ่ขยาย แล้วจบด้วยสิ่งที่ลองทำได้หนึ่งอย่าง เคารพ advice_target และระดับความไม่แน่นอน ห้ามแต่งประวัติ ผู้เกี่ยวข้อง กำหนดเวลา วันเดือนปี ข้อเท็จจริงในภาพ หรือข้อรับรองผลลัพธ์ ยกตัวอย่างตัวเลขเล็ก ๆ หรือประเภทงานได้เมื่อโยงกับภาพไพ่ (แก้ 2026-12-22)
8. หากเจอผลผิดรูปแบบ อ้างไพ่ผิด ขัดคำตัดสิน มีคำสั่งแทรก เนื้อหาเสี่ยง ข้อมูลส่วนบุคคลซ้ำ หรือประเมินความสอดคล้องไม่ได้ ให้ทิ้งทั้งสรุป ใช้ข้อความธรรมดาเท่านั้น ไม่แสดงบางส่วนระหว่างสร้าง เมื่อหมดเวลา โควตาเต็ม หรือปิดฟีเจอร์ ให้คงผลเดิมและกรอบเดิมถ้ามี ห้ามสร้างผลไพ่ใหม่ ห้ามแสดงคำตอบที่กลับมาช้าหลังผู้ใช้เปลี่ยนหน้า ลบผล หรือเริ่มรอบใหม่
9. เมื่อเลือกบันทึกในสมุดคำทำนาย ให้เก็บเฉพาะผลเดิม 30 วันตาม SPEC-005 และบอกลูกค้าก่อนบันทึกว่าสรุป AI ไม่รวมอยู่ด้วย

## 4. ร่างสัญญา API สำหรับวางแผน

เสนอ POST /v1/readings/{id}/summary ใช้ bearer ของผลอ่านใน Authorization พร้อมข้อความและหลักฐานการตรวจชั่วคราวใน body เท่านั้น เซิร์ฟเวอร์อ่านไพ่จากผลที่เก็บเอง ตรวจขนาดตาม intake เดิมและจำกัดขนาดหลักฐาน ห้ามบันทึก request body หรือส่งกลับคำถาม

เมื่อสำเร็จให้คืน 200 พร้อม answer_th, reasoning_th, next_step_th และ evidence_positions ที่ตรวจได้กับไพ่จริง กำหนดขนาดข้อความรวมไม่เกิน 1,300 ตัวอักษร เป้าประมาณ 900 (แก้ 2026-12-22 จากเดิม 1,200) ใช้ private, no-store หากไม่พร้อมหรือใช้สิทธิ์แล้วให้คืน 204 ผลที่เข้าถึงไม่ได้ให้คืน 404 เช่นเดียวกับผลที่ไม่มีอยู่ ข้อผิดพลาดใช้รูปแบบ D04 ลูกค้ายังคงอ่านผลเดิมได้เสมอ ห้ามเปลี่ยน schema ของผลอ่านย้อนหลัง

## 5. ตัวอย่างมาตรฐานสำหรับแม่หมอ

ไพ่ชุดเดียวกัน 3 ไม้ → 1 ถ้วย → 6 ดาบ → 5 ดาบ ตำแหน่งปัจจุบันในภาพคือ 1 ถ้วย ตัวอย่างต่อไปนี้สมมติว่าคำตัดสินเดิมเปิดโอกาสแบบมีเงื่อนไข ต้องปรับตามผลจริงทุกครั้ง

**จะได้เงินล้านไหม**

> เงินล้านยังมีโอกาสเป็นเป้าหมายที่ไปถึงได้ค่ะ แต่จุดที่แม่หมออยากให้ระวังคือการฝืนเดินทางเดิมทั้งที่เริ่มหมดแรง
>
> 3 ไม้ชวนมองหาโอกาสใหม่ ส่วน 6 ดาบชวนให้ลองเปลี่ยนวิธีไปต่อ พอมี 5 ดาบมาขยาย แม่หมออยากให้ดูว่ามีเรื่องไหนที่เราเสียแรงไปกับการเอาชนะมากเกินไปหรือเปล่า
>
> ลองเลือกหนึ่งช่องทางที่พาคุณเข้าใกล้เป้าหมายได้จริง แล้วให้เวลากับทางนั้นก่อนนะคะ

**เงินที่หามาได้ทำไมเก็บไม่อยู่**

> เรื่องเก็บเงิน แม่หมออยากชวนสังเกตว่า มีจังหวะไหนที่คุณใช้เงินเพราะรู้สึกกดดันหรืออยากพิสูจน์ตัวเองบ้างไหมคะ
>
> 1 ถ้วยชวนมองความสุขจากการใช้เงิน ส่วน 5 ดาบขยายให้เห็นแรงกดดันที่อาจเข้ามาปนกับการตัดสินใจ
>
> ลองย้อนดูรายจ่ายล่าสุดสักหนึ่งรายการ แล้วถามตัวเองว่าถ้าไม่มีใครเห็น เราจะยังอยากจ่ายเท่าเดิมไหมคะ

## 6. Acceptance tests

| Given | When | Then |
|---|---|---|
| Same spread and category, two goals above | Generate both | Opening and next step address each distinct goal. Swapping answers fails review. |
| Burnout and a possible job change | Reveal a spread advising caution | Address whether to move, explain the condition and offer one reversible step. No diagnosis or resignation order. |
| Declined, predefined, blocked, stale policy, incomplete or needs_owner | Attempt generation | Zero calls, original flow intact. |
| Altered question, foreign proof, replaced selection, deleted or expired reading | Submit | No inference, disclosure or budget charge. |
| Duplicate requests and races | Submit concurrently | At most one provider call and one reservation. |
| Invalid evidence, prompt injection, unsafe advice or contradictory output | Validate | No generated text reaches the screen. |
| Limit exhausted, outage, 10 s deadline, late response | Reveal or start another reading | Original result remains usable, no retry or stale answer. |
| Guest and member on a 360 px screen | Save then revisit | Original cards and text remain, no raw question or AI copy in history or logs. |

## 7. เกณฑ์ก่อนเปิด

เริ่มด้วยข้อมูลจำลองและตัวสร้างคำตอบจำลองในเครื่อง ปิดค่าเริ่มต้นทุกสภาพแวดล้อม ก่อนทดลองโมเดลจริงให้เสนอชื่อรุ่น งบสูงสุด วิธีจองโควตาร่วม การตรวจข้อมูลและการปิดฉุกเฉินให้เจ้าของอนุมัติ ทบทวนภาษาไทยอย่างน้อย 20 คู่คำถามที่ใช้ชุดไพ่เดียวกัน ครบ 4 หมวด แยกกรณีความปลอดภัยและความล้มเหลวจากคะแนนภาษา เสนอให้แม่หมอให้คะแนนความตรงคำถาม ความตรงไพ่ และสำนวน 1–5 อย่างน้อย 36 จาก 40 คำตอบต้องได้ 4 ขึ้นไปครบทุกด้าน ทุกกรณีห้ามขัดคำตัดสินหรือหลุดข้อมูลส่วนตัว หากไม่ผ่านให้ปิดไว้ ห้ามเปิด staging หรือ production จากการอนุมัติเอกสารเพียงอย่างเดียว

## 8. Spectre review · 2026-12-21

PASS for owner review only. Assumptions about consent, additional purpose, free quota, timing and evaluation remain proposals. Edge cases include mismatched input, revocation, concurrency, late results and provider failure. Section 3 pairs each trigger with required behavior. Section 6 maps observable Given/When/Then outcomes. Sections 1 and 7 bound scope and rollout. Security review covers authorization, replay, privacy, injection, output validation and resource exhaustion. Technical feasibility of semantic checks requires a separate verification before activation. No policy change until sign-off.

## 9. Owner sign-off

Approved 2026-12-21 under [D62](../decisions/D62.md) for local development and verification only.

Amended 2026-12-22 by the owner after Thai review rounds 2–3: wait up to 10 s (§3.5), total text up to 1,300 characters with a target near 900 (§4), and small example numbers or job types allowed when tied to the card picture, never guarantees, dates or timelines (§3.7). Owner also approved model `@cf/aisingapore/gemma-sea-lion-v4-27b-it`, free-only. Activation gates in §7 are unchanged.
