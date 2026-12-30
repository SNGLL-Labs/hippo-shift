import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { CheckCircle2, DownloadCloud, FolderSearch, RefreshCw } from "lucide-react";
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
  Modal,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { api, approveScope } from "../lib/ipc";

export default function Requirements() {
  const queryClient = useQueryClient();
  const stored = useQuery({ queryKey: ["requirements"], queryFn: api.requirements });
  const [selected, setSelected] = useState<string | null>(null);
  const [understood, setUnderstood] = useState(false);

  const check = useMutation({
    mutationFn: api.requirementsCheck,
    onSuccess: (reports) => {
      toast.success(
        `Checked ${reports.length} tools · ${
          reports.filter((report) => report.status === "installed").length
        } ready`,
      );
      void queryClient.invalidateQueries({ queryKey: ["requirements"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const locate = useMutation({
    mutationFn: async (tool: string) => {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Executable", extensions: ["exe", "bat", "cmd", "com"] }],
      });
      if (!picked || typeof picked !== "string") return null;
      return api.requirementsSetToolPath(tool, picked);
    },
    onSuccess: (report) => {
      if (!report) return;
      toast.success(
        `${titleCase(report.tool)}: ${report.installed_version ?? report.status} (${report.executable ?? "not found"})`,
      );
      void queryClient.invalidateQueries({ queryKey: ["requirements"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const plan = useQuery({
    queryKey: ["install-plan", selected],
    queryFn: () => api.installPlan(selected ?? ""),
    enabled: selected !== null,
  });

  const install = useMutation({
    mutationFn: async (tool: string) => {
      const scope = await api.installScope(tool);
      const approval = await approveScope("install", scope);
      return api.install(tool, approval.id);
    },
    onSuccess: () => {
      toast.success("Installer finished; re-checking the tool");
      setSelected(null);
      setUnderstood(false);
      check.mutate();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const updateAll = useMutation({
    mutationFn: async () => {
      const targets = (stored.data ?? []).filter((row) => row.status !== "installed");
      if (targets.length === 0) {
        throw new Error("Everything is already up to date");
      }
      if (
        !window.confirm(
          `Install or update: ${targets.map((row) => row.tool).join(", ")}? Tools without an automated installer will be skipped.`,
        )
      ) {
        throw new Error("cancelled");
      }
      let updated = 0;
      let skipped = 0;
      for (const row of targets) {
        try {
          const scope = await api.installScope(row.tool);
          const approval = await approveScope("install", scope);
          await api.install(row.tool, approval.id);
          updated += 1;
        } catch {
          skipped += 1;
        }
      }
      return { updated, skipped };
    },
    onSuccess: ({ updated, skipped }) => {
      toast.success(
        `Updated ${updated} tool(s)${skipped ? `, ${skipped} manual-only skipped` : ""}; re-checking`,
      );
      check.mutate();
    },
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });

  const rows = stored.data ?? [];
  const updateableCount = rows.filter((row) => row.status !== "installed").length;
  const installPlan = plan.data ?? null;

  return (
    <>
      <PageHeader
        title="Requirements"
        description="Detected per platform, never assumed. Installing anything requires an explicit approval that records the exact argv in the audit log."
        actions={
          <div className="flex flex-wrap gap-2">
            <Button
              variant="subtle"
              onClick={() => updateAll.mutate()}
              busy={updateAll.isPending}
              disabled={updateableCount === 0}
            >
              <DownloadCloud className="h-4 w-4" /> Install/Update ({updateableCount})
            </Button>
            <Button onClick={() => check.mutate()} busy={check.isPending}>
              <RefreshCw className="h-4 w-4" /> Re-check tools
            </Button>
          </div>
        }
      />

      <ErrorBox error={stored.error ?? check.error} />

      <Card
        title="Toolchain"
        subtitle="Required: PHP, Composer, Rust 1.99+, Cargo, Git, Node, pnpm. Optional: Flutter, PostgreSQL, MySQL. Tools not on PATH are also probed in common install folders; use Locate… to point at an executable manually."
      >
        {stored.isLoading ? (
          <Spinner label="Reading tool status" />
        ) : rows.length === 0 ? (
          <Empty
            title="No checks recorded"
            hint="Run a check to detect what is installed on this machine."
            action={
              <Button className="mt-2" onClick={() => check.mutate()} busy={check.isPending}>
                Check now
              </Button>
            }
          />
        ) : (
          <Table
            head={["Tool", "Required", "Installed", "Status", "Platform", "Checked", ""]}
          >
            {rows.map((row) => (
              <tr key={row.id}>
                <Td className="font-medium">{titleCase(row.tool)}</Td>
                <Td className="mono text-xs">{row.required ?? "any"}</Td>
                <Td className="mono text-xs">{row.installed ?? "—"}</Td>
                <Td>
                  <Badge tone={statusTone(row.status)}>{titleCase(row.status)}</Badge>
                  {row.error ? (
                    <p className="mt-1 max-w-md text-[11px] text-[var(--bad)]">{row.error}</p>
                  ) : null}
                </Td>
                <Td className="text-[var(--muted)]">{row.platform}</Td>
                <Td className="text-[var(--muted)]">{formatDate(row.checked_at)}</Td>
                <Td>
                  <div className="flex gap-1">
                    <Button
                      size="sm"
                      variant="subtle"
                      onClick={() => {
                        setUnderstood(false);
                        setSelected(row.tool);
                      }}
                      disabled={row.status === "installed"}
                    >
                      <DownloadCloud className="h-3.5 w-3.5" />
                      {row.status === "installed"
                        ? "Ready"
                        : row.status === "missing"
                          ? "Install"
                          : "Update"}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      title="Locate executable on this PC"
                      onClick={() => locate.mutate(row.tool)}
                      busy={locate.isPending}
                    >
                      <FolderSearch className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </Td>
              </tr>
            ))}
          </Table>
        )}
      </Card>

      <Modal
        open={selected !== null}
        title={`${rows.find((row) => row.tool === selected)?.status === "missing" ? "Install" : "Update"} ${
          selected ? titleCase(selected) : ""
        }`}
        onClose={() => {
          setSelected(null);
          setUnderstood(false);
        }}
      >
        {plan.isLoading ? <Spinner label="Building the install plan" /> : null}
        <ErrorBox error={plan.error} />

        {installPlan ? (
          <div className="space-y-3 text-sm">
            <div className="rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3">
              <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
                Method
              </p>
              <p className="mono text-xs">{installPlan.method}</p>
              {installPlan.program ? (
                <pre className="mono mt-2 whitespace-pre-wrap break-all text-xs text-[var(--accent)]">
                  {[installPlan.program, ...installPlan.argv].join(" ")}
                </pre>
              ) : (
                <p className="mt-2 text-xs text-[var(--warn)]">
                  No safe automated installer exists for this tool on this platform. Use the
                  official instructions below.
                </p>
              )}
            </div>

            <p className="whitespace-pre-wrap text-xs text-[var(--muted)]">
              {installPlan.instructions}
            </p>

            {installPlan.requires_privileges ? (
              <p className="rounded-md border border-[var(--warn)]/40 bg-[var(--warn)]/10 px-3 py-2 text-xs text-[var(--warn)]">
                This command requires administrator privileges and will use your system package
                manager. Review the exact command above before approving.
              </p>
            ) : null}

            {installPlan.program ? (
              <>
                <label className="flex items-start gap-2 text-xs text-[var(--muted)]">
                  <input
                    type="checkbox"
                    checked={understood}
                    onChange={(event) => setUnderstood(event.target.checked)}
                    className="mt-0.5"
                  />
                  I reviewed the command and authorise running it on this machine.
                </label>
                <div className="flex justify-end gap-2">
                  <Button variant="ghost" onClick={() => setSelected(null)}>
                    Cancel
                  </Button>
                  <Button
                    disabled={!understood || selected === null}
                    busy={install.isPending}
                    onClick={() => selected && install.mutate(selected)}
                  >
                    <CheckCircle2 className="h-4 w-4" /> Approve and install
                  </Button>
                </div>
              </>
            ) : (
              <div className="flex justify-end">
                <Button variant="ghost" onClick={() => setSelected(null)}>
                  Close
                </Button>
              </div>
            )}
          </div>
        ) : null}
      </Modal>

      <div className="mt-4">
        <Field label="Install policy">
          <p className="text-xs text-[var(--muted)]">
            The backend never runs an installer without an approved approval row whose scope hash
            matches the exact program, arguments and privilege level. Manual-only tools are never
            executed automatically.
          </p>
        </Field>
      </div>
    </>
  );
}
