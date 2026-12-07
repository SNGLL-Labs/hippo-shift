import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Save, X } from "lucide-react";
import { useEffect, useState } from "react";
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
  KeyValueList,
  Spinner,
  Table,
  Td,
  Textarea,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { api, type PluginReport } from "../lib/ipc";

export default function SettingsPage() {
  const queryClient = useQueryClient();
  const health = useQuery({ queryKey: ["health"], queryFn: api.health });
  const audit = useQuery({ queryKey: ["audit"], queryFn: () => api.auditList(60) });
  const approvals = useQuery({
    queryKey: ["approvals"],
    queryFn: () => api.approvalList(30),
    refetchInterval: 3000,
  });

  const budget = useQuery({ queryKey: ["setting", "budget_usd"], queryFn: () => api.settingsGet("budget_usd") });
  const attempts = useQuery({
    queryKey: ["setting", "max_task_attempts"],
    queryFn: () => api.settingsGet("max_task_attempts"),
  });
  const testCommand = useQuery({
    queryKey: ["setting", "test_command"],
    queryFn: () => api.settingsGet("test_command"),
  });

  const [budgetValue, setBudgetValue] = useState("5");
  const [attemptsValue, setAttemptsValue] = useState("2");
  const [testCommandValue, setTestCommandValue] = useState('["php", "artisan", "test"]');

  useEffect(() => {
    if (budget.data) setBudgetValue(budget.data);
  }, [budget.data]);
  useEffect(() => {
    if (attempts.data) setAttemptsValue(attempts.data);
  }, [attempts.data]);
  useEffect(() => {
    if (testCommand.data) setTestCommandValue(testCommand.data);
  }, [testCommand.data]);

  const save = useMutation({
    mutationFn: async () => {
      const budgetNumber = Number(budgetValue);
      if (!Number.isFinite(budgetNumber) || budgetNumber < 0) {
        throw new Error("the budget must be a non-negative number");
      }
      const attemptNumber = Number(attemptsValue);
      if (!Number.isInteger(attemptNumber) || attemptNumber < 1) {
        throw new Error("max attempts must be a positive integer");
      }
      const parsed = JSON.parse(testCommandValue) as unknown;
      if (!Array.isArray(parsed) || parsed.some((item) => typeof item !== "string")) {
        throw new Error('the test command must be a JSON array of strings, e.g. ["php", "artisan", "test"]');
      }
      await api.settingsSet("budget_usd", String(budgetNumber));
      await api.settingsSet("max_task_attempts", String(attemptNumber));
      await api.settingsSet("test_command", JSON.stringify(parsed));
    },
    onSuccess: () => {
      toast.success("Settings saved");
      void queryClient.invalidateQueries({ queryKey: ["setting"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const decide = useMutation({
    mutationFn: (input: { id: string; approved: boolean }) =>
      api.approvalDecide(input.id, input.approved),
    onSuccess: () => {
      toast.success("Approval updated");
      void queryClient.invalidateQueries({ queryKey: ["approvals"] });
      void queryClient.invalidateQueries({ queryKey: ["audit"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <>
      <PageHeader
        title="Settings"
        description="Budgets, retry limits, the upgrade test command, and the audit trail of every sensitive action."
        actions={
          <Button onClick={() => save.mutate()} busy={save.isPending}>
            <Save className="h-4 w-4" /> Save
          </Button>
        }
      />

      <div className="grid gap-4 xl:grid-cols-2">
        <Card title="Runtime">
          {health.isLoading ? <Spinner /> : null}
          <ErrorBox error={health.error} />
          {health.data ? (
            <KeyValueList
              items={[
                { label: "Version", value: health.data.version },
                {
                  label: "Database",
                  value: (
                    <span className="flex items-center gap-2">
                      <Badge tone={health.data.database_ok ? "ok" : "bad"}>
                        {health.data.database_ok ? "ok" : "unavailable"}
                      </Badge>
                      <span className="mono text-[11px]">{health.data.db_path}</span>
                    </span>
                  ),
                },
                { label: "Data directory", value: health.data.data_dir },
              ]}
            />
          ) : null}
        </Card>

        <Card title="Limits">
          <div className="space-y-3">
            <Field label="AI budget per run (USD)" hint="A run pauses when it exceeds this.">
              <Input value={budgetValue} onChange={(event) => setBudgetValue(event.target.value)} />
            </Field>
            <Field label="Task attempts" hint="A task is never retried forever.">
              <Input
                value={attemptsValue}
                onChange={(event) => setAttemptsValue(event.target.value)}
              />
            </Field>
            <Field
              label="Upgrade test command"
              hint="JSON array. The argv is executed without a shell, after approval."
            >
              <Textarea
                rows={2}
                className="mono text-xs"
                value={testCommandValue}
                onChange={(event) => setTestCommandValue(event.target.value)}
              />
            </Field>
          </div>
        </Card>
      </div>

      <div className="mt-4">
        <AppSettings />
      </div>

      <div className="mt-4">
        <PowerCard />
      </div>

      <div className="mt-4">
        <PluginsCard />
      </div>

      <div className="mt-4 grid gap-4 xl:grid-cols-2">
        <Card title="Approvals" subtitle="Every privileged action needs an approved, scope-matched row">
          {approvals.isLoading ? <Spinner /> : null}
          {approvals.data && approvals.data.length === 0 ? (
            <Empty title="No approvals" hint="Installations, upgrades and compiles appear here." />
          ) : (
            <Table head={["Kind", "State", "Created", ""]}>
              {(approvals.data ?? []).map((approval) => (
                <tr key={approval.id}>
                  <Td className="text-xs">{approval.kind}</Td>
                  <Td>
                    <Badge tone={statusTone(approval.state)}>{titleCase(approval.state)}</Badge>
                  </Td>
                  <Td className="text-[11px] text-[var(--muted)]">
                    {formatDate(approval.created_at)}
                  </Td>
                  <Td>
                    {approval.state === "pending" ? (
                      <div className="flex gap-1">
                        <Button
                          size="sm"
                          variant="subtle"
                          onClick={() => decide.mutate({ id: approval.id, approved: true })}
                        >
                          <Check className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          onClick={() => decide.mutate({ id: approval.id, approved: false })}
                        >
                          <X className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    ) : null}
                  </Td>
                </tr>
              ))}
            </Table>
          )}
        </Card>

        <Card title="Audit log" subtitle="Append-only record of actor, action, scope and result">
          {audit.isLoading ? <Spinner /> : null}
          {audit.data && audit.data.length === 0 ? (
            <Empty title="No audit entries" />
          ) : (
            <Table head={["Action", "Target", "Result", "When"]}>
              {(audit.data ?? []).map((entry) => (
                <tr key={entry.id}>
                  <Td className="mono text-[11px]">{entry.action}</Td>
                  <Td className="mono max-w-[180px] truncate text-[11px] text-[var(--muted)]">
                    {entry.target ?? "—"}
                  </Td>
                  <Td className="text-[11px]">{entry.result}</Td>
                  <Td className="text-[11px] text-[var(--muted)]">
                    {formatDate(entry.created_at)}
                  </Td>
                </tr>
              ))}
            </Table>
          )}
        </Card>
      </div>

      <div className="mt-4">
        <Card title="Security notes">
          <ul className="space-y-2 text-xs text-[var(--muted)]">
            <li>â€¢ Provider keys live in the OS keychain, never in SQLite, logs, prompts or reports.</li>
            <li>â€¢ The original project is read-only; upgrades use git worktrees and conversions write to a new directory.</li>
            <li>â€¢ Commands are executed as argv arrays without a shell, with timeouts.</li>
            <li>â€¢ Generated Rust may only use APIs allowed by the pinned target profile.</li>
            <li>â€¢ A migration is never marked complete because a process exited: artifacts are hashed and tests must pass.</li>
          </ul>
        </Card>
      </div>
    </>
  );
}

function PowerCard() {
  const queryClient = useQueryClient();
  const status = useQuery({
    queryKey: ["power-status"],
    queryFn: api.powerStatus,
    refetchInterval: 5000,
  });
  const [preventSleep, setPreventSleep] = useState(true);
  const [shutdownWhenDone, setShutdownWhenDone] = useState(false);

  useEffect(() => {
    if (!status.data) return;
    setPreventSleep(status.data.prevent_sleep);
    setShutdownWhenDone(status.data.shutdown_when_done);
  }, [status.data]);

  const save = useMutation({
    mutationFn: async () => {
      const enabling = shutdownWhenDone && !status.data?.shutdown_when_done;
      if (enabling) {
        const accepted = window.confirm(
          "The computer will shut down automatically about 60 seconds after the last running migration finishes. Continue?",
        );
        if (!accepted) throw new Error("cancelled");
      }
      await api.powerSet(preventSleep, shutdownWhenDone, shutdownWhenDone);
    },
    onSuccess: () => {
      toast.success("Power settings saved");
      void queryClient.invalidateQueries({ queryKey: ["power-status"] });
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });

  const cancel = useMutation({
    mutationFn: api.powerCancelShutdown,
    onSuccess: () => {
      toast.success("Scheduled shutdown cancelled");
      void queryClient.invalidateQueries({ queryKey: ["power-status"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <Card
      title="Power and long migrations"
      subtitle="Keep the machine awake while a migration is running and optionally shut it down when the last run finishes."
      actions={
        <Button busy={save.isPending} onClick={() => save.mutate()}>
          <Save className="h-4 w-4" /> Save power settings
        </Button>
      }
    >
      <div className="space-y-3">
        <label className="flex items-start gap-3 rounded-md border border-[var(--edge)] bg-[var(--panel)] p-3 text-sm">
          <input
            type="checkbox"
            checked={preventSleep}
            onChange={(event) => setPreventSleep(event.target.checked)}
            className="mt-0.5"
          />
          <span>
            <span className="block font-medium">Prevent sleep during an active migration</span>
            <span className="block text-xs text-[var(--muted)]">
              On Windows this uses SetThreadExecutionState while at least one run is running. The display may still turn off.
            </span>
          </span>
        </label>
        <label className="flex items-start gap-3 rounded-md border border-[var(--edge)] bg-[var(--panel)] p-3 text-sm">
          <input
            type="checkbox"
            checked={shutdownWhenDone}
            onChange={(event) => setShutdownWhenDone(event.target.checked)}
            className="mt-0.5"
          />
          <span>
            <span className="block font-medium">Shut down when the last migration finishes</span>
            <span className="block text-xs text-[var(--warn)]">
              Destructive. A 60-second shutdown is scheduled only after a migration that was running in this session reaches zero active runs. Save the machine first.
            </span>
          </span>
        </label>
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <Badge tone={status.data?.inhibiting ? "ok" : "neutral"}>
            {status.data?.inhibiting ? "sleep inhibited" : "sleep allowed"}
          </Badge>
          <Badge tone={status.data?.running ? "warn" : "neutral"}>
            {status.data?.running ?? 0} running
          </Badge>
          <Badge tone={status.data?.shutdown_pending ? "bad" : "neutral"}>
            {status.data?.shutdown_pending ? "shutdown scheduled" : "no shutdown scheduled"}
          </Badge>
          <span className="text-[var(--muted)]">{status.data?.platform}</span>
          {status.data?.shutdown_pending ? (
            <Button size="sm" variant="ghost" busy={cancel.isPending} onClick={() => cancel.mutate()}>
              Cancel shutdown
            </Button>
          ) : null}
        </div>
        <ErrorBox error={status.error} />
      </div>
    </Card>
  );
}
function PluginsCard() {
  const [root, setRoot] = useState("");
  const [report, setReport] = useState<PluginReport | null>(null);
  const scan = useMutation({
    mutationFn: () => api.pluginsScan(root.trim()),
    onSuccess: (result) => {
      setReport(result);
      toast.success(result.summary);
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const choose = async () => {
    const directory = await api.pickDirectory();
    if (directory) setRoot(directory);
  };

  return (
    <Card
      title="Plugins"
      subtitle="Manifest-only contract. Scanning validates declarations; it never loads or runs plugin code."
      actions={
        <Button busy={scan.isPending} disabled={!root.trim()} onClick={() => scan.mutate()}>
          Scan plugins
        </Button>
      }
    >
      <div className="flex flex-wrap items-end gap-2">
        <Field label="Plugin directory" hint="Each child folder may contain plugin.json.">
          <Input value={root} onChange={(event) => setRoot(event.target.value)} placeholder="C:\\work\\plugins" />
        </Field>
        <Button variant="ghost" onClick={() => void choose()}>
          Choose
        </Button>
      </div>
      <ErrorBox error={scan.error} />
      {report ? (
        <div className="mt-3 space-y-3">
          <div className="flex flex-wrap gap-2">
            <Badge tone={report.plugins.every((item) => item.valid) && report.errors.length === 0 ? "ok" : "warn"}>
              {report.summary}
            </Badge>
            {report.errors.map((error) => (
              <Badge key={error} tone="bad">{error}</Badge>
            ))}
          </div>
          {report.plugins.length === 0 ? (
            <Empty title="No plugin manifests" hint="Add a child folder with plugin.json." />
          ) : (
            <Table head={["Id", "Name", "Version", "Kind", "Permissions", "State"]}>
              {report.plugins.map((entry) => (
                <tr key={entry.path}>
                  <Td className="mono text-xs">{entry.manifest.id}</Td>
                  <Td className="text-xs">{entry.manifest.name}</Td>
                  <Td className="mono text-xs">{entry.manifest.version}</Td>
                  <Td className="text-xs">{entry.manifest.kind}</Td>
                  <Td className="mono text-[11px]">
                    {entry.manifest.permissions.join(", ") || "none"}
                  </Td>
                  <Td>
                    <Badge tone={entry.valid ? "ok" : "bad"}>
                      {entry.valid ? "valid" : entry.errors.join("; ")}
                    </Badge>
                  </Td>
                </tr>
              ))}
            </Table>
          )}
        </div>
      ) : null}
    </Card>
  );
}
function AppSettings() {
  const queryClient = useQueryClient();
  const updates = useQuery({ queryKey: ["updates", "settings"], queryFn: api.updatesSettings });
  const clientId = useQuery({ queryKey: ["setting", "github.client_id"], queryFn: () => api.settingsGet("github.client_id") });
  const owner = useQuery({ queryKey: ["setting", "github.owner"], queryFn: () => api.settingsGet("github.owner") });
  const repository = useQuery({ queryKey: ["setting", "github.repository"], queryFn: () => api.settingsGet("github.repository") });
  const privateRepos = useQuery({ queryKey: ["setting", "github.private_repos"], queryFn: () => api.settingsGet("github.private_repos") });
  const storageBase = useQuery({ queryKey: ["setting", "storage.base_dir"], queryFn: () => api.settingsGet("storage.base_dir") });
  const autoDownload = useQuery({ queryKey: ["setting", "updates.auto_download"], queryFn: () => api.settingsGet("updates.auto_download") });

  const [state, setState] = useState({
    autoCheck: true,
    allowPrerelease: false,
    autoDownload: false,
    clientId: "",
    owner: "",
    repository: "",
    privateRepos: false,
    storageBase: "",
  });

  useEffect(() => {
    setState((current) => ({
      ...current,
      autoCheck: updates.data?.auto_check ?? current.autoCheck,
      allowPrerelease: updates.data?.allow_prerelease ?? current.allowPrerelease,
      autoDownload: autoDownload.data === "true",
      clientId: clientId.data ?? "",
      owner: owner.data ?? "",
      repository: repository.data ?? "",
      privateRepos: privateRepos.data === "true",
      storageBase: storageBase.data ?? "",
    }));
  }, [updates.data, autoDownload.data, clientId.data, owner.data, repository.data, privateRepos.data, storageBase.data]);

  const save = useMutation({
    mutationFn: async () => {
      await api.settingsSet("updates.auto_check", state.autoCheck ? "true" : "false");
      await api.settingsSet("updates.allow_prerelease", state.allowPrerelease ? "true" : "false");
      await api.settingsSet("updates.auto_download", state.autoDownload ? "true" : "false");
      await api.settingsSet("github.client_id", state.clientId.trim());
      await api.settingsSet("github.owner", state.owner.trim());
      await api.settingsSet("github.repository", state.repository.trim());
      await api.settingsSet("github.private_repos", state.privateRepos ? "true" : "false");
      await api.settingsSet("storage.base_dir", state.storageBase.trim());
    },
    onSuccess: () => {
      toast.success("Application settings saved");
      void queryClient.invalidateQueries({ queryKey: ["updates", "settings"] });
      void queryClient.invalidateQueries({ queryKey: ["setting"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const checkNow = useMutation({
    mutationFn: api.updatesCheck,
    onSuccess: (data) => {
      toast.info(
        data.available
          ? `Version ${data.latest} is available`
          : data.message ?? data.reason,
      );
      void queryClient.invalidateQueries({ queryKey: ["updates"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <div className="grid gap-4 xl:grid-cols-2">
      <Card title="Application Updates">
        <div className="space-y-3 text-sm">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={state.autoCheck}
              onChange={(event) => setState({ ...state, autoCheck: event.target.checked })}
            />
            Automatically check for updates
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={state.autoDownload}
              onChange={(event) => setState({ ...state, autoDownload: event.target.checked })}
            />
            Automatically download updates
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={!state.allowPrerelease}
              onChange={(event) => setState({ ...state, allowPrerelease: !event.target.checked })}
            />
            Stable releases only
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={state.allowPrerelease}
              onChange={(event) => setState({ ...state, allowPrerelease: event.target.checked })}
            />
            Include prereleases
          </label>
          <p className="text-xs text-[var(--muted)]">
            Installed {updates.data?.installed ?? "—"} · last check{" "}
            {formatDate(updates.data?.last_check_at ?? null)}
          </p>
          <div className="flex gap-2">
            <Button variant="ghost" onClick={() => checkNow.mutate()} busy={checkNow.isPending}>
              Check now
            </Button>
            <Button onClick={() => save.mutate()} busy={save.isPending}>
              <Save className="h-4 w-4" /> Save
            </Button>
          </div>
        </div>
      </Card>

      <Card title="GitHub & Git configuration">
        <div className="space-y-3">
          <Field label="OAuth Client ID" hint="Used by the device flow. No client secret is stored.">
            <Input value={state.clientId} onChange={(event) => setState({ ...state, clientId: event.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Release owner">
              <Input value={state.owner} onChange={(event) => setState({ ...state, owner: event.target.value })} />
            </Field>
            <Field label="Release repository">
              <Input value={state.repository} onChange={(event) => setState({ ...state, repository: event.target.value })} />
            </Field>
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={state.privateRepos}
              onChange={(event) => setState({ ...state, privateRepos: event.target.checked })}
            />
            Allow private repositories (adds the <span className="mono">repo</span> OAuth scope)
          </label>
          <Field label="Project storage base directory" hint="Optional default root for new projects; every project keeps its own locations.">
            <Input value={state.storageBase} onChange={(event) => setState({ ...state, storageBase: event.target.value })} />
          </Field>
          <Button onClick={() => save.mutate()} busy={save.isPending}>
            <Save className="h-4 w-4" /> Save
          </Button>
        </div>
      </Card>

      <Card title="Security">
        <ul className="space-y-2 text-xs text-[var(--muted)]">
          <li>GitHub and provider tokens are stored only in the OS keychain (service <span className="mono">hipposhift</span>).</li>
          <li>Update packages must carry a valid Tauri signature before installation; failures keep the current build.</li>
          <li>Push, pull, merge, discard, branch deletion and file deletion require an approved scope.</li>
          <li>Git runs with argv-only commands; repository tokens never appear in arguments or URLs.</li>
          <li>Release notes are Markdown sanitized with rehype-sanitize; no HTML or scripts are executed.</li>
        </ul>
      </Card>
    </div>
  );
}


