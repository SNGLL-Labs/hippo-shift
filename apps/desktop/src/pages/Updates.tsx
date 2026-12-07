import { useMutation, useQuery } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, ExternalLink, RefreshCw, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";

import { Markdown } from "../components/markdown";
import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  Empty,
  ErrorBox,
  KeyValueList,
  Modal,
  Progress,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate } from "../lib/format";
import { api, approveAction, type ReleaseNote } from "../lib/ipc";

type ProgressEvent = {
  phase: string;
  downloaded?: number;
  total?: number | null;
};

export default function UpdatesPage() {
  const settings = useQuery({ queryKey: ["updates", "settings"], queryFn: api.updatesSettings });
  const history = useQuery({ queryKey: ["updates", "history"], queryFn: () => api.updatesHistory() });
  const [release, setRelease] = useState<ReleaseNote | null>(null);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const checked = useRef(false);

  const check = useMutation({
    mutationFn: api.updatesCheck,
    onSuccess: (data) => {
      if (!data.available) {
        toast.success(data.reason);
      }
      if (data.should_notify && data.latest) {
        toast.info(`Hippo Shift ${data.latest} is available`, {
          description: data.release?.name ?? "Open Updates to review the release notes.",
          action: {
            label: "View",
            onClick: () => setRelease(data.release ?? null),
          },
        });
        void api.updatesMarkNotified(data.latest);
      }
    },
    onError: (error: Error) => toast.error(error.message),
  });

  useEffect(() => {
    if (!checked.current && settings.data?.auto_check) {
      checked.current = true;
      check.mutate();
    }
  }, [settings.data?.auto_check, check]);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    void listen<ProgressEvent>("updates://progress", (event) => {
      setProgress(event.payload);
      if (event.payload.phase === "restart_required") {
        toast.success("Update installed. Restart Hippo Shift to use it.");
      }
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, []);

  const install = useMutation({
    mutationFn: async () => {
      const data = check.data;
      if (!data?.available || !data.latest) {
        throw new Error("no update is available");
      }
      if (!window.confirm(`Download and install Hippo Shift ${data.latest} now?`)) {
        throw new Error("cancelled");
      }
      const approval = await approveAction("update_install", {
        kind: "update_install",
        version: data.latest,
        current_version: data.installed,
      });
      setProgress({ phase: "downloading", downloaded: 0, total: null });
      await api.updatesDownloadInstall(approval.id);
    },
    onSuccess: () => {
      setProgress({ phase: "restart_required" });
      void history.refetch();
    },
    onError: (error: Error) => {
      if (error.message === "cancelled") return;
      setProgress({ phase: "failed" });
      toast.error(error.message);
    },
  });

  const data = check.data;
  const state =
    progress?.phase === "downloading"
      ? "downloading"
      : progress?.phase === "restart_required"
        ? "restart_required"
        : progress?.phase === "failed"
          ? "failed"
          : data?.state ?? "idle";

  return (
    <>
      <PageHeader
        title="Updates"
        description="Signed releases published on GitHub. Hippo Shift verifies the signature before installing anything."
        actions={
          <Button onClick={() => check.mutate()} busy={check.isPending}>
            <RefreshCw className="h-4 w-4" /> Check for Updates
          </Button>
        }
      />

      <div className="grid gap-4 xl:grid-cols-[1.2fr_1fr]">
        <Card title="Release channel">
          <ErrorBox error={settings.error ?? check.error} />
          {settings.data ? (
            <KeyValueList
              items={[
                { label: "Installed version", value: <span className="mono">{settings.data.installed}</span> },
                {
                  label: "Latest version",
                  value: data?.latest ? <span className="mono">{data.latest}</span> : "—",
                },
                {
                  label: "Status",
                  value: (
                    <Badge
                      tone={
                        state === "available"
                          ? "info"
                          : state === "up_to_date"
                            ? "ok"
                            : state === "failed"
                              ? "bad"
                              : state === "downloading" || state === "restart_required"
                                ? "warn"
                                : "neutral"
                      }
                    >
                      {state.replaceAll("_", " ")}
                    </Badge>
                  ),
                },
                { label: "Last check", value: formatDate(data?.last_check_at ?? settings.data.last_check_at) },
                { label: "Stable only", value: settings.data.stable_only ? "yes" : "no" },
                { label: "Automatic checks", value: settings.data.auto_check ? "on" : "off" },
              ]}
            />
          ) : (
            <Spinner />
          )}
          {data?.message ? <p className="mt-3 text-xs text-[var(--warn)]">{data.message}</p> : null}
          {data?.reason ? <p className="mt-2 text-xs text-[var(--muted)]">{data.reason}</p> : null}

          {state === "downloading" ? (
            <div className="mt-4 space-y-1">
              <Progress
                value={
                  progress?.total
                    ? Math.min(100, Math.round(((progress.downloaded ?? 0) / progress.total) * 100))
                    : 15
                }
              />
              <p className="text-[11px] text-[var(--muted)]">
                {progress?.total
                  ? `${progress.downloaded ?? 0} / ${progress.total} bytes`
                  : "Downloading…"}
              </p>
            </div>
          ) : null}

          <div className="mt-4 flex flex-wrap gap-2">
            {data?.available ? (
              <Button onClick={() => install.mutate()} busy={install.isPending} disabled={state === "downloading"}>
                <Download className="h-4 w-4" /> Update now
              </Button>
            ) : null}
            {data?.release ? (
              <Button variant="ghost" onClick={() => setRelease(data.release)}>
                View release notes
              </Button>
            ) : null}
            {data?.release?.html_url ? (
              <Button variant="ghost" onClick={() => void openUrl(data.release!.html_url!)}>
                <ExternalLink className="h-4 w-4" /> Open on GitHub
              </Button>
            ) : null}
            {state === "restart_required" ? (
              <Button onClick={() => api.updatesRelaunch()}>
                <RotateCcw className="h-4 w-4" /> Restart Hippo Shift
              </Button>
            ) : null}
          </div>
        </Card>

        <Card title="Update history">
          {history.isLoading ? <Spinner /> : null}
          <ErrorBox error={history.error} />
          {history.data?.length ? (
            <Table head={["From", "To", "State", "Started"]} empty={false}>
              {history.data.map((row) => (
                <tr key={row.id}>
                  <Td className="mono text-xs">{row.from_version}</Td>
                  <Td className="mono text-xs">{row.to_version ?? "—"}</Td>
                  <Td>
                    <Badge tone={row.state === "failed" ? "bad" : row.state === "restart_required" ? "warn" : "ok"}>
                      {row.state.replaceAll("_", " ")}
                    </Badge>
                  </Td>
                  <Td className="text-xs text-[var(--muted)]">{formatDate(row.started_at)}</Td>
                </tr>
              ))}
            </Table>
          ) : (
            <Empty title="No updates yet" hint="Checks and installations will appear here." />
          )}
        </Card>
      </div>

      <Modal
        open={release !== null}
        title={release ? `Release ${release.version}` : "Release notes"}
        onClose={() => setRelease(null)}
      >
        {release ? (
          <div className="space-y-3">
            <div className="flex items-center gap-2">
              <Badge tone={release.prerelease ? "warn" : "ok"}>
                {release.prerelease ? "prerelease" : "stable"}
              </Badge>
              <span className="text-xs text-[var(--muted)]">{formatDate(release.published_at)}</span>
            </div>
            {release.body ? (
              <Markdown>{release.body}</Markdown>
            ) : (
              <p className="text-sm text-[var(--muted)]">This release has no notes.</p>
            )}
            {release.html_url ? (
              <Button variant="ghost" onClick={() => void openUrl(release.html_url!)}>
                <ExternalLink className="h-4 w-4" /> Open original
              </Button>
            ) : null}
          </div>
        ) : null}
      </Modal>
    </>
  );
}
