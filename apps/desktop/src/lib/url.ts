import { openUrl } from "@tauri-apps/plugin-opener";

const LOCAL_HOSTS = new Set(["127.0.0.1", "localhost", "::1"]);

export function isSafeExternalUrl(value: string): boolean {
  try {
    const url = new URL(value);
    if (url.username || url.password) {
      return false;
    }
    if (url.protocol === "https:") {
      return true;
    }
    return url.protocol === "http:" && LOCAL_HOSTS.has(url.hostname);
  } catch {
    return false;
  }
}

export async function openSafeUrl(value: string): Promise<void> {
  if (!isSafeExternalUrl(value)) {
    throw new Error("Refusing to open an unsafe URL.");
  }
  await openUrl(value);
}
