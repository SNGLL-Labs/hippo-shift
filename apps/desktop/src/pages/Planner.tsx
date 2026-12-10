import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCheck, ListPlus, Send, ShieldAlert } from "lucide-react";
import { useState } from "react";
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
  Modal,
  Progress,
  Select,
  Spinner,
  Table,
  Td,
  Textarea,
} from "../components/ui";
import { formatDate, percent, statusTone, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import { api, approveScope } from "../lib/ipc";

export default function Planner() {
  const queryClient = useQueryClient();
  const { projectId } = useSelectedProject();
  const [instruction, setInstruction] = useState("");
  const [strategy, setStrategy] = useState("single");
  const [pending, setPending] = useState<{
    title: string;
    scope: string;
    run: () => Promise<void>;
  } | null>(null);
  const [understood, setUnderstood] = useState(false);
  const [busy, setBusy] = useState(false);
  const [upgradeRunId, setUpgradeRunId] = useState<string | null>(null);
  const [composerOutput, setComposerOutput] = useState<string | null>(null);
  const [tab, setTab] = useState<"rust" | "upgrade">("rust");

  const subagents = useQuery({ queryKey: ["subagents"], queryFn: api.subagentsGet });
  const canUseMulti = Boolean(subagents.data?.enabled && subagents.data.agents.length);

  const plan = useQuery({
    queryKey: ["plan", projectId],
    queryFn: () => api.planGet(projectId ?? ""),
    enabled: projectId !== null,
  });

  const upgrade = useQuery({
    queryKey: ["upgrade-plan", projectId],
    queryFn: () => api.upgradePlan(projectId ?? ""),
    enabled: projectId !== null,
  });

  const generate = useMutation({
    mutationFn: () => api.planGenerate(projectId ?? ""),
    onSuccess: () => {
      toast.success("Plan generated with weighted phases");
      void queryClient.invalidateQueries({ queryKey: ["plan", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const revise = useMutation({
    mutationFn: () => api.planMessage(projectId ?? "", instruction, strategy),
    onSuccess: (view) => {
      setInstruction("");
      toast.success(`Plan revised to version ${view.version.version}`);
      void queryClient.invalidateQueries({ queryKey: ["plan", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const approve = useMutation({
    mutationFn: (versionId: string) => api.planApprove(versionId),
    onSuccess: () => {
      toast.success("Plan approved");
      void queryClient.invalidateQueries({ queryKey: ["plan", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  if (!projectId) {
    return (
      <>
        <PageHeader title="Migration Planner" description="16 weighted phases, editable and versioned." />
        <Empty
          title="Select a project first"
          hint="The planner needs a completed analysis."
          action={
            <Link to="/projects" className="mt-2 text-sm text-[var(--accent)] hover:underline">
              Go to Projects
            </Link>
          }
        />
      </>
    );
  }

  const view = plan.data ?? null;
  const tasks = view?.tasks ?? [];
  const done = tasks.filter((task) => ["passed", "approved"].includes(task.state)).length;
  const blocked = tasks.filter((task) => ["failed", "needs_review"].includes(task.state)).length;

  const requestUpgradeStep = async (index: number) => {
    try {
      const scope = await api.upgradeStepScope(projectId, index);
      const step = upgrade.data?.plan.steps[index];
      setUnderstood(false);
      setPending({
        title: `Apply ${step?.from ?? "?"} → ${step?.to ?? "?"}`,
        scope,
        run: async () => {
          const approval = await approveScope("apply_upgrade", scope);
          const result = await api.upgradeApply(projectId, index, approval.id);
          setUpgradeRunId(result.run_id);
          toast.success(`Upgrade applied on a worktree: ${result.worktree}`);
          void queryClient.invalidateQueries({ queryKey: ["runs"] });
        },
      });
    } catch (error) {
      toast.error((error as Error).message);
    }
  };

  const requestComposer = async () => {
    if (!upgradeRunId) {
      return;
    }
    try {
      const scope = await api.composerScope(upgradeRunId);
      setUnderstood(false);
      setPending({
        title: "Run composer update on the worktree",
        scope,
        run: async () => {
          const approval = await approveScope("composer_update", scope);
          const output = await api.composerUpdate(upgradeRunId, approval.id);
          setComposerOutput(output);
          toast.success("composer update finished");
        },
      });
    } catch (error) {
      toast.error((error as Error).message);
    }
  };

  const confirmPending = async () => {
    if (!pending) {
      return;
    }
    setBusy(true);
    try {
      await pending.run();
      setPending(null);
    } catch (error) {
      toast.error((error as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <PageHeader
        title="Migration Planner"
        description="Choose a tab: plan the Laravel PHP to Rust migration, or apply stepwise Laravel PHP upgrades. Rust conversion stays blocked until the migration plan is approved."
        actions={
          tab === "rust" ? (
            <Button onClick={() => generate.mutate()} busy={generate.isPending}>
              <ListPlus className="h-4 w-4" /> {view ? "Regenerate plan" : "Generate plan"}
            </Button>
          ) : null
        }
      />

      <ErrorBox error={plan.error ?? generate.error ?? revise.error} />

      <div className="mb-4 grid gap-2 sm:grid-cols-2" role="tablist" aria-label="Planner sections">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "rust"}
          onClick={() => setTab("rust")}
          className={`rounded-lg border px-4 py-3 text-left transition ${
            tab === "rust"
              ? "border-[var(--brand)] bg-[var(--panel)]"
              : "border-[var(--edge)] bg-[var(--surface)] hover:bg-[var(--panel)]"
          }`}
        >
          <p className="text-sm font-semibold">Planner to Migration Rust</p>
          <p className="mt-1 text-xs text-[var(--muted)]">
            Weighted phases, dependencies and approval for the PHP → Rust conversion.
          </p>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "upgrade"}
          onClick={() => setTab("upgrade")}
          className={`rounded-lg border px-4 py-3 text-left transition ${
            tab === "upgrade"
              ? "border-[var(--brand)] bg-[var(--panel)]"
              : "border-[var(--edge)] bg-[var(--surface)] hover:bg-[var(--panel)]"
          }`}
        >
          <p className="text-sm font-semibold">Laravel Upgrade</p>
          <p className="mt-1 text-xs text-[var(--muted)]">
            Stepwise PHP upgrade on a git worktree: 10 → 11 → 12 → 13.
          </p>
        </button>
      </div>

      {plan.isLoading ? <Spinner label="Loading plan" /> : null}

      {tab === "rust" && !view && !plan.isLoading ? (
        <Empty
          title="No plan yet"
          hint="Run the project analysis first, then generate the migration plan."
        />
      ) : null}

      {tab === "rust" && view ? (
        <div className="space-y-4">
          <Card
            title={`Plan v${view.version.version}`}
            subtitle={`PHP → Laravel for Rust migration plan · created ${formatDate(view.version.created_at)} · ${tasks.length} tasks`}
            actions={
              view.version.approved_at ? (
                <Badge tone="ok">approved</Badge>
              ) : (
                <Button
                  size="sm"
                  busy={approve.isPending}
                  onClick={() => approve.mutate(view.version.id)}
                >
                  <CheckCheck className="h-3.5 w-3.5" /> Approve plan
                </Button>
              )
            }
          >
            <div className="space-y-2">
              <div className="flex items-center justify-between text-xs text-[var(--muted)]">
                <span>
                  {done} done · {blocked} blocked · {tasks.length - done - blocked} remaining
                </span>
                <span>{percent(done, tasks.length)}%</span>
              </div>
              <Progress value={percent(done, tasks.length)} />
            </div>

            <div className="mt-4 space-y-2">
              {view.phases.map((phase) => {
                const phaseTasks = tasks.filter((task) => task.phase_id === phase.id);
                return (
                  <details
                    key={phase.id}
                    className="rounded-lg border border-[var(--edge)] bg-[var(--bg)]"
                  >
                    <summary className="flex cursor-pointer items-center justify-between px-3 py-2 text-sm">
                      <span>
                        <span className="mono mr-2 text-[11px] text-[var(--muted)]">
                          {String(phase.idx + 1).padStart(2, "0")}
                        </span>
                        {phase.name}
                      </span>
                      <span className="flex items-center gap-2 text-[11px] text-[var(--muted)]">
                        weight {phase.weight}
                        <Badge tone={statusTone(phase.state)}>{titleCase(phase.state)}</Badge>
                      </span>
                    </summary>
                    <div className="border-t border-[var(--edge)] px-3 py-2">
                      {phaseTasks.length === 0 ? (
                        <p className="text-xs text-[var(--muted)]">No tasks.</p>
                      ) : (
                        <Table head={["Task", "Kind", "State", "Complexity", "Risk"]}>
                          {phaseTasks.map((task) => (
                            <tr key={task.id}>
                              <Td>
                                <p className="text-sm">{task.title}</p>
                                {task.source_file ? (
                                  <p className="mono text-[11px] text-[var(--muted)]">
                                    {task.source_file}
                                  </p>
                                ) : null}
                              </Td>
                              <Td className="text-xs text-[var(--muted)]">{task.kind}</Td>
                              <Td>
                                <Badge tone={statusTone(task.state)}>
                                  {titleCase(task.state)}
                                </Badge>
                              </Td>
                              <Td className="text-xs text-[var(--muted)]">
                                {task.complexity ?? "—"}
                              </Td>
                              <Td className="text-xs text-[var(--muted)]">{task.risk ?? "—"}</Td>
                            </tr>
                          ))}
                        </Table>
                      )}
                    </div>
                  </details>
                );
              })}
            </div>
          </Card>

          <Card
            title="Revise with AI"
            subtitle="The model returns a full revised plan; the studio validates it and stores a new version."
          >
            <div className="space-y-2">
              <Textarea
                rows={3}
                value={instruction}
                onChange={(event) => setInstruction(event.target.value)}
                placeholder="e.g. Split the services phase per module and move authentication before routes."
              />
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Select value={strategy} onChange={(event) => setStrategy(event.target.value)} disabled={!canUseMulti}>
                    <option value="single">1 agent</option>
                    <option value="multi">Multi-agent</option>
                  </Select>
                  <p className="text-[11px] text-[var(--muted)]">
                    Requires a provider model assigned to the planning purpose.
                  </p>
                </div>
                <Button
                  busy={revise.isPending}
                  disabled={!instruction.trim() || view.version.approved_at !== null}
                  onClick={() => revise.mutate()}
                >
                  <Send className="h-4 w-4" /> Revise plan
                </Button>
              </div>
              {view.version.approved_at ? (
                <p className="text-[11px] text-[var(--warn)]">
                  This version is approved. Generate a new plan before revising it.
                </p>
              ) : null}
            </div>
          </Card>
        </div>
      ) : null}

      {tab === "upgrade" ? (
        <div className="mt-4">
        <Card
          title="Laravel Upgrade"
          subtitle="This tab upgrades the PHP framework stepwise only: 10 → 11 → 12 → 13. It does not generate Rust; use the Planner to Migration Rust tab for that. Every step runs on a git worktree and is gated by the test suite."
          actions={
            upgradeRunId ? (
              <Button size="sm" variant="subtle" onClick={() => void requestComposer()}>
                Run composer update
              </Button>
            ) : null
          }
        >
          <p className="mb-3 text-xs text-[var(--muted)]">
            This tab only changes the PHP/Laravel version. It does not migrate the application to Rust.
          </p>
          <ErrorBox error={upgrade.error} />
          {upgrade.isLoading ? <Spinner label="Reading Composer" /> : null}

          {upgrade.data ? (
            <>
              <div className="mb-3 flex flex-wrap items-center gap-2 text-sm">
                <Badge tone="neutral">current {upgrade.data.plan.current ?? "unknown"}</Badge>
                <span className="text-[var(--muted)]">→</span>
                <Badge tone="info">target {upgrade.data.plan.target}</Badge>
                {upgrade.data.plan.blocked.map((reason) => (
                  <Badge key={reason} tone="bad">
                    <ShieldAlert className="mr-1 h-3 w-3" /> {reason}
                  </Badge>
                ))}
              </div>

              {upgrade.data.plan.steps.length === 0 ? (
                <p className="text-sm text-[var(--muted)]">
                  No upgrade is required for this project.
                </p>
              ) : (
                <ol className="space-y-2">
                  {upgrade.data.plan.steps.map((step, index) => (
                    <li
                      key={`${step.from}-${step.to}`}
                      className="rounded-lg border border-[var(--edge)] bg-[var(--bg)] p-3"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <p className="text-sm font-medium">
                          {step.from} → {step.to}
                        </p>
                        <div className="flex items-center gap-2">
                          <a
                            href={step.guide}
                            target="_blank"
                            rel="noreferrer"
                            className="text-xs text-[var(--accent)] hover:underline"
                          >
                            upgrade guide
                          </a>
                          <Button
                            size="sm"
                            variant="subtle"
                            onClick={() => void requestUpgradeStep(index)}
                          >
                            Apply step
                          </Button>
                        </div>
                      </div>
                      <ul className="mt-2 list-inside list-disc text-xs text-[var(--muted)]">
                        {step.notes.map((note) => (
                          <li key={note}>{note}</li>
                        ))}
                      </ul>
                      <p className="mono mt-1 text-[11px] text-[var(--muted)]">
                        {step.changes
                          .map((change) => `${change.package}: ${change.from ?? "unset"} → ${change.to}`)
                          .join(" · ")}
                      </p>
                    </li>
                  ))}
                </ol>
              )}

              {composerOutput ? (
                <pre className="mono mt-3 max-h-56 overflow-auto rounded-md bg-[var(--bg)] p-3 text-[11px] text-[var(--muted)]">
                  {composerOutput}
                </pre>
              ) : null}
            </>
          ) : null}
        </Card>
        </div>
      ) : null}

      <Modal
        open={pending !== null}
        title={pending?.title ?? ""}
        onClose={() => setPending(null)}
      >
        <div className="space-y-3 text-sm">
          <p className="text-xs text-[var(--muted)]">
            Approving records the exact scope below in the audit log. Nothing runs before this
            decision.
          </p>
          <pre className="mono max-h-48 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[11px]">
            {pending?.scope}
          </pre>
          <label className="flex items-start gap-2 text-xs text-[var(--muted)]">
            <input
              type="checkbox"
              checked={understood}
              onChange={(event) => setUnderstood(event.target.checked)}
              className="mt-0.5"
            />
            I reviewed the scope and authorise this action.
          </label>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPending(null)}>
              Cancel
            </Button>
            <Button disabled={!understood} busy={busy} onClick={() => void confirmPending()}>
              Approve and run
            </Button>
          </div>
        </div>
      </Modal>

      <div className="mt-4">
        <Field label="Gate">
          <p className="text-xs text-[var(--muted)]">
            The migration engine cannot start while the plan has no approval, and the Rust
            conversion step stays disabled until the PHP upgrade passes its tests.
          </p>
        </Field>
      </div>
    </>
  );
}


