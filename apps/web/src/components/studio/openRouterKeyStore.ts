const DATABASE = "sunroute-personal-connections";
const STORE = "credentials";
const OPENROUTER = "openrouter";

interface StoredKey {
  wrappingKey: CryptoKey;
  iv: Uint8Array<ArrayBuffer>;
  ciphertext: ArrayBuffer;
}

async function access<T>(mode: IDBTransactionMode, operation: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const open = indexedDB.open(DATABASE, 1);
    open.onupgradeneeded = () => open.result.createObjectStore(STORE);
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
  });
  try {
    return await new Promise<T>((resolve, reject) => {
      const transaction = db.transaction(STORE, mode);
      const result = operation(transaction.objectStore(STORE));
      transaction.oncomplete = () => resolve(result.result);
      transaction.onabort = () => reject(transaction.error ?? result.error);
    });
  } finally {
    db.close();
  }
}

export async function saveOpenRouterKey(secret: string): Promise<void> {
  const wrappingKey = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const ciphertext = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, wrappingKey, new TextEncoder().encode(secret));
  const record: StoredKey = { wrappingKey, iv, ciphertext };
  await access("readwrite", (store) => store.put(record, OPENROUTER));
}

export async function loadOpenRouterKey(): Promise<string | null> {
  const record = await access<StoredKey | undefined>("readonly", (store) => store.get(OPENROUTER));
  if (!record) return null;
  const bytes = await crypto.subtle.decrypt({ name: "AES-GCM", iv: record.iv }, record.wrappingKey, record.ciphertext);
  return new TextDecoder().decode(bytes);
}

export async function forgetOpenRouterKey(): Promise<void> {
  await access("readwrite", (store) => store.delete(OPENROUTER));
}
