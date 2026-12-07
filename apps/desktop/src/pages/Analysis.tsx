import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, PlayCircle } from "lucide-react";
import { Link } from "react-router-dom";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  Empty,
  ErrorBox,
  KeyValueList,
  Select,
  Spinner,
  Table,
  Td,
  type Tone,
} from "../components/ui";
import { formatBytes, formatDate, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import { api } from "../lib/ipc";
import { useAppStore } from "../stores/app";

function riskTone(level: string): Tone {
  switch (level) {
    case "low":
      return "ok";
    case "medium":
      return "warn";
    case "high":
      return "bad";
    default:
      return "neutral";
  }
}

export default function Analysis() {
  const queryClient = useQueryClient();
  const { projectId, project, projects } = useSelectedProject();
  const readablePath = (value: string | null | undefined) =>
    value ? value.replace(/^\\\\\?\\/, "") : "";
  const setSelectedProjectId = useAppStore((state) => state.setSelectedProjectId);

  const detail = useQuery({
    queryKey: ["project", projectId],
    queryFn: () => api.projectOpen(projectId ?? ""),
    enabled: projectId !== null,
  });

  const add = useMutation({
    mutationFn: async () => {
      const directory = await api.pickDirectory();
      if (!directory) return null;
      return api.projectAdd(directory);
    },
    onSuccess: (added) => {
      if (!added) return;
      setSelectedProjectId(added.id);
      toast.success(`Reading ${added.name}`);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
      void queryClient.invalidateQueries({ queryKey: ["project", added.id] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const run = useMutation({
    mutationFn: () => api.analysisRun(projectId ?? ""),
    onSuccess: (summary) => {
      toast.success(
        `Analysed ${summary.analysis.routes.length} routes and ${summary.analysis.models.length} models`,
      );
      void queryClient.invalidateQueries({ queryKey: ["project", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  if (!projectId) {
    return (
      <>
        <PageHeader
          title="Project Analysis"
          description="Analysis reads the project folder selected in the top bar. Choose an existing project or add the folder that contains composer.json."
          actions={
            <Button onClick={() => add.mutate()} busy={add.isPending}>
              <FolderPlus className="h-4 w-4" /> Choose project folder
            </Button>
          }
        />
        <ErrorBox error={add.error} />
        {projects.length > 0 ? (
          <Card title="Registered projects" subtitle="Select the source folder to analyse">
            <Select
              value={projectId ?? ""}
              onChange={(event) => setSelectedProjectId(event.target.value || null)}
            >
              <option value="">Select a project…</option>
              {projects.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name} — {readablePath(item.resolved_path)}
                </option>
              ))}
            </Select>
          </Card>
        ) : null}
        <div className="mt-4">
          <Empty
            title="Select a project first"
            hint="Analysis never copies files: it reads the original folder on disk. Add the Laravel folder or pick a registered project above."
            action={
              <div className="mt-2 flex items-center gap-3">
                <Button size="sm" variant="subtle" onClick={() => add.mutate()} busy={add.isPending}>
                  <FolderPlus className="h-3.5 w-3.5" /> Add folder
                </Button>
                <Link to="/projects" className="text-sm text-[var(--accent)] hover:underline">
                  Open Project Library
                </Link>
              </div>
            }
          />
        </div>
      </>
    );
  }

  const analysis = detail.data?.analysis;
  const detailError = detail.error;

  return (
    <>
      <PageHeader
        title="Project Analysis"
        description="Static structure, Composer metadata, dependency graph and risks. The project is never modified; the tree hash can be compared before and after."
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="subtle" onClick={() => add.mutate()} busy={add.isPending}>
              <FolderPlus className="h-4 w-4" /> Add folder
            </Button>
            <Button onClick={() => run.mutate()} busy={run.isPending}>
              <PlayCircle className="h-4 w-4" /> {analysis ? "Re-run analysis" : "Run analysis"}
            </Button>
          </div>
        }
      />

      <ErrorBox error={detailError ?? run.error} />

      {detail.isLoading ? <Spinner label="Loading project" /> : null}

      <Card
        title="Project source"
        subtitle="Read directly from this folder on disk; nothing is copied or modified."
      >
        <Select
          value={projectId ?? ""}
          onChange={(event) => setSelectedProjectId(event.target.value || null)}
        >
          {projects.map((item) => (
            <option key={item.id} value={item.id}>
              {item.name} — {readablePath(item.resolved_path)}
            </option>
          ))}
        </Select>
        <p className="mono mt-2 break-all text-[11px] text-[var(--muted)]">
          {readablePath(project?.resolved_path) || "No folder selected"}
        </p>
      </Card>

      {project ? (
        <Card title="Project" subtitle={readablePath(project.resolved_path)}>
          <KeyValueList
            items={[
              { label: "Laravel", value: project.laravel_version ?? "unknown" },
              { label: "PHP", value: project.php_constraint ?? "unknown" },
              {
                label: "Git",
                value: project.is_git ? "repository (worktree capable)" : "no repository",
              },
              { label: "Last scan", value: formatDate(project.last_scan_at) },
            ]}
          />
        </Card>
      ) : null}

      {!analysis && !detail.isLoading ? (
        <div className="mt-4">
          <Empty
            title="No analysis stored"
            hint="Run the analysis to extract routes, models, requests, migrations and the dependency graph."
          />
        </div>
      ) : null}

      {analysis ? (
        <div className="mt-4 space-y-4">
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
              <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Files</p>
              <p className="text-lg font-semibold">{analysis.scan.file_count}</p>
              <p className="text-[11px] text-[var(--muted)]">
                {formatBytes(analysis.scan.total_bytes)}
              </p>
            </div>
            <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
              <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Routes</p>
              <p className="text-lg font-semibold">{analysis.routes.length}</p>
            </div>
            <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
              <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Models</p>
              <p className="text-lg font-semibold">{analysis.models.length}</p>
            </div>
            <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
              <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
                Dependency cycles
              </p>
              <p className="text-lg font-semibold">{analysis.graph.cycles.length}</p>
            </div>
          </div>

          {analysis.scan.warnings.length > 0 ? (
            <Card title="Warnings">
              <ul className="list-inside list-disc space-y-1 text-xs text-[var(--warn)]">
                {analysis.scan.warnings.map((warning) => (
                  <li key={warning}>{warning}</li>
                ))}
              </ul>
            </Card>
          ) : null}

          <Card
            title="Risks and unsupported capabilities"
            subtitle="Anything without a documented target equivalent is listed, never silently converted."
          >
            {analysis.risks.length === 0 ? (
              <p className="text-sm text-[var(--muted)]">No risks detected by the static rules.</p>
            ) : (
              <Table head={["Level", "Finding", "Detail", "Files"]}>
                {analysis.risks.map((risk) => (
                  <tr key={risk.id}>
                    <Td>
                      <Badge tone={riskTone(risk.level)}>{titleCase(risk.level)}</Badge>
                    </Td>
                    <Td className="font-medium">{risk.title}</Td>
                    <Td className="text-xs text-[var(--muted)]">{risk.detail}</Td>
                    <Td className="mono max-w-[260px] text-[11px] text-[var(--muted)]">
                      {risk.files.slice(0, 4).join(", ")}
                      {risk.files.length > 4 ? ` +${risk.files.length - 4}` : ""}
                    </Td>
                  </tr>
                ))}
              </Table>
            )}

            {analysis.unsupported.length > 0 ? (
              <div className="mt-3 rounded-md border border-[var(--bad)]/30 bg-[var(--bad)]/5 p-3">
                <p className="text-xs font-medium text-[var(--bad)]">
                  No known equivalent in laravel-rust 0.2.0
                </p>
                <ul className="mt-1 list-inside list-disc text-xs text-[var(--muted)]">
                  {analysis.unsupported.map((item) => (
                    <li key={item}>{item}</li>
                  ))}
                </ul>
              </div>
            ) : null}
          </Card>

          <Card
            title="Routes"
            subtitle={`${analysis.routes.length} extracted from route files. API routes are mounted under /api by laravel-rust.`}
          >
            <Table head={["Method", "Path", "Handler", "Middleware", "Source"]}>
              {analysis.routes.slice(0, 200).map((route) => (
                <tr key={`${route.method}-${route.path}-${route.line}`}>
                  <Td className="mono text-xs font-semibold">{route.method}</Td>
                  <Td className="mono text-xs">{route.path}</Td>
                  <Td className="mono text-xs text-[var(--muted)]">{route.handler ?? "—"}</Td>
                  <Td className="text-xs text-[var(--muted)]">
                    {route.middleware.join(", ") || "—"}
                  </Td>
                  <Td className="text-[11px] text-[var(--muted)]">
                    {route.source}:{route.line}
                  </Td>
                </tr>
              ))}
            </Table>
          </Card>

          <Card title="Models" subtitle="Casts and relations inform the target type mapping">
            {analysis.models.length === 0 ? (
              <p className="text-sm text-[var(--muted)]">No models detected.</p>
            ) : (
              <Table head={["Model", "Table", "Fillable", "Casts", "Relations"]}>
                {analysis.models.map((model) => (
                  <tr key={model.class}>
                    <Td className="font-medium">{model.class}</Td>
                    <Td className="mono text-xs">{model.table ?? "convention"}</Td>
                    <Td className="text-xs text-[var(--muted)]">{model.fillable.join(", ") || "—"}</Td>
                    <Td className="text-xs text-[var(--muted)]">
                      {Object.entries(model.casts)
                        .map(([key, value]) => `${key}:${value}`)
                        .join(", ") || "—"}
                    </Td>
                    <Td className="text-xs text-[var(--muted)]">
                      {model.relations.map((relation) => `${relation.method}(${relation.kind})`).join(", ") || "—"}
                    </Td>
                  </tr>
                ))}
              </Table>
            )}
          </Card>

          {analysis.graph.cycles.length > 0 ? (
            <Card title="Dependency cycles" subtitle="Conversion order cannot follow imports alone">
              <ul className="space-y-2 text-xs">
                {analysis.graph.cycles.map((cycle) => (
                  <li key={cycle.join("-")} className="mono text-[var(--warn)]">
                    {cycle.join(" → ")}
                  </li>
                ))}
              </ul>
            </Card>
          ) : null}
        </div>
      ) : null}
    </>
  );
}


