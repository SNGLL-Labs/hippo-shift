import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderCog, FolderPlus, RefreshCw, ScanSearch, Trash2 } from "lucide-react";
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
  Modal,
  Select,
  Table,
  Td,
} from "../components/ui";
import { formatDate } from "../lib/format";
import { api, approveAction, type Project } from "../lib/ipc";
import { useAppStore } from "../stores/app";

const KINDS = ["original", "work", "target", "backups", "logs", "export"];

export default function Projects() {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const setSelectedProjectId = useAppStore((state) => state.setSelectedProjectId);
  const [pendingDelete, setPendingDelete] = useState<Project | null>(null);
  const [locationsFor, setLocationsFor] = useState<Project | null>(null);
  const [locationKind, setLocationKind] = useState("work");
  const [locationPath, setLocationPath] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [deleteFiles, setDeleteFiles] = useState(false);

  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const locations = useQuery({
    queryKey: ["project", "locations", locationsFor?.id],
    queryFn: () => api.projectLocations(locationsFor!.id),
    enabled: Boolean(locationsFor),
  });

  useEffect(() => {
    if (!pendingDelete) {
      setConfirmation("");
      setDeleteFiles(false);
    }
  }, [pendingDelete]);

  const add = useMutation({
    mutationFn: async () => {
      const directory = await api.pickDirectory();
      if (!directory) return null;
      return api.projectAdd(directory);
    },
    onSuccess: (project) => {
      if (!project) return;
      toast.success(`Added ${project.name}`);
      setSelectedProjectId(project.id);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const refresh = useMutation({
    mutationFn: (project: Project) => api.projectRefresh(project.id),
    onSuccess: () => {
      toast.success("Project metadata refreshed");
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const removeRecords = useMutation({
    mutationFn: (project: Project) => api.projectDelete(project.id),
    onSuccess: () => {
      toast.success("Project removed from the library (files untouched)");
      setPendingDelete(null);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const removeFiles = useMutation({
    mutationFn: async (project: Project) => {
      if (confirmation !== "DELETE") throw new Error("type DELETE to confirm");
      if (!window.confirm(`This permanently removes ${project.resolved_path}. Continue?`)) {
        throw new Error("cancelled");
      }
      const approval = await approveAction("project_delete_files", {
        kind: "project_delete_files",
        project_id: project.id,
        resolved_path: project.resolved_path,
        confirmation: "DELETE",
      });
      return api.projectDeleteFiles(project.id, confirmation, approval.id);
    },
    onSuccess: () => {
      toast.success("Project files removed");
      setPendingDelete(null);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });

  const saveLocation = useMutation({
    mutationFn: async () => {
      if (!locationsFor || !locationPath) throw new Error("choose a directory");
      return api.projectLocationSet(locationsFor.id, locationKind, locationPath, true);
    },
    onSuccess: () => {
      toast.success("Location saved");
      setLocationPath("");
      void queryClient.invalidateQueries({ queryKey: ["project", "locations"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const removeLocation = useMutation({
    mutationFn: async (locationId: string) => {
      if (!locationsFor) throw new Error("no project");
      return api.projectLocationRemove(locationsFor.id, locationId);
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["project", "locations"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const open = (project: Project) => {
    setSelectedProjectId(project.id);
    navigate("/analysis");
  };

  return (
    <>
      <PageHeader
        title="Project Library"
        description="Choose where every project lives. Original files stay read-only; work, targets, backups, logs and exports use the locations you pick."
        actions={
          <Button onClick={() => add.mutate()} busy={add.isPending}>
            <FolderPlus className="h-4 w-4" /> Add Laravel project
          </Button>
        }
      />

      <ErrorBox error={projects.error} />

      <Card title="Registered projects" subtitle="Detected from composer.json, composer.lock and local git">
        {projects.data && projects.data.length === 0 ? (
          <Empty
            title="No projects yet"
            hint="Choose a Laravel 10/11/12/13 directory. It must contain composer.json requiring laravel/framework."
          />
        ) : (
          <Table
            head={["Project", "Framework", "Git / remote", "Last activity", "Actions"]}
            empty={projects.data?.length === 0}
          >
            {(projects.data ?? []).map((project) => (
              <tr key={project.id}>
                <Td>
                  <button
                    type="button"
                    className="text-left font-medium hover:text-[var(--accent)]"
                    onClick={() => open(project)}
                  >
                    {project.name}
                  </button>
                  <p className="mono text-[11px] text-[var(--muted)]">{project.root_path}</p>
                </Td>
                <Td>
                  <div className="flex flex-wrap items-center gap-1">
                    <Badge tone={project.laravel_version ? "ok" : "warn"}>
                      {project.framework ?? "laravel"} {project.laravel_version ?? "unknown"}
                    </Badge>
                    <span className="mono text-[11px] text-[var(--muted)]">
                      PHP {project.php_constraint ?? "?"}
                    </span>
                  </div>
                </Td>
                <Td>
                  {project.is_git ? (
                    <div className="space-y-1">
                      <Badge tone="ok">{project.branch ?? "repository"}</Badge>
                      <p className="mono max-w-[240px] truncate text-[11px] text-[var(--muted)]">
                        {project.remote_url ?? "no origin"}
                      </p>
                    </div>
                  ) : (
                    <Badge tone="warn">no repo</Badge>
                  )}
                </Td>
                <Td className="text-[var(--muted)]">
                  {formatDate(project.last_activity_at ?? project.last_scan_at)}
                  <p className="text-[11px]">{project.migration_status ?? "not migrated"}</p>
                </Td>
                <Td>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Button size="sm" variant="subtle" onClick={() => open(project)}>
                      <ScanSearch className="h-3.5 w-3.5" /> Open
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => refresh.mutate(project)}
                      aria-label={`Refresh ${project.name}`}
                    >
                      <RefreshCw className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setLocationsFor(project);
                        setLocationKind("work");
                        setLocationPath("");
                      }}
                      aria-label={`Locations for ${project.name}`}
                    >
                      <FolderCog className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setPendingDelete(project)}
                      aria-label={`Remove ${project.name}`}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </Td>
              </tr>
            ))}
          </Table>
        )}
      </Card>

      <Modal
        open={pendingDelete !== null}
        title="Remove project"
        onClose={() => setPendingDelete(null)}
      >
        <p className="text-sm">
          <strong>{pendingDelete?.name}</strong> can be removed from the library without touching
          its files, or deleted from disk with an explicit confirmation.
        </p>
        <div className="mt-4 rounded-md border border-[var(--edge)] p-3">
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={deleteFiles}
              onChange={(event) => setDeleteFiles(event.target.checked)}
            />
            Also delete the files on disk
          </label>
          {deleteFiles ? (
            <div className="mt-2 space-y-2">
              <p className="mono text-[11px] text-[var(--bad)]">{pendingDelete?.resolved_path}</p>
              <Field label="Type DELETE to confirm">
                <Input value={confirmation} onChange={(event) => setConfirmation(event.target.value)} />
              </Field>
            </div>
          ) : null}
        </div>
        <div className="mt-4 flex justify-end gap-2">
          <Button variant="ghost" onClick={() => setPendingDelete(null)}>
            Cancel
          </Button>
          {deleteFiles ? (
            <Button
              variant="danger"
              busy={removeFiles.isPending}
              disabled={confirmation !== "DELETE"}
              onClick={() => pendingDelete && removeFiles.mutate(pendingDelete)}
            >
              Delete files
            </Button>
          ) : (
            <Button
              variant="danger"
              busy={removeRecords.isPending}
              onClick={() => pendingDelete && removeRecords.mutate(pendingDelete)}
            >
              Remove records
            </Button>
          )}
        </div>
      </Modal>

      <Modal
        open={locationsFor !== null}
        title={`Locations · ${locationsFor?.name ?? ""}`}
        onClose={() => setLocationsFor(null)}
      >
        <div className="space-y-3">
          <div className="space-y-1">
            {locations.data?.length ? (
              locations.data.map((location) => (
                <div
                  key={location.id}
                  className="flex items-center gap-2 rounded border border-[var(--edge)] px-2 py-1.5 text-xs"
                >
                  <Badge tone={location.is_default ? "ok" : "neutral"}>{location.kind}</Badge>
                  <span className="mono min-w-0 flex-1 truncate">{location.path}</span>
                  <button
                    className="p-1 text-[var(--muted)] hover:text-[var(--bad)]"
                    onClick={() => removeLocation.mutate(location.id)}
                    aria-label="Remove location"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              ))
            ) : (
              <p className="text-xs text-[var(--muted)]">No custom locations yet.</p>
            )}
          </div>
          <Field label="Kind">
            <Select value={locationKind} onChange={(event) => setLocationKind(event.target.value)}>
              {KINDS.map((kind) => (
                <option key={kind} value={kind}>
                  {kind}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Directory">
            <div className="flex gap-2">
              <Input
                value={locationPath}
                onChange={(event) => setLocationPath(event.target.value)}
                placeholder="absolute path"
              />
              <Button
                variant="ghost"
                onClick={async () => {
                  const picked = await api.pickDirectory();
                  if (picked) setLocationPath(picked);
                }}
              >
                Browse
              </Button>
            </div>
          </Field>
          <Button onClick={() => saveLocation.mutate()} busy={saveLocation.isPending}>
            Save location
          </Button>
        </div>
      </Modal>
    </>
  );
}
