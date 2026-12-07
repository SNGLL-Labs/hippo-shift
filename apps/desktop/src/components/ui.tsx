import { clsx, type ClassValue } from "clsx";
import { Loader2, X } from "lucide-react";
import {
  useEffect,
  useRef,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";
import { twMerge } from "tailwind-merge";

import type { Tone } from "../lib/format";
import { localizeDeep, localizeNode, usePhrase } from "../lib/phrases";

export type { Tone } from "../lib/format";

export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "ghost" | "danger" | "subtle";
  size?: "sm" | "md";
  busy?: boolean;
};

export function Button({
  variant = "primary",
  size = "md",
  busy = false,
  className,
  children,
  disabled,
  ...props
}: ButtonProps) {
  const phrase = usePhrase();
  const styles: Record<string, string> = {
    primary:
      "bg-[var(--brand)] text-white hover:bg-[var(--brand-hover)] border border-transparent font-semibold",
    ghost:
      "bg-transparent text-[var(--ink)] border border-[var(--edge)] hover:bg-[var(--panel)]",
    danger:
      "bg-[var(--bad)] text-white border border-transparent hover:opacity-90 font-semibold",
    subtle:
      "bg-[var(--brand)] text-white border border-transparent hover:bg-[var(--brand-hover)]",
  };

  return (
    <button
      className={cn(
        "inline-flex items-center justify-center gap-2 rounded-md transition disabled:cursor-not-allowed disabled:opacity-50",
        size === "sm" ? "px-2.5 py-1.5 text-xs" : "px-3.5 py-2 text-sm",
        styles[variant],
        className,
      )}
      disabled={disabled || busy}
      {...props}
    >
      {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden /> : null}
      {localizeNode(children, phrase)}
    </button>
  );
}

export function Card({
  title,
  subtitle,
  actions,
  children,
  className,
}: {
  title?: string;
  subtitle?: string;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  const phrase = usePhrase();
  return (
    <section
      className={cn(
        "rounded-xl border border-[var(--edge)] bg-[var(--surface)]",
        className,
      )}
    >
      {title ? (
        <header className="flex items-start justify-between gap-4 border-b border-[var(--edge)] px-4 py-3">
          <div>
            <h2 className="text-sm font-semibold tracking-wide">{phrase(title)}</h2>
            {subtitle ? (
              <p className="mt-0.5 text-xs text-[var(--muted)]">{phrase(subtitle)}</p>
            ) : null}
          </div>
          {actions ? <div className="flex items-center gap-2">{actions}</div> : null}
        </header>
      ) : null}
      <div className="p-4">{localizeDeep(children, phrase)}</div>
    </section>
  );
}

const toneStyles: Record<Tone, string> = {
  ok: "border-transparent bg-[#15803d] text-white",
  warn: "border-transparent bg-[#c2410c] text-white",
  bad: "border-transparent bg-[#dc2626] text-white",
  info: "border-transparent bg-[#2563eb] text-white",
  neutral: "border-transparent bg-[#475569] text-white",
};

export function Badge({ tone = "neutral", children }: { tone?: Tone; children: ReactNode }) {
  const phrase = usePhrase();
  return (
    <span
      className={cn(
        "inline-flex items-center rounded-full border px-2 py-0.5 text-[11px] font-semibold",
        toneStyles[tone],
      )}
    >
      {localizeNode(children, phrase)}
    </span>
  );
}

export function Stat({
  label,
  value,
  hint,
  tone,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: Tone;
}) {
  const phrase = usePhrase();
  return (
    <div className="rounded-xl border border-[var(--edge)] bg-[var(--surface)] p-4">
      <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">{phrase(label)}</p>
      <p
        className={cn(
          "mt-1 text-2xl font-semibold",
          tone === "bad" && "text-[var(--bad)]",
          tone === "warn" && "text-[var(--warn)]",
          tone === "ok" && "text-[var(--ok)]",
        )}
      >
        {value}
      </p>
      {hint ? <p className="mt-1 text-xs text-[var(--muted)]">{phrase(hint)}</p> : null}
    </div>
  );
}

export function Table({
  head,
  children,
  empty,
}: {
  head: string[];
  children: ReactNode;
  empty?: boolean;
}) {
  const phrase = usePhrase();
  return (
    <div className="thin-scroll overflow-x-auto">
      <table className="w-full border-collapse text-left text-sm">
        <thead>
          <tr className="border-b border-[var(--edge)] text-[11px] uppercase tracking-wider text-[var(--muted)]">
            {head.map((column) => (
              <th key={phrase(column)} className="whitespace-nowrap px-3 py-2 font-medium">
                {phrase(column)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
      {empty ? (
        <p className="px-3 py-6 text-center text-sm text-[var(--muted)]">Nothing to show yet.</p>
      ) : null}
    </div>
  );
}

export function Td({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <td className={cn("border-b border-[var(--edge)]/60 px-3 py-2 align-top", className)}>
      {children}
    </td>
  );
}

export function Input(props: InputHTMLAttributes<HTMLInputElement>) {
  const phrase = usePhrase();
  return (
    <input
      {...props}
      placeholder={props.placeholder ? phrase(props.placeholder) : undefined}
      className={cn(
        "w-full rounded-md border border-[var(--edge)] bg-[var(--bg)] px-3 py-2 text-sm text-[var(--ink)] outline-none focus:border-[var(--accent)]",
        props.className,
      )}
    />
  );
}

export function Textarea(props: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const phrase = usePhrase();
  return (
    <textarea
      {...props}
      placeholder={props.placeholder ? phrase(props.placeholder) : undefined}
      className={cn(
        "w-full rounded-md border border-[var(--edge)] bg-[var(--bg)] px-3 py-2 text-sm text-[var(--ink)] outline-none focus:border-[var(--accent)]",
        props.className,
      )}
    />
  );
}

export function Select(props: SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select
      {...props}
      className={cn(
        "w-full rounded-md border border-[var(--edge)] bg-[var(--bg)] px-3 py-2 text-sm text-[var(--ink)] outline-none focus:border-[var(--accent)]",
        props.className,
      )}
    />
  );
}

export function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  const phrase = usePhrase();
  return (
    <label className="block space-y-1.5">
      <span className="text-xs font-medium text-[var(--muted)]">{phrase(label)}</span>
      {children}
      {hint ? <span className="block text-[11px] text-[var(--muted)]">{phrase(hint)}</span> : null}
    </label>
  );
}

export function Empty({
  title,
  hint,
  action,
}: {
  title: string;
  hint?: string;
  action?: ReactNode;
}) {
  const phrase = usePhrase();
  return (
    <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-[var(--edge)] px-6 py-10 text-center">
      <p className="text-sm font-medium">{phrase(title)}</p>
      {hint ? <p className="max-w-md text-xs text-[var(--muted)]">{phrase(hint)}</p> : null}
      {action}
    </div>
  );
}

export function Spinner({ label }: { label?: string }) {
  const phrase = usePhrase();
  return (
    <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
      <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden />
      {label ? phrase(label) : phrase("Working...")}
    </div>
  );
}

export function Modal({
  open,
  title,
  onClose,
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const phrase = usePhrase();

  useEffect(() => {
    if (!open) {
      return;
    }
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    document.addEventListener("keydown", handler);
    panel.current?.querySelector<HTMLElement>("button, input, select, textarea")?.focus();
    return () => document.removeEventListener("keydown", handler);
  }, [open, onClose]);

  if (!open) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-label={phrase(title)}
        className="max-h-[85vh] w-full max-w-2xl overflow-auto rounded-xl border border-[var(--edge)] bg-[var(--surface)] shadow-2xl"
      >
        <header className="flex items-center justify-between border-b border-[var(--edge)] px-4 py-3">
          <h2 className="text-sm font-semibold">{phrase(title)}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={phrase("Close dialog")}
            className="rounded p-1 text-[var(--muted)] hover:bg-[var(--panel)] hover:text-[var(--ink)]"
          >
            <X className="h-4 w-4" />
          </button>
        </header>
        <div className="p-4">{localizeDeep(children, phrase)}</div>
      </div>
    </div>
  );
}

export function Progress({ value }: { value: number }) {
  return (
    <div
      className="h-2 w-full overflow-hidden rounded-full bg-[var(--panel)]"
      role="progressbar"
      aria-valuenow={Math.round(value)}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div
        className="h-full rounded-full bg-[var(--accent)] transition-all"
        style={{ width: `${Math.max(0, Math.min(100, value))}%` }}
      />
    </div>
  );
}

export function ErrorBox({ error }: { error: unknown }) {
  if (!error) {
    return null;
  }
  const message = error instanceof Error ? error.message : String(error);
  return (
    <div className="rounded-md border border-[var(--bad)]/40 bg-[var(--bad)]/10 px-3 py-2 text-xs text-[var(--bad)]">
      {message}
    </div>
  );
}

export function KeyValueList({ items }: { items: { label: string; value: ReactNode }[] }) {
  return (
    <dl className="grid grid-cols-[minmax(120px,auto)_1fr] gap-x-4 gap-y-1.5 text-sm">
      {items.map((item) => (
        <div key={item.label} className="contents">
          <dt className="text-[var(--muted)]">{item.label}</dt>
          <dd className="break-all">{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}





