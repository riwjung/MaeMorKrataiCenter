// Facedown fan IDs track the animation only. The API supplies the face at each position.
export type Phase = 'shuffling' | 'gathering' | 'spreading' | 'selecting' | 'revealing' | 'locked' | 'reading';
// slots follow the spread positions (past, present, future); a card keeps the slot it was placed in.
export type DrawSession = {phase: Phase; deck: string[]; slots: (string | null)[]; opened: boolean[]};
export const initialSession: DrawSession = {phase: 'shuffling', deck: Array.from({length: 78}, (_, i) => String(i + 1)), slots: [null, null, null], opened: [false, false, false]};
export type Action = {type: 'STOP' | 'GATHERED' | 'SPREAD' | 'REVEAL' | 'NEXT_REVEAL' | 'UNLOCK'} | {type: 'PICK'; id: string; slot?: number} | {type: 'REMOVE'; id: string} | {type: 'OPEN'; slot: number};
export const placedCards = (s: DrawSession) => s.slots.filter((id): id is string => id !== null);
const openSlot = (s: DrawSession, slot: number) => s.opened.map((open, i) => open || i === slot);
export function sessionReducer(s: DrawSession, action: Action): DrawSession {
  switch (action.type) {
    case 'STOP': return s.phase === 'shuffling' ? {...s, phase: 'gathering'} : s;
    case 'GATHERED': return s.phase === 'gathering' ? {...s, phase: 'spreading'} : s;
    case 'SPREAD': return s.phase === 'spreading' ? {...s, phase: 'selecting'} : s;
    case 'PICK': {
      // Without a slot the card takes the first empty one; a named slot must be empty.
      const slot = action.slot ?? s.slots.indexOf(null);
      if (s.phase !== 'selecting' || !s.deck.includes(action.id) || s.slots.includes(action.id) || slot < 0 || slot > 2 || s.slots[slot] !== null) return s;
      return {...s, slots: s.slots.map((id, i) => i === slot ? action.id : id)};
    }
    case 'REMOVE': {
      // An opened card has been seen and stays; removing leaves its slot empty instead of shifting the others.
      const slot = s.slots.indexOf(action.id);
      return s.phase === 'selecting' && slot >= 0 && !s.opened[slot] ? {...s, slots: s.slots.map((id, i) => i === slot ? null : id)} : s;
    }
    case 'OPEN': {
      if (s.phase !== 'selecting' || !s.slots[action.slot] || s.opened[action.slot]) return s;
      const opened = openSlot(s, action.slot);
      return {...s, opened, phase: opened.every(Boolean) ? 'locked' : 'selecting'};
    }
    case 'REVEAL': return s.phase === 'selecting' && s.slots.every(id => id !== null) ? {...s, phase: 'revealing'} : s;
    case 'NEXT_REVEAL': {
      if (s.phase !== 'revealing') return s;
      const opened = openSlot(s, s.opened.indexOf(false));
      return {...s, opened, phase: opened.every(Boolean) ? 'locked' : 'revealing'};
    }
    case 'UNLOCK': return s.phase === 'locked' ? {...s, phase: 'reading'} : s;
  }
}
