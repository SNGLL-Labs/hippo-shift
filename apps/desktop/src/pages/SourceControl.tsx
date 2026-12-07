import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Bot, Check, CloudDownload, CloudUpload, FileDiff, RefreshCw, Trash2, Undo2, X } from "lucide-react";
import { useState } from "react";

import { PageHeader } from "../components/layout";
import { Badge, Button, Card, Empty, ErrorBox, Spinner, Textarea } from "../components/ui";
import { formatDate, titleCase } from "../lib/format";
import { api, approveAction } from "../lib/ipc";
import { useAppStore } from "../stores/app";

export default function SourceControlPage() {
  const projectId = useAppStore((state) => state.selectedProjectId);
  const queryClient = useQueryClient();
  const [selected, setSelected] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [aiResult, setAiResult] = useState<string | null>(null);

  const status = useQuery({
    queryKey: ["git", "status", projectId],
    queryFn: () => api.gitStatus(projectId!),
    enabled: Boolean(projectId),
    refetchInterval: 15_000,
  });
  const log = useQuery({
    queryKey: ["git", "log", projectId],
    queryFn: () => api.gitLog(projectId!, 20),
    enabled: Boolean(projectId),
  });
  const diff = useQuery({
    queryKey: ["git", "diff", projectId, selected],
    queryFn: () => api.gitDiff(projectId!, selected, false),
    enabled: Boolean(projectId && selected),
  });

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ["git"] });
  };

  const stage = useMutation({
    mutationFn: (paths: string[]) => api.gitStage(projectId!, paths),
    onSuccess: refresh,
    onError: (error: Error) => toast.error(error.message),
  });
  const unstage = useMutation({
    mutationFn: (paths: string[]) => api.gitUnstage(projectId!, paths),
    onSuccess: refresh,
    onError: (error: Error) => toast.error(error.message),
  });
  const commit = useMutation({
    mutationFn: async () => {
      if (!message.trim()) throw new Error("write a commit message");
      return api.gitCommit(projectId!, message.trim());
    },
    onSuccess: (hash) => {
      if (hash) {
        toast.success(`Committed ${hash.slice(0, 8)}`);
        setMessage("");
        refresh();
      } else {
        toast.info("There are no changes to commit");
      }
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const discard = useMutation({
    mutationFn: async (paths: string[]) => {
      if (!window.confirm(`Discard changes in ${paths.length} file(s)? This cannot be undone.`)) {
        throw new Error("cancelled");
      }
      const approval = await approveAction("git_discard", {
        kind: "git_discard",
        project_id: projectId,
        paths,
        include_untracked: false,
      });
      return api.gitDiscard(projectId!, paths, false, approval.id);
    },
    onSuccess: refresh,
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });
  const fetch = useMutation({
    mutationFn: () => api.gitFetch(projectId!),
    onSuccess: () => {
      toast.success("Fetched");
      refresh();
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const pull = useMutation({
    mutationFn: async () => {
      if (!window.confirm("Pull remote changes with --ff-only?")) throw new Error("cancelled");
      const approval = await approveAction("git_pull", {
        kind: "git_pull",
        project_id: projectId,
        remote: null,
        branch: null,
      });
      return api.gitPull(projectId!, null, null, approval.id);
    },
    onSuccess: () => {
      toast.success("Pulled");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });
  const push = useMutation({
    mutationFn: async () => {
      if (!window.confirm("Push commits to the remote?")) throw new Error("cancelled");
      const approval = await approveAction("git_push", {
        kind: "git_push",
        project_id: projectId,
        remote: null,
        branch: null,
        set_upstream: false,
      });
      return api.gitPush(projectId!, null, null, approval.id);
    },
    onSuccess: () => {
      toast.success("Pushed");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });
  const ai = useMutation({
    mutationFn: () => api.gitAiCommitMessage(projectId!),
    onSuccess: (text) => {
      setMessage(text);
      setAiResult(text);
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const aiExplain = useMutation({
    mutationFn: () => api.gitAiExplainDiff(projectId!),
    onSuccess: setAiResult,
    onError: (error: Error) => toast.error(error.message),
  });
  const aiReview = useMutation({
    mutationFn: () => api.gitAiReviewStaged(projectId!),
    onSuccess: setAiResult,
    onError: (error: Error) => toast.error(error.message),
  });

  if (!projectId) {
    return (
      <>
        <PageHeader title="Source Control" description="Stage, commit and synchronize a project." />
        <Empty title="Select a project first" hint="Open a project from Project Library." />
      </>
    );
  }

  const files = status.data?.files ?? [];
  const selectedFile = files.find((file) => file.path === selected);
  const groups = ["modified", "added", "deleted", "renamed", "untracked", "conflict", "other"];

  return (
    <>
      <PageHeader
        title="Source Control"
        description="Review every change before it leaves your machine. Destructive actions ask for confirmation."
        actions={
          <div className="flex gap-2">
            <Button variant="ghost" onClick={() => fetch.mutate()} busy={fetch.isPending}>
              <RefreshCw className="h-4 w-4" /> Fetch
            </Button>
            <Button variant="ghost" onClick={() => pull.mutate()} busy={pull.isPending}>
              <CloudDownload className="h-4 w-4" /> Pull
            </Button>
            <Button variant="ghost" onClick={() => push.mutate()} busy={push.isPending}>
              <CloudUpload className="h-4 w-4" /> Push
            </Button>
          </div>
        }
      />

      <div className="grid gap-4 xl:grid-cols-[360px_1fr]">
        <div className="space-y-4">
          <Card
            title="Changes"
            actions={
              <div className="flex gap-1">
                <Button size="sm" variant="ghost" onClick={() => stage.mutate(files.map((file) => file.path))}>
                  Stage all
                </Button>
                <Button size="sm" variant="ghost" onClick={() => unstage.mutate(files.map((file) => file.path))}>
                  Unstage all
                </Button>
              </div>
            }
          >
            <ErrorBox error={status.error} />
            {status.isLoading ? <Spinner /> : null}
            {status.data ? (
              <>
              <div className="mb-3 flex flex-wrap items-center gap-2 text-xs text-[var(--muted)]">
                <Badge tone="info">{status.data.branch ?? "detached"}</Badge>
                {status.data.upstream ? <span className="mono">{status.data.upstream}</span> : null}
                {status.data.ahead ? <Badge tone="warn">↑ {status.data.ahead}</Badge> : null}
                {status.data.behind ? <Badge tone="warn">↓ {status.data.behind}</Badge> : null}
                {status.data.conflicts ? <Badge tone="bad">conflicts</Badge> : null}
                {status.data.clean ? <Badge tone="ok">clean</Badge> : null}
              </div>
              {status.data.repo_root ? (
                <p className="mb-3 text-[11px] text-[var(--muted)]">
                  Repository root: <span className="mono">{status.data.repo_root}</span>
                  <span className="block">
                    Commands and confirms apply to this repository, even if the project is a
                    subdirectory.
                  </span>
                </p>
              ) : null}
              </>
            ) : null}

            {files.length === 0 ? <Empty title="Working tree clean" /> : null}
            {groups.map((group) => {
              const rows = files.filter((file) => file.kind === group);
              if (!rows.length) return null;
              return (
                <div key={group} className="mb-3">
                  <p className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
                    {titleCase(group)} · {rows.length}
                  </p>
                  {rows.map((file) => (
                    <div
                      key={`${file.path}-${file.kind}`}
                      className="flex items-center gap-1 rounded px-1 py-1 text-sm hover:bg-[var(--panel)]/60"
                    >
                      <button
                        className="min-w-0 flex-1 truncate text-left"
                        onClick={() => setSelected(file.path)}
                        title={file.path}
                      >
                        <span className="mono text-xs">{file.path}</span>
                      </button>
                      {file.staged ? (
                        <button title="Unstage" onClick={() => unstage.mutate([file.path])} className="p-1 text-[var(--muted)] hover:text-[var(--ink)]">
                          <X className="h-3.5 w-3.5" />
                        </button>
                      ) : (
                        <button title="Stage" onClick={() => stage.mutate([file.path])} className="p-1 text-[var(--muted)] hover:text-[var(--ink)]">
                          <Check className="h-3.5 w-3.5" />
                        </button>
                      )}
                      <button
                        title="Discard"
                        onClick={() => discard.mutate([file.path])}
                        className="p-1 text-[var(--muted)] hover:text-[var(--bad)]"
                      >
                        <Undo2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              );
            })}
          </Card>

          <Card title="Commit">
            <div className="space-y-2">
              <Textarea
                rows={4}
                value={message}
                onChange={(event) => setMessage(event.target.value)}
                placeholder="feat(scope): describe the change"
              />
              <div className="flex flex-wrap gap-2">
                <Button onClick={() => commit.mutate()} busy={commit.isPending} disabled={!message.trim()}>
                  Commit
                </Button>
                <Button variant="ghost" onClick={() => ai.mutate()} busy={ai.isPending}>
                  <Bot className="h-4 w-4" /> AI message
                </Button>
                <Button variant="ghost" onClick={() => aiReview.mutate()} busy={aiReview.isPending}>
                  Review staged
                </Button>
              </div>
            </div>
          </Card>

          <Card title="Recent commits">
            {log.data?.length ? (
              <ul className="space-y-2 text-xs">
                {log.data.map((item) => (
                  <li key={item.hash} className="border-b border-[var(--edge)]/60 pb-2">
                    <p className="font-medium">{item.message}</p>
                    <p className="text-[var(--muted)]">
                      <span className="mono">{item.hash.slice(0, 8)}</span> · {item.author} · {formatDate(item.date)}
                    </p>
                  </li>
                ))}
              </ul>
            ) : (
              <Empty title="No commits" />
            )}
          </Card>
        </div>

        <div className="space-y-4">
          <Card
            title={selectedFile ? `Diff · ${selectedFile.path}` : "Diff"}
            actions={
              <div className="flex gap-1">
                <Button variant="ghost" size="sm" onClick={() => aiExplain.mutate()} busy={aiExplain.isPending} disabled={!selected}>
                  <FileDiff className="h-3.5 w-3.5" /> Explain
                </Button>
                {selected ? (
                  <Button variant="ghost" size="sm" onClick={() => discard.mutate([selected])}>
                    <Trash2 className="h-3.5 w-3.5" /> Discard
                  </Button>
                ) : null}
              </div>
            }
          >
            {selected ? (
              diff.isLoading ? (
                <Spinner />
              ) : diff.data ? (
                <pre className="mono max-h-[420px] overflow-auto whitespace-pre-wrap rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[12px]">
                  {diff.data || "No diff for this file (it may be untracked)."}
                </pre>
              ) : (
                <Empty title="No diff" hint="The file may be untracked or unchanged." />
              )
            ) : (
              <Empty title="Select a file" hint="Pick a changed file to see its diff." />
            )}
          </Card>

          {aiResult ? (
            <Card title="AI assistant">
              <pre className="mono max-h-80 overflow-auto whitespace-pre-wrap text-xs text-[var(--muted)]">
                {aiResult}
              </pre>
            </Card>
          ) : null}
        </div>
      </div>
    </>
  );
}
