import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { GitPullRequest, Plus, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";

import { Markdown } from "../components/markdown";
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
  Textarea,
} from "../components/ui";
import { api, approveAction, type GithubPullRequest } from "../lib/ipc";
import { useAppStore } from "../stores/app";

export default function PullRequestsPage() {
  const projectId = useAppStore((state) => state.selectedProjectId);
  const queryClient = useQueryClient();
  const owner = useQuery({ queryKey: ["setting", "github.owner"], queryFn: () => api.settingsGet("github.owner") });
  const repository = useQuery({ queryKey: ["setting", "github.repository"], queryFn: () => api.settingsGet("github.repository") });
  const [repo, setRepo] = useState("");
  const [selected, setSelected] = useState<GithubPullRequest | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [form, setForm] = useState({ title: "", head: "", base: "main", body: "", draft: false });

  const current = useQuery({
    queryKey: ["git", "status", projectId],
    queryFn: () => api.gitStatus(projectId!),
    enabled: Boolean(projectId),
  });

  useEffect(() => {
    if (owner.data && repository.data) {
      setRepo(`${owner.data}/${repository.data}`);
    }
  }, [owner.data, repository.data]);

  useEffect(() => {
    if (!form.head && current.data?.branch) {
      setForm((value) => ({ ...value, head: current.data?.branch ?? "" }));
    }
  }, [current.data?.branch, form.head]);

  const pulls = useQuery({
    queryKey: ["github", "pulls", repo],
    queryFn: () => api.githubPullRequests(repo, false),
    enabled: Boolean(repo),
  });
  const reviews = useQuery({
    queryKey: ["github", "reviews", repo, selected?.number],
    queryFn: () => api.githubPullReviews(repo, selected!.number),
    enabled: Boolean(repo && selected),
  });
  const comments = useQuery({
    queryKey: ["github", "comments", repo, selected?.number],
    queryFn: () => api.githubPullComments(repo, selected!.number),
    enabled: Boolean(repo && selected),
  });

  const sync = useMutation({
    mutationFn: () => api.githubPullRequests(repo, true),
    onSuccess: () => {
      toast.success("Pull requests synced");
      void queryClient.invalidateQueries({ queryKey: ["github", "pulls"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const create = useMutation({
    mutationFn: async () => {
      if (!form.title.trim() || !form.head.trim() || !form.base.trim()) {
        throw new Error("title, head and base are required");
      }
      const approval = await approveAction("github_create_pull_request", {
        kind: "github_create_pull_request",
        repo,
        title: form.title,
        head: form.head,
        base: form.base,
        draft: form.draft,
      });
      return api.githubCreatePullRequest({
        repoFullName: repo,
        title: form.title,
        head: form.head,
        base: form.base,
        body: form.body,
        draft: form.draft,
        approvalId: approval.id,
      });
    },
    onSuccess: (pull) => {
      toast.success(`Pull request #${pull.number} created`);
      setCreateOpen(false);
      setForm({ title: "", head: "", base: "main", body: "", draft: false });
      void sync.mutate();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <>
      <PageHeader
        title="Pull Requests"
        description="Create and review pull requests. Merging stays on GitHub and always needs a human decision."
        actions={
          <div className="flex gap-2">
            <Button variant="ghost" onClick={() => sync.mutate()} busy={sync.isPending} disabled={!repo}>
              <RefreshCw className="h-4 w-4" /> Sync
            </Button>
            <Button onClick={() => setCreateOpen(true)}>
              <Plus className="h-4 w-4" /> New Pull Request
            </Button>
          </div>
        }
      />

      <Card title="Repository">
        <Field label="owner/repository">
          <Input value={repo} onChange={(event) => setRepo(event.target.value)} placeholder="org/project" />
        </Field>
      </Card>

      <div className="mt-4">
        <Card title="Open and closed pull requests">
          <ErrorBox error={pulls.error ?? sync.error} />
          {pulls.isLoading ? <Spinner /> : null}
          {pulls.data?.length ? (
            <Table head={["#", "Title", "Branch", "State", ""]} empty={false}>
              {pulls.data.map((pull) => (
                <tr key={pull.number}>
                  <Td className="mono text-xs">#{pull.number}</Td>
                  <Td>
                    <button className="text-left font-medium hover:text-[var(--accent)]" onClick={() => setSelected(pull)}>
                      {pull.title}
                    </button>
                    <p className="text-[11px] text-[var(--muted)]">
                      {pull.user.login} · {pull.head.ref} → {pull.base.ref}
                    </p>
                  </Td>
                  <Td className="mono text-xs">
                    {pull.head.ref} → {pull.base.ref}
                  </Td>
                  <Td>
                    <Badge tone={pull.state === "open" ? "ok" : "neutral"}>
                      {pull.draft ? "draft" : pull.state}
                    </Badge>
                  </Td>
                  <Td>
                    {pull.html_url ? (
                      <Button size="sm" variant="ghost" onClick={() => void openUrl(pull.html_url!)}>
                        <GitPullRequest className="h-3.5 w-3.5" /> Open
                      </Button>
                    ) : null}
                  </Td>
                </tr>
              ))}
            </Table>
          ) : (
            <Empty title="No pull requests cached" hint="Sync the repository from GitHub." />
          )}
        </Card>
      </div>

      <Modal open={createOpen} title="Create Pull Request" onClose={() => setCreateOpen(false)}>
        <div className="space-y-3">
          <Field label="Title">
            <Input value={form.title} onChange={(event) => setForm({ ...form, title: event.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Head branch">
              <Input value={form.head} onChange={(event) => setForm({ ...form, head: event.target.value })} />
            </Field>
            <Field label="Base branch">
              <Input value={form.base} onChange={(event) => setForm({ ...form, base: event.target.value })} />
            </Field>
          </div>
          <Field label="Description">
            <Textarea rows={6} value={form.body} onChange={(event) => setForm({ ...form, body: event.target.value })} />
          </Field>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={form.draft} onChange={(event) => setForm({ ...form, draft: event.target.checked })} />
            Create as draft
          </label>
          <Button onClick={() => create.mutate()} busy={create.isPending}>
            Create Pull Request
          </Button>
        </div>
      </Modal>

      <Modal open={selected !== null} title={selected ? `#${selected.number} ${selected.title}` : "Pull Request"} onClose={() => setSelected(null)}>
        {selected ? (
          <div className="max-h-[70vh] space-y-4 overflow-y-auto pr-1">
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={selected.state === "open" ? "ok" : "neutral"}>{selected.state}</Badge>
              <span className="text-xs text-[var(--muted)]">
                {selected.user.login} · {selected.head.ref} → {selected.base.ref}
              </span>
              {selected.html_url ? (
                <Button size="sm" variant="ghost" onClick={() => void openUrl(selected.html_url!)}>
                  Open on GitHub
                </Button>
              ) : null}
            </div>
            {selected.body ? <Markdown>{selected.body}</Markdown> : null}
            <div>
              <h4 className="mb-2 text-sm font-semibold">Reviews</h4>
              {reviews.isLoading ? <Spinner /> : null}
              {reviews.data?.length ? (
                <ul className="space-y-2 text-sm">
                  {reviews.data.map((review) => (
                    <li key={review.id} className="rounded-md border border-[var(--edge)] p-2">
                      <p className="text-xs text-[var(--muted)]">
                        {review.user.login} · {review.state}
                      </p>
                      {review.body ? <p className="text-sm">{review.body}</p> : null}
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-xs text-[var(--muted)]">No reviews.</p>
              )}
            </div>
            <div>
              <h4 className="mb-2 text-sm font-semibold">Comments</h4>
              {comments.data?.length ? (
                <ul className="space-y-2 text-sm">
                  {comments.data.map((comment) => (
                    <li key={comment.id} className="rounded-md border border-[var(--edge)] p-2">
                      <p className="text-xs text-[var(--muted)]">
                        {comment.user.login}
                        {comment.path ? ` · ${comment.path}` : ""}
                      </p>
                      <p className="text-sm">{comment.body}</p>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-xs text-[var(--muted)]">No comments.</p>
              )}
            </div>
          </div>
        ) : null}
      </Modal>
    </>
  );
}
