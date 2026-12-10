import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Copy, Download, GitFork, RefreshCw, Unplug } from "lucide-react";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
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
  Modal,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate } from "../lib/format";
import { api, type GithubConnectView, type GithubRepository } from "../lib/ipc";

export default function GithubPage() {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const account = useQuery({ queryKey: ["github", "account"], queryFn: api.githubAccount });
  const repos = useQuery({ queryKey: ["github", "repos"], queryFn: api.githubRepositories });
  const clientId = useQuery({ queryKey: ["setting", "github.client_id"], queryFn: () => api.settingsGet("github.client_id") });
  const owner = useQuery({ queryKey: ["setting", "github.owner"], queryFn: () => api.settingsGet("github.owner") });
  const repository = useQuery({ queryKey: ["setting", "github.repository"], queryFn: () => api.settingsGet("github.repository") });
  const privateRepos = useQuery({ queryKey: ["setting", "github.private_repos"], queryFn: () => api.settingsGet("github.private_repos") });

  const [device, setDevice] = useState<GithubConnectView | null>(null);
  const [deviceStatus, setDeviceStatus] = useState("pending");
  const [pollTick, setPollTick] = useState(0);
  const [clone, setClone] = useState<GithubRepository | null>(null);
  const [cloneBranch, setCloneBranch] = useState("");
  const [cloneDestination, setCloneDestination] = useState("");
  const [cloneLog, setCloneLog] = useState<string[]>([]);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    void listen<{ line: string; stderr: boolean }>("github://clone-progress", (event) => {
      setCloneLog((lines) => [...lines.slice(-80), event.payload.line]);
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, []);

  const start = useMutation({
    mutationFn: api.githubConnectStart,
    onSuccess: (view) => {
      setDevice(view);
      setDeviceStatus("pending");
      void openUrl(view.verification_uri);
    },
    onError: (error: Error) => toast.error(error.message),
  });

  useEffect(() => {
    if (!device || deviceStatus === "connected" || deviceStatus === "failed") return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const poll = await api.githubConnectPoll(device.device_code);
        if (cancelled) return;
        setDeviceStatus(poll.status);
        if (poll.status === "connected") {
          toast.success("GitHub connected");
          setDevice(null);
          void queryClient.invalidateQueries({ queryKey: ["github"] });
        } else if (poll.status === "failed") {
          toast.error(poll.message ?? "GitHub authorization failed");
        } else {
          setPollTick((tick) => tick + 1);
        }
      } catch (error) {
        if (!cancelled) toast.error((error as Error).message);
      }
    }, Math.max(device.interval, 5) * 1000);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [device, deviceStatus, pollTick, queryClient]);

  const disconnect = useMutation({
    mutationFn: api.githubDisconnect,
    onSuccess: () => {
      toast.success("GitHub disconnected");
      void queryClient.invalidateQueries({ queryKey: ["github"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const sync = useMutation({
    mutationFn: api.githubRepositoriesSync,
    onSuccess: (rows) => {
      toast.success(`${rows.length} repositories synced`);
      void queryClient.invalidateQueries({ queryKey: ["github", "repos"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const cloneRepo = useMutation({
    mutationFn: async () => {
      if (!clone || !cloneDestination) throw new Error("choose a repository and destination");
      return api.githubClone(clone.full_name, cloneDestination, cloneBranch || clone.default_branch);
    },
    onSuccess: (project) => {
      toast.success(`${project.name} cloned and registered`);
      setClone(null);
      setCloneLog([]);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <>
      <PageHeader
        title="GitHub"
        description="Connect with the official device flow. Tokens live in the OS keychain, never in SQLite."
        actions={
          account.data ? (
            <Button variant="ghost" onClick={() => disconnect.mutate()} busy={disconnect.isPending}>
              <Unplug className="h-4 w-4" /> Disconnect
            </Button>
          ) : (
            <Button onClick={() => start.mutate()} busy={start.isPending}>
              <GitFork className="h-4 w-4" /> Connect GitHub
            </Button>
          )
        }
      />

      <div className="grid gap-4 xl:grid-cols-[1fr_1.40fr]">
        <div className="space-y-4">
          <Card title="Account">
            <ErrorBox error={account.error} />
            {account.isLoading ? <Spinner /> : null}
            {account.data ? (
              <div className="space-y-3">
                <div className="flex items-center gap-3">
                  {account.data.avatar_url ? (
                    <img src={account.data.avatar_url} alt="" className="h-10 w-10 rounded-full" />
                  ) : null}
                  <div>
                    <p className="font-medium">{account.data.login}</p>
                    <p className="text-[11px] text-[var(--muted)]">connected {formatDate(account.data.connected_at)}</p>
                  </div>
                </div>
                <KeyValueList
                  items={[
                    { label: "Scopes", value: <span className="text-xs">{account.data.scopes ?? "unknown"}</span> },
                    {
                      label: "Private repos",
                      value: privateRepos.data === "true" ? "enabled" : "disabled",
                    },
                  ]}
                />
              </div>
            ) : (
              <Empty title="No GitHub account connected" hint="Start the device flow and approve the code on github.com." />
            )}
          </Card>

          <Card
            title="Configuration"
            subtitle="GitHub and release settings live in Settings so there is a single source of truth."
          >
            <KeyValueList
              items={[
                {
                  label: "OAuth Client ID",
                  value: clientId.data ? "configured" : "not configured",
                },
                {
                  label: "Release source",
                  value:
                    owner.data && repository.data
                      ? `${owner.data}/${repository.data}`
                      : "not configured",
                },
                {
                  label: "Private repositories",
                  value: privateRepos.data === "true" ? "enabled" : "disabled",
                },
              ]}
            />
            <div className="mt-3">
              <Button variant="ghost" onClick={() => navigate("/settings")}>
                Open Settings
              </Button>
            </div>
          </Card>
        </div>

        <Card
          title="Repositories"
          actions={
            <Button
              variant="ghost"
              size="sm"
              onClick={() => sync.mutate()}
              busy={sync.isPending}
              disabled={!account.data}
            >
              <RefreshCw className="h-3.5 w-3.5" /> Sync
            </Button>
          }
        >
          <ErrorBox error={repos.error ?? sync.error} />
          {repos.isLoading ? <Spinner /> : null}
          {repos.data?.length ? (
            <Table head={["Repository", "Branch", "Visibility", ""]} empty={false}>
              {repos.data.map((repo) => (
                <tr key={repo.id}>
                  <Td>
                    <p className="font-medium">{repo.full_name}</p>
                    <p className="text-[11px] text-[var(--muted)]">{repo.description ?? "no description"}</p>
                  </Td>
                  <Td className="text-xs">{repo.default_branch ?? "—"}</Td>
                  <Td>
                    <Badge tone={repo.private ? "warn" : "ok"}>{repo.private ? "private" : "public"}</Badge>
                  </Td>
                  <Td>
                    <Button
                      size="sm"
                      variant="subtle"
                      onClick={() => {
                        setClone(repo);
                        setCloneBranch(repo.default_branch ?? "");
                        setCloneDestination("");
                        setCloneLog([]);
                      }}
                    >
                      <Download className="h-3.5 w-3.5" /> Clone
                    </Button>
                  </Td>
                </tr>
              ))}
            </Table>
          ) : (
            <Empty
              title="No repositories cached"
              hint={account.data ? "Sync repositories from GitHub." : "Connect an account first."}
            />
          )}
        </Card>
      </div>

      <Modal open={device !== null} title="Connect GitHub" onClose={() => setDevice(null)}>
        {device ? (
          <div className="space-y-3">
            <p className="text-sm text-[var(--muted)]">
              Open <span className="mono">{device.verification_uri}</span> and enter this code:
            </p>
            <div className="flex items-center gap-2">
              <code className="mono rounded-md bg-[var(--panel)] px-4 py-2 text-xl font-semibold tracking-widest">
                {device.user_code}
              </code>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  void navigator.clipboard.writeText(device.user_code);
                  toast.success("Code copied");
                }}
              >
                <Copy className="h-3.5 w-3.5" /> Copy
              </Button>
            </div>
            <p className="text-xs text-[var(--muted)]">Requested scopes: {device.scopes}</p>
            <Badge tone={deviceStatus === "failed" ? "bad" : "info"}>{deviceStatus.replaceAll("_", " ")}</Badge>
            <Button variant="ghost" onClick={() => void openUrl(device.verification_uri)}>
              <GitFork className="h-4 w-4" /> Open GitHub
            </Button>
          </div>
        ) : null}
      </Modal>

      <Modal open={clone !== null} title={clone ? `Clone ${clone.full_name}` : "Clone repository"} onClose={() => setClone(null)}>
        {clone ? (
          <div className="space-y-3">
            <Field label="Branch">
              <Input value={cloneBranch} onChange={(event) => setCloneBranch(event.target.value)} placeholder={clone.default_branch ?? "main"} />
            </Field>
            <Field label="Destination folder">
              <div className="flex gap-2">
                <Input value={cloneDestination} onChange={(event) => setCloneDestination(event.target.value)} placeholder="absolute path" />
                <Button
                  variant="ghost"
                  onClick={async () => {
                    const picked = await api.pickDirectory();
                    if (picked) setCloneDestination(picked);
                  }}
                >
                  Browse
                </Button>
              </div>
            </Field>
            {cloneLog.length ? (
              <pre className="mono max-h-40 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-2 text-[11px]">
                {cloneLog.join("\n")}
              </pre>
            ) : null}
            <Button onClick={() => cloneRepo.mutate()} busy={cloneRepo.isPending} disabled={!cloneDestination}>
              <Download className="h-4 w-4" /> Clone and register
            </Button>
          </div>
        ) : null}
      </Modal>
    </>
  );
}
