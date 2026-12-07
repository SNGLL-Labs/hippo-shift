import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Archive,
  Download,
  Eye,
  FolderInput,
  GitBranch,
  Trash2,
  Upload,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import { Markdown } from "../components/markdown";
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
import { formatDate } from "../lib/format";
import {
  api,
  approveAction,
  type ProjectSkill,
  type Skill,
  type SkillDetail,
} from "../lib/ipc";
import { useAppStore } from "../stores/app";

function sourceLabel(kind: string, t: (key: string) => string) {
  if (kind === "folder") return t("skills.sourceFolder");
  if (kind === "zip") return t("skills.sourceZip");
  if (kind === "git") return t("skills.sourceGit");
  return kind;
}

export default function Skills() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const selectedProjectId = useAppStore((state) => state.selectedProjectId);
  const [gitOpen, setGitOpen] = useState(false);
  const [gitUrl, setGitUrl] = useState("");
  const [gitBranch, setGitBranch] = useState("");
  const [detailId, setDetailId] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<Skill | null>(null);

  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const skills = useQuery({ queryKey: ["skills"], queryFn: api.skillsList });
  const projectSkills = useQuery({
    queryKey: ["project-skills", selectedProjectId],
    queryFn: () => api.projectSkills(selectedProjectId!),
    enabled: Boolean(selectedProjectId),
  });
  const detail = useQuery({
    queryKey: ["skill", detailId],
    queryFn: () => api.skillDetail(detailId!),
    enabled: Boolean(detailId),
  });

  const selectedProject = projects.data?.find((project) => project.id === selectedProjectId);
  const activation = new Map(
    (projectSkills.data ?? []).map((row: ProjectSkill) => [row.skill_id, row]),
  );

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ["skills"] });
    if (selectedProjectId) {
      void queryClient.invalidateQueries({ queryKey: ["project-skills", selectedProjectId] });
    }
  };

  const afterImport = (imported: Skill[] | null) => {
    if (!imported) return;
    toast.success(t("skills.imported").replace("{{count}}", String(imported.length)));
    refresh();
  };

  const importFolder = useMutation({
    mutationFn: async () => {
      const folder = await api.pickDirectory();
      if (!folder) return null;
      return api.skillsImportFolder(folder);
    },
    onSuccess: afterImport,
    onError: (error: Error) => toast.error(error.message),
  });

  const importZip = useMutation({
    mutationFn: async () => {
      const archive = await api.skillPickZip();
      if (!archive) return null;
      return api.skillsImportZip(archive);
    },
    onSuccess: afterImport,
    onError: (error: Error) => toast.error(error.message),
  });

  const importGit = useMutation({
    mutationFn: () => api.skillsImportGit(gitUrl.trim(), gitBranch.trim() || undefined),
    onSuccess: (imported) => {
      setGitOpen(false);
      setGitUrl("");
      setGitBranch("");
      afterImport(imported);
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const setActive = useMutation({
    mutationFn: ({ skill, enabled }: { skill: Skill; enabled: boolean }) =>
      api.projectSkillSet(selectedProjectId!, skill.id, enabled),
    onSuccess: refresh,
    onError: (error: Error) => toast.error(error.message),
  });

  const materialize = useMutation({
    mutationFn: async (skill: Skill) => {
      if (!selectedProjectId) throw new Error(t("skills.noProject"));
      if (!window.confirm(t("skills.materializeConfirm").replace("{{name}}", skill.name))) {
        throw new Error(t("skills.cancelled"));
      }
      const approval = await approveAction("skill_materialize", {
        kind: "skill_materialize",
        project_id: selectedProjectId,
        skill_id: skill.id,
      });
      return api.projectSkillMaterialize(selectedProjectId, skill.id, approval.id);
    },
    onSuccess: (result) => {
      toast.success(t("skills.materializeDone").replace("{{path}}", result.path));
      refresh();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const remove = useMutation({
    mutationFn: (skill: Skill) => api.skillDelete(skill.id),
    onSuccess: () => {
      toast.success(t("skills.deleteDone"));
      setPendingDelete(null);
      refresh();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <div>
      <PageHeader
        title={t("skills.title")}
        description={t("skills.description")}
        actions={
          <>
            <Button variant="ghost" busy={importFolder.isPending} onClick={() => importFolder.mutate()}>
              <FolderInput className="h-4 w-4" /> {t("skills.importFolder")}
            </Button>
            <Button variant="ghost" busy={importZip.isPending} onClick={() => importZip.mutate()}>
              <Archive className="h-4 w-4" /> {t("skills.importZip")}
            </Button>
            <Button variant="ghost" onClick={() => setGitOpen(true)}>
              <GitBranch className="h-4 w-4" /> {t("skills.importGit")}
            </Button>
          </>
        }
      />

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1.5fr)_minmax(320px,1fr)]">
        <Card
          title={t("skills.library")}
          subtitle={t("skills.libraryHint")}
          actions={<Badge tone="info">{skills.data?.length ?? 0}</Badge>}
        >
          {skills.isLoading ? <Spinner label={t("common.loading")} /> : null}
          {skills.error ? <ErrorBox error={skills.error} /> : null}
          {skills.data?.length === 0 ? (
            <Empty title={t("skills.empty")} hint={t("skills.emptyHint")} />
          ) : null}
          <div className="grid gap-3 md:grid-cols-2">
            {skills.data?.map((skill) => (
              <article
                key={skill.id}
                className="flex min-w-0 flex-col gap-2 rounded-lg border border-[var(--edge)] bg-[var(--panel)] p-3"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h3 className="truncate text-sm font-semibold">{skill.name}</h3>
                    <p className="truncate font-mono text-[11px] text-[var(--muted)]">{skill.slug}</p>
                  </div>
                  <Badge tone="neutral">{sourceLabel(skill.source_kind, t)}</Badge>
                </div>
                <p className="line-clamp-3 text-xs text-[var(--muted)]">
                  {skill.description || t("skills.noDescription")}
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {skill.version ? <Badge tone="ok">v{skill.version}</Badge> : null}
                  {skill.license ? <Badge tone="neutral">{skill.license}</Badge> : null}
                  <Badge tone="neutral">
                    {t("skills.files").replace("{{count}}", String(skill.file_count))}
                  </Badge>
                </div>
                <div className="mt-auto flex items-center gap-2 pt-1">
                  <Button size="sm" variant="ghost" onClick={() => setDetailId(skill.id)}>
                    <Eye className="h-3.5 w-3.5" /> {t("skills.details")}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setPendingDelete(skill)}>
                    <Trash2 className="h-3.5 w-3.5" /> {t("skills.delete")}
                  </Button>
                </div>
              </article>
            ))}
          </div>
        </Card>

        <Card
          title={t("skills.project")}
          subtitle={
            selectedProject
              ? t("skills.projectHint").replace("{{name}}", selectedProject.name)
              : t("skills.noProject")
          }
        >
          {!selectedProjectId ? (
            <Empty title={t("skills.selectProject")} hint={t("skills.selectProjectHint")} />
          ) : projectSkills.isLoading ? (
            <Spinner label={t("common.loading")} />
          ) : (
            <div className="space-y-3">
              {skills.data?.length === 0 ? (
                <Empty title={t("skills.empty")} hint={t("skills.emptyHint")} />
              ) : null}
              {skills.data?.map((skill) => {
                const row = activation.get(skill.id);
                return (
                  <div
                    key={skill.id}
                    className="rounded-lg border border-[var(--edge)] p-3"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <p className="truncate text-sm font-medium">{skill.name}</p>
                        <p className="text-[11px] text-[var(--muted)]">
                          {row?.materialized
                            ? t("skills.materialized")
                            : t("skills.notMaterialized")}
                        </p>
                      </div>
                      <label className="flex cursor-pointer items-center gap-1.5 text-xs">
                        <input
                          type="checkbox"
                          className="h-4 w-4 accent-[var(--brand)]"
                          checked={row?.enabled ?? false}
                          disabled={setActive.isPending}
                          onChange={(event) =>
                            setActive.mutate({ skill, enabled: event.target.checked })
                          }
                        />
                        {row?.enabled ? t("skills.active") : t("skills.inactive")}
                      </label>
                    </div>
                    <div className="mt-2 flex flex-wrap items-center gap-2">
                      <Button
                        size="sm"
                        variant="ghost"
                        busy={materialize.isPending && materialize.variables?.id === skill.id}
                        onClick={() => materialize.mutate(skill)}
                      >
                        <Download className="h-3.5 w-3.5" /> {t("skills.materialize")}
                      </Button>
                      {row?.materialized_path ? (
                        <span
                          className="max-w-full truncate font-mono text-[10px] text-[var(--muted)]"
                          title={row.materialized_path}
                        >
                          {row.materialized_path}
                        </span>
                      ) : null}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </Card>
      </div>

      <Modal
        open={gitOpen}
        title={t("skills.importGit")}
        onClose={() => setGitOpen(false)}
      >
        <div className="space-y-3">
          <Field label={t("skills.gitUrl")} hint={t("skills.gitUrlHint")}>
            <Input
              value={gitUrl}
              onChange={(event) => setGitUrl(event.target.value)}
              placeholder="https://github.com/owner/skills.git"
              autoFocus
            />
          </Field>
          <Field label={t("skills.gitBranch")} hint={t("skills.gitBranchHint")}>
            <Input
              value={gitBranch}
              onChange={(event) => setGitBranch(event.target.value)}
              placeholder="main"
            />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setGitOpen(false)}>
              {t("skills.cancel")}
            </Button>
            <Button
              busy={importGit.isPending}
              disabled={!gitUrl.trim()}
              onClick={() => importGit.mutate()}
            >
              <Upload className="h-4 w-4" /> {t("skills.import")}
            </Button>
          </div>
          {importGit.error ? <ErrorBox error={importGit.error} /> : null}
        </div>
      </Modal>

      <Modal
        open={Boolean(pendingDelete)}
        title={t("skills.delete")}
        onClose={() => setPendingDelete(null)}
      >
        <div className="space-y-3">
          <p className="text-sm">
            {t("skills.deleteConfirm").replace("{{name}}", pendingDelete?.name ?? "")}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              {t("skills.cancel")}
            </Button>
            <Button
              variant="danger"
              busy={remove.isPending}
              onClick={() => pendingDelete && remove.mutate(pendingDelete)}
            >
              <Trash2 className="h-4 w-4" /> {t("skills.delete")}
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        open={Boolean(detailId)}
        title={detail.data?.skill.name ?? t("skills.details")}
        onClose={() => setDetailId(null)}
      >
        {detail.isLoading ? <Spinner label={t("common.loading")} /> : null}
        {detail.error ? <ErrorBox error={detail.error} /> : null}
        {detail.data ? <SkillDetailView detail={detail.data} /> : null}
      </Modal>
    </div>
  );
}

function SkillDetailView({ detail }: { detail: SkillDetail }) {
  const { t } = useTranslation();
  const { skill } = detail;
  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-1.5">
        <Badge tone="neutral">{skill.slug}</Badge>
        {skill.version ? <Badge tone="ok">v{skill.version}</Badge> : null}
        {skill.license ? <Badge tone="neutral">{skill.license}</Badge> : null}
        <Badge tone="neutral">
          {t("skills.files").replace("{{count}}", String(skill.file_count))}
        </Badge>
      </div>
      <p className="text-sm text-[var(--muted)]">{skill.description}</p>
      <div>
        <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--muted)]">
          {t("skills.contents")}
        </h3>
        <div className="max-h-96 overflow-auto rounded-lg border border-[var(--edge)] bg-[var(--panel)] p-3">
          <Markdown>{detail.instructions}</Markdown>
        </div>
      </div>
      <div>
        <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--muted)]">
          {t("skills.resources")}
        </h3>
        <Table head={["Path", "Size", "SHA-256"]}>
          <tbody>
            {detail.files.map((file) => (
              <tr key={file.relative_path}>
                <Td>
                  <span className="font-mono text-[11px]">{file.relative_path}</span>
                </Td>
                <Td>{file.size.toLocaleString()}</Td>
                <Td>
                  <span className="font-mono text-[10px] text-[var(--muted)]">
                    {file.sha256?.slice(0, 16) ?? "-"}
                  </span>
                </Td>
              </tr>
            ))}
          </tbody>
        </Table>
      </div>
      <p className="text-[11px] text-[var(--muted)]">
        {t("skills.added").replace("{{date}}", formatDate(skill.created_at))}
      </p>
    </div>
  );
}
