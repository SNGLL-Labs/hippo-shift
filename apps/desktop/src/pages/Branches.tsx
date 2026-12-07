import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { GitBranch, Plus, RefreshCw, Trash2, Upload } from "lucide-react";
import { useState } from "react";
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
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { api, approveAction } from "../lib/ipc";
import { useAppStore } from "../stores/app";

export default function BranchesPage() {
  const projectId = useAppStore((state) => state.selectedProjectId);
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [rename, setRename] = useState<string | null>(null);
  const [renameTo, setRenameTo] = useState("");

  const branches = useQuery({
    queryKey: ["git", "branches", projectId],
    queryFn: () => api.gitBranches(projectId!),
    enabled: Boolean(projectId),
  });
  const status = useQuery({
    queryKey: ["git", "status", projectId],
    queryFn: () => api.gitStatus(projectId!),
    enabled: Boolean(projectId),
  });

  const refresh = () => void queryClient.invalidateQueries({ queryKey: ["git"] });
  const fail = (error: Error) => toast.error(error.message);

  const create = useMutation({
    mutationFn: async () => {
      if (!name.trim()) throw new Error("write a branch name");
      return api.gitCreateBranch(projectId!, name.trim());
    },
    onSuccess: () => {
      toast.success("Branch created");
      setName("");
      refresh();
    },
    onError: fail,
  });
  const switchTo = useMutation({
    mutationFn: async (branch: string) => {
      const dirty = status.data && !status.data.clean;
      const stash = dirty
        ? window.confirm("The working tree has changes. Stash them and switch?")
        : false;
      if (dirty && !stash) throw new Error("cancelled");
      return api.gitSwitch(projectId!, branch, stash);
    },
    onSuccess: () => {
      toast.success("Branch switched");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") fail(error);
    },
  });
  const renameBranch = useMutation({
    mutationFn: async () => {
      if (!rename || !renameTo.trim()) throw new Error("write the new branch name");
      return api.gitRenameBranch(projectId!, rename, renameTo.trim());
    },
    onSuccess: () => {
      toast.success("Branch renamed");
      setRename(null);
      setRenameTo("");
      refresh();
    },
    onError: fail,
  });
  const remove = useMutation({
    mutationFn: async (branch: string) => {
      if (!window.confirm(`Delete branch ${branch}?`)) throw new Error("cancelled");
      const approval = await approveAction("git_delete_branch", {
        kind: "git_delete_branch",
        project_id: projectId,
        branch,
        force: false,
      });
      return api.gitDeleteBranch(projectId!, branch, false, approval.id);
    },
    onSuccess: () => {
      toast.success("Branch deleted");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") fail(error);
    },
  });
  const publish = useMutation({
    mutationFn: async (branch: string) => {
      if (!window.confirm(`Publish ${branch} to origin?`)) throw new Error("cancelled");
      const approval = await approveAction("git_push", {
        kind: "git_push",
        project_id: projectId,
        remote: "origin",
        branch,
        set_upstream: true,
      });
      return api.gitPublishBranch(projectId!, branch, "origin", approval.id);
    },
    onSuccess: () => {
      toast.success("Branch published");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") fail(error);
    },
  });
  const merge = useMutation({
    mutationFn: async (branch: string) => {
      if (!window.confirm(`Merge ${branch} into the current branch?`)) throw new Error("cancelled");
      const approval = await approveAction("git_merge", {
        kind: "git_merge",
        project_id: projectId,
        branch,
        no_ff: true,
      });
      return api.gitMerge(projectId!, branch, true, approval.id);
    },
    onSuccess: () => {
      toast.success("Merged");
      refresh();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") fail(error);
    },
  });

  if (!projectId) {
    return (
      <>
        <PageHeader title="Branches" description="Create, switch and publish branches." />
        <Empty title="Select a project first" />
      </>
    );
  }

  const local = branches.data?.filter((branch) => !branch.is_remote) ?? [];
  const remote = branches.data?.filter((branch) => branch.is_remote) ?? [];

  return (
    <>
      <PageHeader
        title="Branches"
        description="Branch operations check for uncommitted work; nothing is discarded silently."
        actions={
          <Button variant="ghost" onClick={() => branches.refetch()} busy={branches.isFetching}>
            <RefreshCw className="h-4 w-4" /> Refresh
          </Button>
        }
      />

      <div className="grid gap-4 xl:grid-cols-[1fr_1.5fr]">
        <Card title="Current state">
          <ErrorBox error={status.error} />
          {status.data ? (
            <div className="space-y-2 text-sm">
              <p className="flex items-center gap-2">
                <GitBranch className="h-4 w-4 text-[var(--accent)]" />
                <span className="mono">{status.data.branch ?? "detached"}</span>
              </p>
              <p className="text-xs text-[var(--muted)]">
                {status.data.upstream ?? "no upstream"} · ↑{status.data.ahead} ↓{status.data.behind} ·{" "}
                {status.data.clean ? "clean" : "changes pending"}
              </p>
            </div>
          ) : (
            <Spinner />
          )}
          <div className="mt-4 space-y-2">
            <Field label="New branch">
              <Input value={name} onChange={(event) => setName(event.target.value)} placeholder="feature/auth" />
            </Field>
            <Button onClick={() => create.mutate()} busy={create.isPending}>
              <Plus className="h-4 w-4" /> Create and switch
            </Button>
          </div>
        </Card>

        <Card title="Local branches">
          <ErrorBox error={branches.error} />
          {branches.isLoading ? <Spinner /> : null}
          {local.length ? (
            <Table head={["Branch", "Upstream", "Commit", ""]} empty={false}>
              {local.map((branch) => (
                <tr key={branch.name}>
                  <Td>
                    <span className="flex items-center gap-2">
                      <span className="mono text-xs">{branch.name}</span>
                      {branch.is_current ? <Badge tone="ok">current</Badge> : null}
                    </span>
                  </Td>
                  <Td className="mono text-xs">{branch.upstream ?? "—"}</Td>
                  <Td className="mono text-xs">{branch.last_commit?.slice(0, 8) ?? "—"}</Td>
                  <Td>
                    <div className="flex flex-wrap gap-1">
                      {!branch.is_current ? (
                        <Button size="sm" variant="ghost" onClick={() => switchTo.mutate(branch.name)}>
                          Switch
                        </Button>
                      ) : null}
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => {
                          setRename(branch.name);
                          setRenameTo(branch.name);
                        }}
                      >
                        Rename
                      </Button>
                      {!branch.upstream ? (
                        <Button size="sm" variant="ghost" onClick={() => publish.mutate(branch.name)}>
                          <Upload className="h-3.5 w-3.5" /> Publish
                        </Button>
                      ) : null}
                      {!branch.is_current ? (
                        <Button size="sm" variant="ghost" onClick={() => merge.mutate(branch.name)}>
                          Merge
                        </Button>
                      ) : null}
                      {!branch.is_current ? (
                        <Button size="sm" variant="ghost" onClick={() => remove.mutate(branch.name)}>
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      ) : null}
                    </div>
                  </Td>
                </tr>
              ))}
            </Table>
          ) : (
            <Empty title="No local branches" />
          )}
        </Card>
      </div>

      <Card title="Remote branches">
        {remote.length ? (
          <Table head={["Branch", "Commit"]} empty={false}>
            {remote.map((branch) => (
              <tr key={branch.name}>
                <Td className="mono text-xs">{branch.name}</Td>
                <Td className="mono text-xs">{branch.last_commit?.slice(0, 8) ?? "—"}</Td>
              </tr>
            ))}
          </Table>
        ) : (
          <Empty title="No remote branches cached" hint="Refresh after fetching." />
        )}
      </Card>

      <Modal open={rename !== null} title={`Rename ${rename ?? ""}`} onClose={() => setRename(null)}>
        <div className="space-y-3">
          <Field label="New name">
            <Input value={renameTo} onChange={(event) => setRenameTo(event.target.value)} />
          </Field>
          <Button onClick={() => renameBranch.mutate()} busy={renameBranch.isPending}>
            Rename
          </Button>
        </div>
      </Modal>
    </>
  );
}
