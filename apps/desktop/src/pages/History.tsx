import { useQuery } from "@tanstack/react-query";
import { FileText } from "lucide-react";
import { Link } from "react-router-dom";

import { PageHeader } from "../components/layout";
import { Badge, Card, Empty, ErrorBox, Spinner, Table, Td } from "../components/ui";
import { formatCost, formatDate, statusTone, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import { api } from "../lib/ipc";

export default function HistoryPage() {
  const { projectId, project } = useSelectedProject();

  const runs = useQuery({
    queryKey: ["runs", "history", projectId],
    queryFn: () => api.runsList(projectId ?? undefined, 200),
  });

  return (
    <>
      <PageHeader
        title="Migration History"
        description="Every run is durable. Interrupted runs are marked on startup; nothing is assumed complete because a process exited."
      />

      <ErrorBox error={runs.error} />

      <Card
        title={project ? `Runs · ${project.name}` : "All runs"}
        subtitle="Analysis, upgrade and migration runs with their spend and artifacts"
      >
        {runs.isLoading ? <Spinner /> : null}
        {runs.data && runs.data.length === 0 ? (
          <Empty title="No runs recorded" hint="Run an analysis or a conversion to create history." />
        ) : (
          <Table head={["Kind", "State", "Created", "Spend", "Worktree / target", "Error", ""]}>
            {(runs.data ?? []).map((run) => (
              <tr key={run.id}>
                <Td className="font-medium">{titleCase(run.kind)}</Td>
                <Td>
                  <Badge tone={statusTone(run.state)}>{titleCase(run.state)}</Badge>
                </Td>
                <Td className="text-[var(--muted)]">{formatDate(run.created_at)}</Td>
                <Td className="mono text-xs">{formatCost(run.spent_usd)}</Td>
                <Td className="mono max-w-[320px] truncate text-[11px] text-[var(--muted)]">
                  {run.worktree_path ?? run.target_path ?? "—"}
                </Td>
                <Td className="max-w-[280px] text-[11px] text-[var(--bad)]">
                  {run.error ?? ""}
                </Td>
                <Td>
                  <Link
                    to={`/reports?run=${run.id}`}
                    className="inline-flex items-center gap-1 text-xs text-[var(--accent)] hover:underline"
                  >
                    <FileText className="h-3.5 w-3.5" /> Report
                  </Link>
                </Td>
              </tr>
            ))}
          </Table>
        )}
      </Card>

      <p className="mt-3 text-[11px] text-[var(--muted)]">
        Use the project selector in the top bar to narrow the history to one project. Runs never
        disappear when a migration is paused or interrupted.
      </p>
    </>
  );
}
