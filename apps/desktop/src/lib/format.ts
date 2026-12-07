export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KB", "MB", "GB", "TB"];
  const exponent = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** exponent;
  return `${value.toFixed(value >= 10 || exponent === 0 ? 0 : 1)} ${units[exponent]}`;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) {
    return "never";
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(date);
}

export function titleCase(value: string): string {
  return value
    .replace(/[_-]+/g, " ")
    .replace(/\b\w/g, (character) => character.toUpperCase());
}

export function formatCost(usd: number): string {
  return `$${(Number.isFinite(usd) ? usd : 0).toFixed(4)}`;
}

export type Tone = "ok" | "warn" | "bad" | "info" | "neutral";

export function statusTone(status: string): Tone {
  switch (status) {
    case "installed":
    case "passed":
    case "approved":
    case "completed":
    case "equivalent":
    case "generated":
      return "ok";
    case "outdated":
    case "paused":
    case "needs_review":
    case "accepted_difference":
    case "running":
    case "queued":
    case "in_progress":
    case "compiling":
    case "testing":
      return "warn";
    case "missing":
    case "incompatible":
    case "failed":
    case "mismatch":
    case "rejected":
      return "bad";
    case "interrupted":
    case "cancelled":
    case "skipped":
      return "neutral";
    default:
      return "info";
  }
}

export function percent(part: number, total: number): number {
  if (total <= 0) {
    return 0;
  }
  return Math.max(0, Math.min(100, Math.round((part / total) * 100)));
}
