import { useEffect, useRef, useState } from 'react';
import { CARD_ART_ORIGIN } from '@/lib/config.ts';
import { positions, type Practice } from '@/lib/practice.ts';
import type { CardWrite } from '@/lib/types.ts';
import s from './room.module.css';

export type Deck = Map<string, CardWrite>;
const ranks = [
  'ace',
  'two',
  'three',
  'four',
  'five',
  'six',
  'seven',
  'eight',
  'nine',
  'ten',
  'page',
  'knight',
  'queen',
  'king',
];
const titles = ['เด็ก', 'อัศวิน', 'ราชินี', 'ราชา'];
const suits = new Map([
  ['wands', 'ไม้'],
  ['swords', 'ดาบ'],
  ['pentacles', 'เหรียญ'],
  ['cups', 'ถ้วย'],
]);
export function name(deck: Deck, id: string) {
  const [rank, suit] = id.split('-of-');
  const i = ranks.indexOf(rank!);
  if (i >= 0 && suit && suits.has(suit)) return (i < 10 ? i + 1 : titles[i - 10]) + ' ' + suits.get(suit);
  return deck.get(id)?.name || id;
}
export function Art({ deck, id }: { deck: Deck; id: string }) {
  const art = deck.get(id)?.art;
  const [failed, setFailed] = useState('');
  return art && failed !== art ? (
    <img
      className={s.art}
      src={CARD_ART_ORIGIN + art}
      alt={deck.get(id)?.name}
      onError={() => setFailed(art)}
    />
  ) : (
    <span className={s.blank}>{name(deck, id)}</span>
  );
}

export function Spread({ deck, p, select }: { deck: Deck; p: Practice; select?: (slot: number) => void }) {
  return (
    <div className={s.spread}>
      {p.cards.map((c, i) => {
        const content = (
          <>
            <Art deck={deck} id={c.id} />
            <strong>
              {positions[i]}
              {p.step === 1 && c.meaning.trim() ? ' ✓' : ''}
            </strong>
            <small>{name(deck, c.id)}</small>
          </>
        );
        return select ? (
          <button
            key={c.id}
            aria-label={positions[i] + ' ' + name(deck, c.id)}
            aria-pressed={p.step === 1 && i === p.slot}
            onClick={() => select(i)}
          >
            {content}
          </button>
        ) : (
          <div key={c.id}>{content}</div>
        );
      })}
    </div>
  );
}

export function Picker({
  deck,
  p,
  slot,
  choose,
  close,
}: {
  deck: Deck;
  p: Practice;
  slot: number;
  choose: (id: string) => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [q, search] = useState('');
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  const results = [...deck.values()].filter((c) =>
    [name(deck, c.id), c.name, c.keyword].some((t) =>
      t.toLowerCase().replaceAll(' ', '').includes(q.toLowerCase().replaceAll(' ', '')),
    ),
  );
  return (
    <dialog ref={dialog} className={s.dialog} aria-label="เลือกไพ่" onClose={close}>
      <div className={s.bar}>
        <h2>เลือกไพ่ · {positions[slot]}</h2>
        <button className="ghost" onClick={close}>
          ปิด
        </button>
      </div>
      <input
        type="search"
        value={q}
        placeholder="ค้นหา เช่น 1 ถ้วย หรือ Ace"
        aria-label="ค้นหาไพ่"
        onChange={(e) => search(e.target.value)}
      />
      <div className={s.picker}>
        {results.map((c) => {
          const used = p.cards.findIndex((x) => x.id === c.id);
          return (
            <button key={c.id} disabled={used >= 0} onClick={() => choose(c.id)}>
              <Art deck={deck} id={c.id} />
              {name(deck, c.id)}
              {used >= 0 && <small>{positions[used]}</small>}
            </button>
          );
        })}
        {!results.length && <p>ไม่พบไพ่</p>}
      </div>
    </dialog>
  );
}
