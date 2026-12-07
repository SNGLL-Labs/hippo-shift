import { useQuery } from "@tanstack/react-query";
import { Check, Copy, Plug, RefreshCw, ShieldCheck, Terminal } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  Empty,
  ErrorBox,
  KeyValueList,
  Spinner,
} from "../components/ui";
import { api } from "../lib/ipc";

const TOOLS = [
  "list_projects",
  "list_files",
  "read_file",
  "write_file",
  "list_skills",
  "read_skill",
];

export default function McpPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const status = useQuery({
    queryKey: ["mcp-status"],
    queryFn: api.mcpStatus,
    refetchInterval: 10_000,
  });
  const [copied, setCopied] = useState<string | null>(null);

  const copy = async (key: string, value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(key);
      toast.success(t("mcp.copied"));
      window.setTimeout(() => setCopied(null), 1500);
    } catch (error) {
      toast.error(String(error));
    }
  };

  return (
    <div>
      <PageHeader
        title={t("mcp.title")}
        description={t("mcp.description")}
        actions={
          <Button variant="ghost" busy={status.isFetching} onClick={() => void status.refetch()}>
            <RefreshCw className="h-4 w-4" /> {t("mcp.refresh")}
          </Button>
        }
      />

      {status.isLoading ? <Spinner label={t("common.loading")} /> : null}
      {status.error ? <ErrorBox error={status.error} /> : null}

      {status.data && !status.data.enabled ? (
        <Card title={t("mcp.disabledTitle")}>
          <Empty title={t("mcp.disabled")} hint={status.data.message ?? undefined} />
        </Card>
      ) : null}

      {status.data?.enabled ? (
        <div className="space-y-4">
          <Card
            title={t("mcp.status")}
            actions={
              <Badge tone="ok">
                <Check className="mr-1 h-3 w-3" /> {t("mcp.running")}
              </Badge>
            }
          >
            <KeyValueList
              items={[
                { label: t("mcp.port"), value: status.data.port ?? "-" },
                {
                  label: t("mcp.endpoint"),
                  value: (
                    <span className="break-all font-mono text-[11px]">
                      {status.data.endpoint ?? "-"}
                    </span>
                  ),
                },
                {
                  label: t("mcp.token"),
                  value: t("mcp.tokenHint"),
                },
                {
                  label: t("mcp.command"),
                  value: (
                    <div className="flex flex-wrap items-center gap-2">
                      <code className="break-all font-mono text-[11px]">
                        {status.data.command}
                        {status.data.args.length ? ` ${status.data.args.join(" ")}` : ""}
                      </code>
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() =>
                          copy(
                            "command",
                            [status.data.command, ...status.data.args].join(" "),
                          )
                        }
                      >
                        {copied === "command" ? (
                          <Check className="h-3.5 w-3.5" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" />
                        )}
                        {t("mcp.copy")}
                      </Button>
                    </div>
                  ),
                },
              ]}
            />
            <p className="mt-3 rounded-md border border-[var(--edge)] bg-[var(--panel)] px-3 py-2 text-xs text-[var(--muted)]">
              {t("mcp.openHint")}
            </p>
          </Card>

          <div className="flex flex-col gap-4">
            <ConfigCard
              title="Claude Code"
              value={status.data.claude}
              copied={copied === "claude"}
              onCopy={() => status.data.claude && copy("claude", status.data.claude)}
              copyLabel={t("mcp.copy")}
            />
            <ConfigCard
              title="Codex"
              value={status.data.codex}
              copied={copied === "codex"}
              onCopy={() => status.data.codex && copy("codex", status.data.codex)}
              copyLabel={t("mcp.copy")}
            />
            <ConfigCard
              title="OpenCode / Kilo"
              value={status.data.opencode}
              copied={copied === "opencode"}
              onCopy={() => status.data.opencode && copy("opencode", status.data.opencode)}
              copyLabel={t("mcp.copy")}
            />
          </div>

          <Card title={t("mcp.tools")} subtitle={t("mcp.toolsHint")}>
            <div className="flex flex-wrap gap-2">
              {TOOLS.map((tool) => (
                <Badge key={tool} tone="neutral">
                  <Terminal className="mr-1 h-3 w-3" />
                  {tool}
                </Badge>
              ))}
            </div>
            <div className="mt-3 flex items-start gap-2 rounded-md border border-[var(--edge)] bg-[var(--panel)] px-3 py-2 text-xs text-[var(--muted)]">
              <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0" />
              <p>{t("mcp.approvalHint")}</p>
            </div>
            <Button className="mt-3" variant="ghost" onClick={() => navigate("/settings")}>
              <Plug className="h-4 w-4" /> {t("mcp.openApprovals")}
            </Button>
          </Card>
        </div>
      ) : null}
    </div>
  );
}

function ConfigCard({
  title,
  value,
  copied,
  onCopy,
  copyLabel,
}: {
  title: string;
  value: string | null;
  copied: boolean;
  onCopy: () => void;
  copyLabel: string;
}) {
  const { t } = useTranslation();
  return (
    <Card
      title={title}
      actions={
        <Button size="sm" variant="ghost" disabled={!value} onClick={onCopy}>
          {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
          {copyLabel}
        </Button>
      }
    >
      <pre className="thin-scroll max-h-72 overflow-auto rounded-md bg-[var(--panel)] p-3 font-mono text-[11px] leading-relaxed">
        {value ?? t("mcp.disabled")}
      </pre>
    </Card>
  );
}

