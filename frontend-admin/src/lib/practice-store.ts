import type { Practice } from './practice.ts';

// The account namespace prevents mixing work on a shared browser. The device
// owner can still access browser data. Store fictional exercises only.
export function openLibrary(scope: string): Promise<Library> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('mmk-practice-1:' + scope, 1);
    req.onupgradeneeded = () => req.result.createObjectStore('rows', { keyPath: 'id' });
    req.onerror = () => reject(req.error);
    req.onsuccess = () => resolve(new Library(req.result));
  });
}
export class Library {
  constructor(private db: IDBDatabase) {}
  close() {
    this.db.close();
  }
  all(): Promise<Practice[]> {
    return new Promise((resolve, reject) => {
      const req = this.db.transaction('rows').objectStore('rows').getAll();
      req.onerror = () => reject(req.error);
      req.onsuccess = () => resolve(req.result.sort((a, b) => b.updated - a.updated));
    });
  }
  // One transaction prevents stale tabs from overwriting a newer draft.
  write(rows: Practice[], action: 'save' | 'import' | 'delete'): Promise<number> {
    return new Promise((resolve, reject) => {
      const tx = this.db.transaction('rows', 'readwrite');
      const store = tx.objectStore('rows');
      let changes = 0;
      tx.oncomplete = () => resolve(changes);
      tx.onabort = () => reject(tx.error ?? new Error('conflict'));
      for (const row of rows) {
        const lookup = store.get(row.id);
        lookup.onsuccess = () => {
          const prior: Practice | undefined = lookup.result;
          if (action === 'import' && prior) return;
          if ((prior?.revision ?? 0) !== row.revision) {
            tx.abort();
            return;
          }
          if (action === 'delete') store.delete(row.id);
          else store.put({ ...row, revision: row.revision + 1 });
          changes++;
        };
      }
    });
  }
}
