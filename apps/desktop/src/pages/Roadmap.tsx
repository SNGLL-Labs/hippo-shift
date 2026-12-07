import { CheckCircle2, CircleDot, Clock } from "lucide-react";

import { PageHeader } from "../components/layout";
import { Badge, Card } from "../components/ui";

const DELIVERED = [
  "Tauri 2 shell with React 19, strict TypeScript, Tailwind 4 and a typed Rust IPC surface.",
  "SQLite persistence with migrations, durable runs, jobs and startup recovery of interrupted runs.",
  "Requirements Manager: platform-aware detection of PHP, Composer, Laravel CLI, Rust, Cargo, Git, Node, pnpm, Flutter and database clients, with approval-gated installs.",
  "AI Providers: OpenAI-compatible, OpenRouter, DeepSeek, Ollama, Anthropic and Gemini; keys in the OS keychain; per-purpose model assignment.",
  "Agents & CLI: OpenCode and Kilo probes with an ACP handshake; permission requests denied by default.",
  "Project Analyzer: Composer metadata, structural scan, PHP extraction, dependency graph, cycles and risk detection.",
  "Laravel Upgrade Manager: stepwise 10 → 11 → 12 → 13 planning, worktree application and composer update.",
  "Migration Planner: 16 weighted phases, dependency-aware tasks, AI revision with validation, versioning and approval.",
  "Chat rail: provider conversations, Ask/Plan/Orchestrate/Build modes, OpenCode/Kilo ACP selector, screenshots and attachments.",
  "Skills: SKILL.md folder/ZIP/Git import, validation, per-project activation, materialization and chat context.",
  "MCP: authenticated loopback host and bundled stdio sidecar with read tools and approval-gated writes.",
  "Studio Local: Caddy supervision, port allocation, checksum install, update/rollback and services UI.",
  "Project Library, local Git, GitHub device flow, AI Git assistant, releases and signed updater UI.",
  "Conversion spike: model, form request, controller and routes generated against laravel-rust 0.2.0 with an API allowlist check.",
  "Validation: cargo check, clippy, unit/integration tests, HTTP replay, security scan, behaviour comparison, API contract and an eight-level evidence gate.",
  "Flutter/Dart compatibility: structural HTTP call extraction, Laravel/Rust route mapping, refresh-flow evidence and a copyable contract test.",
  "Conversion checkpoints and approved revert, preserving original files and removing conversion-created files.",
  "Reports in Markdown, JSON, HTML and native PDF; manifest-only plugin contract with allowlisted permissions.",
];

const NEXT = [
  {
    title: "Real credential verification",
    detail:
      "Provider and Planning calls were verified with the mock executor. Real model keys, Kilo authentication and the Claude/Codex ACP bridges still need verification on a configured machine.",
  },
  {
    title: "Signed distribution and CI",
    detail:
      "Windows debug packaging and the MCP sidecar were verified. Signing keys, GitHub repository setup, CI execution and macOS/Linux installers remain external-credential work.",
  },
  {
    title: "Semantic conversion depth",
    detail:
      "Structural converters compile, but complex bodies and payloads still require review. Deeper semantic translation remains model-assisted manual work.",
  },
];

export default function Roadmap() {
  return (
    <>
      <PageHeader
        title="Roadmap"
        description="What this delivery actually does, and what it deliberately does not. laravel-rust is 0.x, so the profile is pinned instead of guessed."
      />

      <div className="grid gap-4 xl:grid-cols-[1.2fr_1fr]">
        <Card title="Delivered now" subtitle="Verified by unit and integration tests where the toolchain allows">
          <ul className="space-y-2 text-xs">
            {DELIVERED.map((item) => (
              <li key={item} className="flex gap-2">
                <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ok)]" />
                <span className="text-[var(--muted)]">{item}</span>
              </li>
            ))}
          </ul>
        </Card>

        <div className="space-y-3">
          {NEXT.map((item) => (
            <Card key={item.title} title={item.title}>
              <div className="flex items-start gap-2">
                <Clock className="mt-0.5 h-4 w-4 shrink-0 text-[var(--warn)]" />
                <p className="text-xs text-[var(--muted)]">{item.detail}</p>
              </div>
            </Card>
          ))}
        </div>
      </div>

      <div className="mt-4">
        <Card title="Known limitations of the target">
          <ul className="space-y-2 text-xs text-[var(--muted)]">
            <li className="flex gap-2">
              <CircleDot className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--warn)]" />
              laravel-rust 0.2.0 is pre-1.0 and may change APIs. The studio pins =0.2.0, keeps a
              versioned capability profile and rejects unknown symbols instead of inventing them.
            </li>
            <li className="flex gap-2">
              <CircleDot className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--warn)]" />
              Blade views, Filament, Nova, Livewire, custom Eloquent casts and broadcasting have no
              deterministic mapping; they are surfaced as review work.
            </li>
            <li className="flex gap-2">
              <CircleDot className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--warn)]" />
              Equivalence is compared over HTTP responses with explicit normalization. It is not a
              proof of identical side effects.
            </li>
          </ul>
        </Card>
      </div>

      <div className="mt-4 flex flex-wrap gap-2 text-xs">
        <Badge tone="ok">A–L implemented locally</Badge>
        <Badge tone="warn">Signed release pending</Badge>
        <Badge tone="neutral">CI not verified</Badge>
        <Badge tone="neutral">macOS/Linux release not tested</Badge>
      </div>
    </>
  );
}

