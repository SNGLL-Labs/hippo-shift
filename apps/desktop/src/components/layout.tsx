import { useQuery } from "@tanstack/react-query";
import {
  ArrowUpCircle,
  Brain,
  Code2,
  Database,
  FileText,
  FlaskConical,
  Globe,
  FolderKanban,
  GitBranch,
  GitFork,
  GitPullRequest,
  History,
  LayoutDashboard,
  Map,
  Moon,
  Plug,
  Route,
  Search,
  Server,
  Settings,
  Smartphone,
  Sparkles,
  Sun,
  TerminalSquare,
  Wrench,
} from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { NavLink } from "react-router-dom";
import { useTranslation } from "react-i18next";

import logo from "../assets/hippo.png";
import { setLanguage } from "../i18n";
import { usePhrase } from "../lib/phrases";
import { api } from "../lib/ipc";
import { useAppStore } from "../stores/app";
import { ChatRail } from "./chat-rail";
import { Badge, cn } from "./ui";

const NAV_GROUPS = [
  {
    key: "overview",
    items: [
      { to: "/", key: "dashboard", icon: LayoutDashboard },
      { to: "/projects", key: "projects", icon: FolderKanban },
    ],
  },
  {
    key: "analysis",
    items: [
      { to: "/analysis", key: "analysis", icon: Search },
      { to: "/endpoints", key: "endpoints", icon: Globe },
      { to: "/compatibility", key: "compatibility", icon: Smartphone },
    ],
  },
  {
    key: "conversion",
    items: [
      { to: "/planner", key: "planner", icon: Map },
      { to: "/workspace", key: "workspace", icon: Code2 },
      { to: "/database", key: "database", icon: Database },
      { to: "/validation", key: "validation", icon: FlaskConical },
      { to: "/history", key: "history", icon: History },
      { to: "/reports", key: "reports", icon: FileText },
    ],
  },
  {
    key: "git",
    items: [
      { to: "/github", key: "github", icon: GitFork },
      { to: "/source-control", key: "sourceControl", icon: Code2 },
      { to: "/branches", key: "branches", icon: GitBranch },
      { to: "/pulls", key: "pulls", icon: GitPullRequest },
    ],
  },
  {
    key: "ai",
    items: [
      { to: "/providers", key: "providers", icon: Brain },
      { to: "/agents", key: "agents", icon: TerminalSquare },
      { to: "/skills", key: "skills", icon: Sparkles },
      { to: "/mcp", key: "mcp", icon: Plug },
    ],
  },
  {
    key: "local",
    items: [
      { to: "/local", key: "local", icon: Server },
      { to: "/requirements", key: "requirements", icon: Wrench },
    ],
  },
];

const FOOTER_NAV = [
  { to: "/roadmap", key: "roadmap", icon: Route },
  { to: "/updates", key: "updates", icon: ArrowUpCircle },
  { to: "/settings", key: "settings", icon: Settings },
];

export function Shell({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation();
  const theme = useAppStore((state) => state.theme);
  const toggleTheme = useAppStore((state) => state.toggleTheme);
  const selectedProjectId = useAppStore((state) => state.selectedProjectId);
  const setSelectedProjectId = useAppStore((state) => state.setSelectedProjectId);

  const health = useQuery({ queryKey: ["health"], queryFn: api.health, retry: 1 });
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const healthy = health.data?.database_ok === true;

  return (
    <div className="flex h-full min-h-0">
      <aside className="flex w-60 shrink-0 flex-col border-r border-[var(--edge)] bg-[var(--surface)]">
        <div className="flex items-center gap-2 px-4 py-4">
          <img
            src={logo}
            alt=""
            className="h-8 w-8 rounded-lg object-cover ring-1 ring-[var(--edge)]"
          />
          <div>
            <p className="text-sm font-semibold leading-tight">Hippo Shift</p>
            <p className="text-[10px] uppercase tracking-widest text-[var(--muted)]">
              {t("common.migrationStudio")}
            </p>
          </div>
        </div>

        <nav className="thin-scroll flex-1 overflow-y-auto px-2 pb-4" aria-label="Main">
          {NAV_GROUPS.map((group) => (
            <div key={group.key} className="mb-3">
              <p className="px-2.5 pb-0.5 text-[10px] font-semibold uppercase tracking-widest text-[var(--muted)]">
                {t(`nav.groups.${group.key}`)}
              </p>
              <p className="mb-1 px-2.5 text-[10px] leading-snug text-[var(--muted)]/80">
                {t(`nav.groupHints.${group.key}`)}
              </p>
              {group.items.map((item) => {
                const Icon = item.icon;
                return (
                  <NavLink
                    key={item.to}
                    to={item.to}
                    end={item.to === "/"}
                    className={({ isActive }) =>
                      cn(
                        "mb-0.5 flex items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] font-semibold transition",
                        isActive
                          ? "bg-[var(--panel)] text-[var(--ink)] shadow-[inset_3px_0_0_var(--accent)]"
                          : "text-[var(--muted)] hover:bg-[var(--panel)]/60 hover:text-[var(--ink)]",
                      )
                    }
                  >
                    <Icon className="h-4 w-4 shrink-0" aria-hidden />
                    {t(`nav.${item.key}`)}
                  </NavLink>
                );
              })}
            </div>
          ))}
        </nav>

        <div className="border-t border-[var(--edge)] px-2 py-2">
          {FOOTER_NAV.map((item) => {
            const Icon = item.icon;
            return (
              <NavLink
                key={item.to}
                to={item.to}
                className={({ isActive }) =>
                  cn(
                    "mb-0.5 flex items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] font-semibold",
                    isActive
                      ? "bg-[var(--panel)] text-[var(--ink)]"
                      : "text-[var(--muted)] hover:bg-[var(--panel)]/60 hover:text-[var(--ink)]",
                  )
                }
              >
                <Icon className="h-4 w-4" aria-hidden />
                {t(`nav.${item.key}`)}
              </NavLink>
            );
          })}
        </div>


        <div className="border-t border-[var(--edge)] px-3 py-3 text-[11px] text-[var(--muted)]">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-1.5">
              <span
                className={cn(
                  "h-2 w-2 rounded-full",
                  healthy ? "bg-[var(--ok)]" : "bg-[var(--bad)]",
                )}
                aria-hidden
              />
              {healthy ? t("common.databaseReady") : t("common.databaseUnavailable")}
            </span>
            <span className="mono">v{health.data?.version ?? "?"}</span>
          </div>
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center justify-between gap-4 border-b border-[var(--edge)] bg-[var(--surface)] px-5 py-2.5">
          <div className="flex min-w-0 items-center gap-3">
            <label className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
              {t("common.project")}
            </label>
            <select
              value={selectedProjectId ?? ""}
              onChange={(event) => setSelectedProjectId(event.target.value || null)}
              className="max-w-[360px] rounded-md border border-[var(--edge)] bg-[var(--bg)] px-2.5 py-1.5 text-sm"
            >
              <option value="">{t("common.noProject")}</option>
              {(projects.data ?? []).map((project) => (
                <option key={project.id} value={project.id}>
                  {project.name}
                  {project.laravel_version ? ` (Laravel ${project.laravel_version})` : ""}
                </option>
              ))}
            </select>
            {selectedProjectId ? (
              <Badge tone={projects.data?.find((p) => p.id === selectedProjectId)?.is_git ? "ok" : "warn"}>
                {projects.data?.find((p) => p.id === selectedProjectId)?.is_git
                  ? "git worktree ready"
                  : "no git repository"}
              </Badge>
            ) : null}
          </div>

          <button
            type="button"
            onClick={toggleTheme}
            className="flex items-center gap-1.5 rounded-md border border-transparent bg-[var(--brand)] px-2.5 py-1.5 text-xs text-white hover:bg-[var(--brand-hover)]"
            aria-label={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
          >
            {theme === "dark" ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
            {theme === "dark" ? t("common.light") : t("common.dark")}
          </button>
          <select
            value={i18n.language.toLowerCase().startsWith("es") ? "es" : "en"}
            onChange={(event) => setLanguage(event.target.value as "en" | "es")}
            className="rounded-md border border-[var(--edge)] bg-[var(--bg)] px-2 py-1.5 text-xs"
            aria-label={t("common.language")}
          >
            <option value="en">English</option>
            <option value="es">Español</option>
          </select>
        </header>

        <main className="thin-scroll min-h-0 flex-1 overflow-y-auto px-6 py-5">{children}</main>
      </div>
      <ChatRail />
    </div>
  );
}

export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  const phrase = usePhrase();
  return (
    <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
      <div>
        <h1 className="text-xl font-semibold tracking-tight">{phrase(title)}</h1>
        {description ? (
          <p className="mt-1 max-w-3xl text-sm text-[var(--muted)]">{phrase(description)}</p>
        ) : null}
      </div>
      {actions ? <div className="flex items-center gap-2">{actions}</div> : null}
    </div>
  );
}


