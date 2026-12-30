import { useQuery } from "@tanstack/react-query";
import { ArrowRight, Database, FolderPlus } from "lucide-react";
import { Link } from "react-router-dom";

import { PageHeader } from "../components/layout";
import { Badge, Button, Card, Empty, ErrorBox, Stat, Table, Td } from "../components/ui";
import { formatCost, formatDate, statusTone, titleCase } from "../lib/format";
import { api } from "../lib/ipc";

export default function Dashboard() {
  const summary = useQuery({ queryKey: ["dashboard"], queryFn: api.dashboard });
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const runs = useQuery({
    queryKey: ["runs", "recent"],
    queryFn: () => api.runsList(undefined, 8),
  });

  const projectName = (id: string) =>
    projects.data?.find((project) => project.id === id)?.name ?? id.slice(0, 8);

  const data = summary.data;

  return (
    <>
      <PageHeader
        title="Dashboard"
        description="Real state of every registered project, run, provider and agent. Nothing here is simulated."
        actions={
          <Link to="/projects">
            <Button>
              <FolderPlus className="h-4 w-4" /> New project
            </Button>
          </Link>
        }
      />

      {summary.error ? <ErrorBox error={summary.error} /> : null}

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat label="Projects" value={data?.projects ?? 0} hint="registered and scanned" />
        <Stat
          label="Active migrations"
          value={(data?.runs_running ?? 0) + (data?.runs_paused ?? 0)}
          hint={`${data?.runs_running ?? 0} running · ${data?.runs_paused ?? 0} paused`}
          tone="warn"
        />
        <Stat
          label="Completed"
          value={data?.runs_completed ?? 0}
          hint="with validation evidence"
          tone="ok"
        />
        <Stat
          label="Failed"
          value={data?.runs_failed ?? 0}
          hint="never hidden"
          tone={data && data.runs_failed > 0 ? "bad" : undefined}
        />
      </div>

      <div className="mt-3 grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat
          label="Providers configured"
          value={data?.configured_providers ?? 0}
          hint="keys live in the OS keychain"
        />
        <Stat
          label="Agents over ACP"
          value={data?.healthy_agents ?? 0}
          hint="handshake verified"
        />
        <Stat
          label="Tokens"
          value={((data?.tokens_in ?? 0) + (data?.tokens_out ?? 0)).toLocaleString()}
          hint={`${data?.tokens_in ?? 0} in · ${data?.tokens_out ?? 0} out`}
        />
        <Stat
          label="AI cost"
          value={formatCost(data?.estimated_cost_usd ?? 0)}
          hint="recorded per call"
        />
      </div>

      <div className="mt-5">
        <Card
          title="What you can do"
          subtitle="The migration path, in order. Every step is separate and auditable."
        >
          <ol className="grid gap-3 md:grid-cols-2 xl:grid-cols-5">
            {[
              {
                to: "/analysis",
                step: "1",
                title: "Analyze",
                body: "Map routes, models, requests and risks without writing to the PHP project.",
              },
              {
                to: "/planner",
                step: "2",
                title: "Plan",
                body: "Build a weighted migration plan and approve the version to execute.",
              },
              {
                to: "/workspace",
                step: "3",
                title: "Convert",
                body: "Generate the Rust target, review each file and revert task checkpoints.",
              },
              {
                to: "/validation",
                step: "4",
                title: "Validate",
                body: "Run compile, tests, security, replay and API contract evidence.",
              },
              {
                to: "/reports",
                step: "5",
                title: "Review",
                body: "Export reports and keep the full history of runs and approvals.",
              },
            ].map((item) => (
              <li key={item.to}>
                <Link
                  to={item.to}
                  className="flex h-full flex-col rounded-lg border border-[var(--edge)] p-3 transition hover:border-[var(--accent)]"
                >
                  <span className="flex items-center gap-2 text-sm font-semibold">
                    <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[var(--brand)] text-[11px] text-white">
                      {item.step}
                    </span>
                    {item.title}
                  </span>
                  <span className="mt-2 text-xs leading-snug text-[var(--muted)]">{item.body}</span>
                  <span className="mt-auto pt-2 text-[11px] text-[var(--accent)]">
                    Open <ArrowRight className="inline h-3 w-3" />
                  </span>
                </Link>
              </li>
            ))}
          </ol>
          <p className="mt-3 text-xs text-[var(--muted)]">
            {"The original Laravel project stays read-only. Conversion writes to a separate target, and a task is only complete when the validation evidence says so."}
          </p>
        </Card>
      </div>

      <div className="mt-3">
        <Card
          title="Database portability"
          subtitle="Keep Laravel and move its MySQL database to PostgreSQL with evidence at every step."
          actions={
            <Link to="/database" className="text-xs text-[var(--accent)] hover:underline">
              Open <ArrowRight className="inline h-3 w-3" />
            </Link>
          }
        >
          <div className="flex flex-wrap items-start gap-3">
            <span className="rounded-lg border border-[var(--edge)] p-2 text-[var(--accent)]">
              <Database className="h-5 w-5" />
            </span>
            <p className="max-w-3xl text-xs leading-relaxed text-[var(--muted)]">
              Inspect the live MySQL catalog, generate PostgreSQL DDL, copy rows,
              compare canonical hashes, run PHP tests and HTTP replay, then approve a
              cutover. Views, triggers, routines and events stay blocked until a
              reviewed PostgreSQL translation is attached.
            </p>
          </div>
        </Card>
      </div>

      <div className="mt-5 grid gap-4 xl:grid-cols-[1.4fr_1fr]">
        <Card
          title="Recent runs"
          subtitle="Analysis, upgrade and migration activity"
          actions={
            <Link to="/history" className="text-xs text-[var(--accent)] hover:underline">
              Full history <ArrowRight className="inline h-3 w-3" />
            </Link>
          }
        >
          {runs.error ? <ErrorBox error={runs.error} /> : null}
          {runs.data && runs.data.length === 0 ? (
            <Empty
              title="No runs yet"
              hint="Add a Laravel project and run the analysis to create the first run."
            />
          ) : (
            <Table head={["Project", "Kind", "State", "Started"]} empty={runs.data?.length === 0}>
              {(runs.data ?? []).map((run) => (
                <tr key={run.id}>
                  <Td>{projectName(run.project_id)}</Td>
                  <Td>{titleCase(run.kind)}</Td>
                  <Td>
                    <Badge tone={statusTone(run.state)}>{titleCase(run.state)}</Badge>
                  </Td>
                  <Td className="text-[var(--muted)]">{formatDate(run.created_at)}</Td>
                </tr>
              ))}
            </Table>
          )}
        </Card>

        <div className="space-y-4">
          <Card title="Last analysis" subtitle="Static + structural, read-only">
            <p className="text-2xl font-semibold">
              {formatDate(data?.last_analysis_at ?? null)}
            </p>
            <p className="mt-1 text-xs text-[var(--muted)]">
              Last activity {formatDate(data?.last_activity_at ?? null)}
            </p>
          </Card>

          <Card title="Registered projects" subtitle="Click a project to analyse it">
            {projects.data && projects.data.length === 0 ? (
              <Empty title="No projects" hint="Add your first Laravel project to begin." />
            ) : (
              <ul className="space-y-2">
                {(projects.data ?? []).slice(0, 5).map((project) => (
                  <li key={project.id}>
                    <Link
                      to="/projects"
                      className="flex items-center justify-between rounded-md border border-[var(--edge)] px-3 py-2 text-sm hover:border-[var(--accent)]"
                    >
                      <span className="truncate">{project.name}</span>
                      <Badge tone={project.is_git ? "ok" : "warn"}>
                        {project.laravel_version ?? "unknown"}
                      </Badge>
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </Card>
        </div>
      </div>
    </>
  );
}
