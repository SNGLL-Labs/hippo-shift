import { DiffEditor, Editor } from "@monaco-editor/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FileCode2, FolderOpen, PlayCircle, RotateCcw, ShieldCheck } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  Empty,
  ErrorBox,
  Field,
  Input,
  Modal,
  Select,
  Spinner,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import {
  api,
  approveScope,
  type CompileReport,
  type ConversionResult,
} from "../lib/ipc";
import { useAppStore } from "../stores/app";

import "../lib/monaco";

type Tab = "php" | "rust" | "diff";

export default function Workspace() {
  const queryClient = useQueryClient();
  const { projectId } = useSelectedProject();
  const theme = useAppStore((state) => state.theme);

  const [targetDir, setTargetDir] = useState("");
  const [controller, setController] = useState("");
  const [strategy, setStrategy] = useState("single");
  const [result, setResult] = useState<ConversionResult | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("diff");

  const [pendingScope, setPendingScope] = useState<{ scope: string } | null>(null);
  const [understood, setUnderstood] = useState(false);
  const [compiling, setCompiling] = useState(false);
  const [report, setReport] = useState<CompileReport | null>(null);

  const subagents = useQuery({ queryKey: ["subagents"], queryFn: api.subagentsGet });
  const canUseMulti = Boolean(subagents.data?.enabled && subagents.data.agents.length);

  const analysis = useQuery({
    queryKey: ["project", projectId],
    queryFn: () => api.projectOpen(projectId ?? ""),
    enabled: projectId !== null,
  });

  const controllers = useMemo(() => {
    const handlers = (analysis.data?.analysis?.routes ?? [])
      .map((route) => route.handler)
      .filter((handler): handler is string => Boolean(handler));
    return Array.from(
      new Set(handlers.map((handler) => handler.split("@")[0])),
    ).sort();
  }, [analysis.data]);

  useEffect(() => {
    if (!controller && controllers.length > 0) {
      setController(controllers[0]);
    }
  }, [controller, controllers]);

  const convert = useMutation({
    mutationFn: () =>
      api.conversionRun(projectId ?? "", targetDir, controller || undefined, strategy),
    onSuccess: (conversion) => {
      setResult(conversion);
      setReport(null);
      toast.success(`${conversion.written.length} files generated in the target directory`);
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const conversions = useQuery({
    queryKey: ["conversions", result?.run_id],
    queryFn: () => api.conversions(result?.run_id ?? ""),
    enabled: Boolean(result?.run_id),
  });
  const checkpoints = useQuery({
    queryKey: ["checkpoints", result?.run_id],
    queryFn: () => api.conversionCheckpoints(result?.run_id ?? ""),
    enabled: Boolean(result?.run_id),
  });

  useEffect(() => {
    if (!selectedId && conversions.data && conversions.data.length > 0) {
      setSelectedId(conversions.data[0].id);
    }
  }, [conversions.data, selectedId]);

  const approveConversion = useMutation({
    mutationFn: (id: string) => api.conversionApprove(id),
    onSuccess: () => {
      toast.success("Conversion approved");
      void queryClient.invalidateQueries({ queryKey: ["conversions"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const selected =
    conversions.data?.find((conversion) => conversion.id === selectedId) ?? null;

  const pickTarget = async () => {
    const directory = await api.pickDirectory();
    if (directory) {
      setTargetDir(directory);
    }
  };

  const revert = useMutation({
    mutationFn: async (checkpointId: string) => {
      if (!checkpointId) throw new Error("No checkpoint for this conversion");
      if (!window.confirm("Revert this task and restore the previous generated files?")) {
        throw new Error("cancelled");
      }
      const scope = JSON.stringify({
        checkpoint_id: checkpointId,
        kind: "checkpoint_revert",
      });
      const approval = await approveScope("checkpoint_revert", scope);
      return api.conversionRevert(checkpointId, approval.id);
    },
    onSuccess: () => {
      toast.success("Task reverted");
      void queryClient.invalidateQueries({ queryKey: ["conversions"] });
      void queryClient.invalidateQueries({ queryKey: ["checkpoints"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const requestCompile = async () => {
    const directory = result?.target_dir ?? targetDir;
    if (!directory) {
      toast.error("Choose the generated Rust directory first");
      return;
    }
    try {
      const scope = await api.compileScope(directory);
      setUnderstood(false);
      setPendingScope({ scope });
    } catch (error) {
      toast.error((error as Error).message);
    }
  };

  const confirmCompile = async () => {
    const directory = result?.target_dir ?? targetDir;
    const scope = pendingScope?.scope;
    if (!directory || !scope) {
      return;
    }
    setCompiling(true);
    try {
      const approval = await approveScope("cargo_check", scope);
      const compileReport = await api.compile(directory, approval.id, projectId ?? undefined);
      setReport(compileReport);
      setPendingScope(null);
      toast.success(compileReport.success ? "cargo check passed" : "cargo check failed");
    } catch (error) {
      toast.error((error as Error).message);
    } finally {
      setCompiling(false);
    }
  };

  if (!projectId) {
    return (
      <>
        <PageHeader
          title="Migration Workspace"
          description="Laravel PHP → Laravel for Rust conversion workspace. Select a project first; the original PHP folder is never modified."
        />
        <Empty
          title="Select a project first"
          hint="This workspace migrates Laravel PHP to Laravel for Rust. It converts the analysed controller into a separate Rust target directory; it does not upgrade PHP itself."
          action={
            <Link to="/projects" className="mt-2 text-sm text-[var(--accent)] hover:underline">
              Go to Projects
            </Link>
          }
        />
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="Migration Workspace"
        description="Laravel PHP → Rust migration workspace. Converts one model, its form request, one controller and its routes against the pinned Laravel for Rust 0.2.0 profile."
        actions={
          <Button onClick={() => convert.mutate()} busy={convert.isPending} disabled={!targetDir || !controller}>
            <PlayCircle className="h-4 w-4" /> Convert
          </Button>
        }
      />

      <Card
        title="How this workspace works"
        subtitle="This is the frontend-to-Rust migration path, not a PHP upgrade."
      >
        <ol className="grid gap-3 text-xs text-[var(--muted)] md:grid-cols-4">
          <li><span className="font-semibold text-[var(--ink)]">1. Analyse</span><br />Read the Laravel routes and controllers. The original folder is read-only.</li>
          <li><span className="font-semibold text-[var(--ink)]">2. Choose target</span><br />Pick a separate Laravel for Rust 0.2.0 directory created with `laravel new --rust`.</li>
          <li><span className="font-semibold text-[var(--ink)]">3. Convert</span><br />Generate the Rust model, validation, handler and routes, with reviewer notes.</li>
          <li><span className="font-semibold text-[var(--ink)]">4. Validate</span><br />Compile the target, inspect the diff and use checkpoint revert if needed.</li>
        </ol>
        <p className="mt-3 rounded-md border border-[var(--edge)] bg-[var(--panel)] px-3 py-2 text-xs text-[var(--muted)]">
          Migration means Laravel PHP → Laravel for Rust. PHP framework upgrades belong to the <strong>Laravel Upgrade</strong> tab in Migration Planner.
        </p>
      </Card>

      <ErrorBox error={analysis.error ?? convert.error} />

      <Card
        title="Target"
        subtitle="An existing Laravel for Rust 0.2.0 project, outside the original Laravel directory"
      >
        <div className="grid gap-3 md:grid-cols-[1fr_240px_180px_auto]">
          <Field
            label="Target directory"
            hint="Create it with `laravel new --rust`; it must contain Cargo.toml."
          >
            <div className="flex gap-2">
              <Input
                value={targetDir}
                onChange={(event) => setTargetDir(event.target.value)}
                placeholder="C:\\work\\blog-rust"
              />
              <Button type="button" variant="ghost" onClick={() => void pickTarget()}>
                <FolderOpen className="h-4 w-4" />
              </Button>
            </div>
          </Field>
          <Field label="Controller" hint="Extracted from the stored analysis">
            <Select value={controller} onChange={(event) => setController(event.target.value)}>
              {controllers.length === 0 ? <option value="">no controllers</option> : null}
              {controllers.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="AI route" hint="Multi-agent uses the sub-agents as fallbacks">
            <Select value={strategy} onChange={(event) => setStrategy(event.target.value)} disabled={!canUseMulti}>
              <option value="single">1 agent</option>
              <option value="multi">Multi-agent</option>
            </Select>
          </Field>
          <div className="flex items-end">
            {analysis.isLoading ? <Spinner label="Analysing" /> : null}
          </div>
        </div>

        <p className="mt-2 text-[11px] text-[var(--muted)]">
          Generated symbols are checked against the profile allowlist before anything is written.
          Anything without a documented equivalent is returned as <code className="mono">needs_review</code> with a reason.
        </p>
      </Card>

      {result ? (
        <div className="mt-4 space-y-4">
          {result.review ? (
            <Card title="Multi-agent review" subtitle="Generated by the configured sub-agents">
              <p className="whitespace-pre-wrap text-xs leading-relaxed text-[var(--muted)]">{result.review}</p>
            </Card>
          ) : null}
          <Card
            title={`Conversion run ${result.run_id.slice(0, 8)}`}
            subtitle={`${result.written.length} files written under ${result.target_dir}`}
            actions={
              <div className="flex items-center gap-2">
                <Badge tone={result.drafts.some((draft) => draft.status === "needs_review") ? "warn" : "ok"}>
                  {result.drafts.filter((draft) => draft.status === "needs_review").length} need review
                </Badge>
                {result.checkpoint_id ? (
                  <Button
                    size="sm"
                    variant="ghost"
                    busy={revert.isPending}
                    onClick={() => result.checkpoint_id && revert.mutate(result.checkpoint_id)}
                  >
                    <RotateCcw className="h-3.5 w-3.5" /> Revert last task
                  </Button>
                ) : null}
              </div>
            }
          >
            <ul className="mono space-y-1 text-[11px] text-[var(--muted)]">
              {result.written.map((path) => (
                <li key={path} className="truncate">
                  {path}
                </li>
              ))}
            </ul>

            {checkpoints.data && checkpoints.data.length > 0 ? (
              <div className="mt-3 rounded-md border border-[var(--edge)] p-3">
                <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                  Task checkpoints
                </p>
                <ul className="space-y-1.5">
                  {checkpoints.data.map((checkpoint) => (
                    <li key={checkpoint.id} className="flex items-center justify-between gap-2">
                      <span className="min-w-0 truncate text-xs">{checkpoint.label}</span>
                      <Button
                        size="sm"
                        variant="ghost"
                        busy={revert.isPending}
                        onClick={() => revert.mutate(checkpoint.id)}
                      >
                        <RotateCcw className="h-3.5 w-3.5" /> Revert
                      </Button>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}


            {result.drafts.some((draft) => draft.reasons.length > 0) ? (
              <div className="mt-3 rounded-md border border-[var(--warn)]/30 bg-[var(--warn)]/5 p-3 text-xs text-[var(--warn)]">
                <ul className="list-inside list-disc space-y-1">
                  {result.drafts.flatMap((draft) =>
                    draft.reasons.map((reason) => <li key={`${draft.source_path}-${reason}`}>{reason}</li>),
                  )}
                </ul>
              </div>
            ) : null}
          </Card>

          <Card title="Files" subtitle="PHP source and generated Rust, compared">
            {conversions.isLoading ? <Spinner /> : null}
            {conversions.data && conversions.data.length === 0 ? (
              <p className="text-sm text-[var(--muted)]">No conversion records.</p>
            ) : (
              <div className="grid gap-3 lg:grid-cols-[280px_1fr]">
                <ul className="space-y-1">
                  {(conversions.data ?? []).map((conversion) => (
                    <li key={conversion.id}>
                      <button
                        type="button"
                        onClick={() => setSelectedId(conversion.id)}
                        className={`w-full rounded-md border px-2.5 py-2 text-left text-xs ${
                          selectedId === conversion.id
                            ? "border-[var(--accent)] bg-[var(--panel)]"
                            : "border-[var(--edge)] hover:border-[var(--accent)]"
                        }`}
                      >
                        <p className="mono truncate">{conversion.target_path.split(/[\\/]/).pop()}</p>
                        <p className="truncate text-[11px] text-[var(--muted)]">
                          {conversion.source_path}
                        </p>
                      </button>
                    </li>
                  ))}
                </ul>

                <div className="min-w-0">
                  {selected ? (
                    <>
                      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-xs">
                          <Badge tone={statusTone(selected.status)}>{titleCase(selected.status)}</Badge>
                          <span className="text-[var(--muted)]">{formatDate(selected.updated_at)}</span>
                        </div>
                        <div className="flex items-center gap-1.5">
                          <Button
                            size="sm"
                            variant={tab === "php" ? "subtle" : "ghost"}
                            onClick={() => setTab("php")}
                          >
                            PHP
                          </Button>
                          <Button
                            size="sm"
                            variant={tab === "rust" ? "subtle" : "ghost"}
                            onClick={() => setTab("rust")}
                          >
                            Rust
                          </Button>
                          <Button
                            size="sm"
                            variant={tab === "diff" ? "subtle" : "ghost"}
                            onClick={() => setTab("diff")}
                          >
                            Diff
                          </Button>
                          <Button
                            size="sm"
                            onClick={() => approveConversion.mutate(selected.id)}
                          >
                            <ShieldCheck className="h-3.5 w-3.5" /> Approve
                          </Button>
                        </div>
                      </div>

                      {tab === "diff" ? (
                        <div className="overflow-hidden rounded-md border border-[var(--edge)]">
                          <DiffEditor
                            height="460px"
                            language="rust"
                            original={selected.php}
                            modified={selected.rust}
                            theme={theme === "dark" ? "vs-dark" : "light"}
                            options={{
                              readOnly: true,
                              renderSideBySide: true,
                              minimap: { enabled: false },
                              fontSize: 12,
                              scrollBeyondLastLine: false,
                            }}
                          />
                        </div>
                      ) : (
                        <div className="overflow-hidden rounded-md border border-[var(--edge)]">
                          <Editor
                            height="460px"
                            language={tab === "php" ? "php" : "rust"}
                            value={tab === "php" ? selected.php : selected.rust}
                            theme={theme === "dark" ? "vs-dark" : "light"}
                            options={{
                              readOnly: true,
                              minimap: { enabled: false },
                              fontSize: 12,
                              scrollBeyondLastLine: false,
                            }}
                          />
                        </div>
                      )}

                      {selected.notes ? (
                        <pre className="mono mt-2 max-h-32 overflow-auto whitespace-pre-wrap rounded-md border border-[var(--edge)] bg-[var(--bg)] p-2 text-[11px] text-[var(--warn)]">
                          {selected.notes}
                        </pre>
                      ) : null}
                    </>
                  ) : (
                    <p className="text-sm text-[var(--muted)]">Select a file.</p>
                  )}
                </div>
              </div>
            )}
          </Card>

          <Card
            title="Compile"
            subtitle="Level 1 validation: cargo check against the pinned target"
            actions={
              <Button size="sm" variant="subtle" onClick={() => void requestCompile()}>
                <FileCode2 className="h-3.5 w-3.5" /> Request compile
              </Button>
            }
          >
            {report ? (
              <>
                <Badge tone={report.success ? "ok" : "bad"}>
                  {report.success ? "passed" : "failed"} Ã‚· {report.duration_ms} ms
                </Badge>
                <pre className="mono mt-2 max-h-64 overflow-auto rounded-md bg-[var(--bg)] p-3 text-[11px]">
                  {report.output}
                </pre>
              </>
            ) : (
              <p className="text-xs text-[var(--muted)]">
                Compiling requires an approved scope so the command, working directory and argv are
                recorded in the audit log.
              </p>
            )}
          </Card>
        </div>
      ) : (
        <div className="mt-4">
          <Empty
            title="Nothing generated yet"
            hint="Pick a target directory and convert. Files are written only there."
          />
        </div>
      )}

      <Modal
        open={pendingScope !== null}
        title="Approve cargo check"
        onClose={() => setPendingScope(null)}
      >
        <div className="space-y-3 text-sm">
          <pre className="mono max-h-40 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[11px]">
            {pendingScope?.scope}
          </pre>
          <label className="flex items-start gap-2 text-xs text-[var(--muted)]">
            <input
              type="checkbox"
              checked={understood}
              onChange={(event) => setUnderstood(event.target.checked)}
              className="mt-0.5"
            />
            I reviewed the command and authorise running it.
          </label>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPendingScope(null)}>
              Cancel
            </Button>
            <Button disabled={!understood} busy={compiling} onClick={() => void confirmCompile()}>
              Approve and compile
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}


