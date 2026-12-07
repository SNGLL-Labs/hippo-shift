import { useMutation, useQuery } from "@tanstack/react-query";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { FileText, FolderOpen } from "lucide-react";
import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  Empty,
  ErrorBox,
  Field,
  Select,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { api, type ReportResult } from "../lib/ipc";

export default function Reports() {
  const [params, setParams] = useSearchParams();
  const runs = useQuery({ queryKey: ["runs", "reports"], queryFn: () => api.runsList(undefined, 200) });
  const [runId, setRunId] = useState<string>(params.get("run") ?? "");
  const [format, setFormat] = useState("md");
  const [result, setResult] = useState<ReportResult | null>(null);

  useEffect(() => {
    if (!runId && runs.data && runs.data.length > 0) {
      setRunId(runs.data[0].id);
    }
  }, [runId, runs.data]);

  const generate = useMutation({
    mutationFn: () => api.report(runId, format),
    onSuccess: (report) => {
      setResult(report);
      toast.success("Report written");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const selectedRun = runs.data?.find((run) => run.id === runId) ?? null;

  const reveal = async () => {
    if (!result) {
      return;
    }
    try {
      await revealItemInDir(result.path);
    } catch (error) {
      toast.error((error as Error).message);
    }
  };

  return (
    <>
      <PageHeader
        title="Reports"
        description="Markdown, JSON, HTML and native PDF generated from stored runs."
        actions={
          <Button
            onClick={() => generate.mutate()}
            busy={generate.isPending}
            disabled={!runId}
          >
            <FileText className="h-4 w-4" /> Generate report
          </Button>
        }
      />

      <ErrorBox error={runs.error ?? generate.error} />

      <Card title="Source run">
        {runs.isLoading ? <Spinner /> : null}
        {runs.data && runs.data.length === 0 ? (
          <Empty title="No runs" hint="Create a run first." />
        ) : (
          <div className="grid gap-3 md:grid-cols-[1fr_200px]">
            <Field label="Run">
              <Select
                value={runId}
                onChange={(event) => {
                  setRunId(event.target.value);
                  setParams({ run: event.target.value });
                  setResult(null);
                }}
              >
                {(runs.data ?? []).map((run) => (
                  <option key={run.id} value={run.id}>
                    {titleCase(run.kind)} · {formatDate(run.created_at)} · {run.id.slice(0, 8)}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Format">
              <Select value={format} onChange={(event) => setFormat(event.target.value)}>
                <option value="md">Markdown</option>
                <option value="json">JSON</option>
                <option value="html">HTML</option>
                <option value="pdf">PDF</option>
              </Select>
            </Field>
          </div>
        )}

        {runId ? (
          <div className="mt-3 flex flex-wrap items-center gap-2 text-xs text-[var(--muted)]">
            {selectedRun ? (
              <>
                <Badge tone={statusTone(selectedRun.state)}>
                  {titleCase(selectedRun.state)}
                </Badge>
                <span className="mono">{runId}</span>
              </>
            ) : null}
          </div>
        ) : null}
      </Card>

      {result ? (
        <div className="mt-4">
          <Card
            title="Report"
            subtitle={result.path}
            actions={
              <Button size="sm" variant="subtle" onClick={() => void reveal()}>
                <FolderOpen className="h-3.5 w-3.5" /> Reveal
              </Button>
            }
          >
            <pre className="mono max-h-[520px] overflow-auto whitespace-pre-wrap rounded-md bg-[var(--bg)] p-3 text-[11px]">
              {result.content}
            </pre>
          </Card>
        </div>
      ) : null}

      <div className="mt-4">
        <Card title="Included sections">
          <Table head={["Section", "Source"]}>
            <tr>
              <Td>Project and run metadata</Td>
              <Td className="text-[var(--muted)]">projects, runs</Td>
            </tr>
            <tr>
              <Td>Plan and task states</Td>
              <Td className="text-[var(--muted)]">plan_versions, phases, tasks</Td>
            </tr>
            <tr>
              <Td>Conversions and review notes</Td>
              <Td className="text-[var(--muted)]">conversions</Td>
            </tr>
            <tr>
              <Td>Validation evidence</Td>
              <Td className="text-[var(--muted)]">
                validation_runs / validation_results (when produced)
              </Td>
            </tr>
          </Table>
        </Card>
      </div>
    </>
  );
}

