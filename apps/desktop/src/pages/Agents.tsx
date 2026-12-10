import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, RadioTower, Trash2 } from "lucide-react";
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
  Modal,
  Select,
  Spinner,
  Table,
  Td,
  Textarea,
} from "../components/ui";
import { formatDate, titleCase } from "../lib/format";
import { api, type AiSubagent } from "../lib/ipc";

export default function Agents() {
  const queryClient = useQueryClient();
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.agents });
  const paths = useQuery({ queryKey: ["agent-paths"], queryFn: api.agentPaths });
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const subagents = useQuery({ queryKey: ["subagents"], queryFn: api.subagentsGet });
  const [subagentOpen, setSubagentOpen] = useState(false);
  const [openPath, setOpenPath] = useState("");
  const [kiloPath, setKiloPath] = useState("");
  const [claudePath, setClaudePath] = useState("");
  const [codexPath, setCodexPath] = useState("");
  useEffect(() => {
    for (const row of paths.data ?? []) {
      const [kind, ...rest] = row.split("\u001f");
      const value = rest.join("\u001f");
      if (kind === "opencode") setOpenPath(value);
      if (kind === "kilo") setKiloPath(value);
      if (kind === "claude") setClaudePath(value);
      if (kind === "codex") setCodexPath(value);
    }
  }, [paths.data]);
  const savePath = useMutation({
    mutationFn: ({ kind, path }: { kind: string; path: string }) => api.agentPathSet(kind, path),
    onSuccess: () => {
      toast.success("Agent path saved");
      void queryClient.invalidateQueries({ queryKey: ["agent-paths"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const probe = useMutation({
    mutationFn: () => api.agentsProbe(),
    onSuccess: (list) => {
      const acp = list.filter((agent) => agent.acp_supported).length;
      toast.success(`Probed ${list.length} agents · ${acp} speak ACP`);
      void queryClient.invalidateQueries({ queryKey: ["agents"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const toggleSubagents = useMutation({
    mutationFn: (enabled: boolean) => api.subagentsSetEnabled(enabled),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["subagents"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const removeSubagent = useMutation({
    mutationFn: (subagentId: string) => api.subagentDelete(subagentId),
    onSuccess: () => {
      toast.success("Sub-agent removed");
      void queryClient.invalidateQueries({ queryKey: ["subagents"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <>
      <PageHeader
        title="Agents & CLI"
        description="Coding agents are adapters behind the same Executor contract. The studio supervises them; they never receive unbounded control of the machine or the repository."
        actions={
          <Button onClick={() => probe.mutate()} busy={probe.isPending}>
            <RadioTower className="h-4 w-4" /> Detect agents
          </Button>
        }
      />

      <ErrorBox error={agents.error ?? probe.error} />

      <Card
        title="Executable paths"
        subtitle="Optional per-user paths. Empty uses PATH and the standard install locations; nothing here is committed to the repository."
      >
        <div className="grid gap-3 md:grid-cols-2">
          <Field label="OpenCode executable" hint="Example: opencode.exe or /usr/local/bin/opencode">
            <div className="flex gap-2">
              <Input value={openPath} onChange={(event) => setOpenPath(event.target.value)} placeholder="Detected from PATH" />
              <Button
                variant="ghost"
                busy={savePath.isPending}
                onClick={() => savePath.mutate({ kind: "opencode", path: openPath })}
              >
                Save
              </Button>
            </div>
          </Field>
          <Field label="Kilo executable" hint="Example: kilo.cmd or /usr/local/bin/kilo">
            <div className="flex gap-2">
              <Input value={kiloPath} onChange={(event) => setKiloPath(event.target.value)} placeholder="Detected from PATH" />
              <Button
                variant="ghost"
                busy={savePath.isPending}
                onClick={() => savePath.mutate({ kind: "kilo", path: kiloPath })}
              >
                Save
              </Button>
            </div>
          </Field>
          <Field label="Claude Code executable" hint="claude-code-acp when its ACP bridge is installed">
            <div className="flex gap-2">
              <Input value={claudePath} onChange={(event) => setClaudePath(event.target.value)} placeholder="Detected from PATH" />
              <Button
                variant="ghost"
                busy={savePath.isPending}
                onClick={() => savePath.mutate({ kind: "claude", path: claudePath })}
              >
                Save
              </Button>
            </div>
          </Field>
          <Field label="Codex executable" hint="codex-acp when its ACP bridge is installed">
            <div className="flex gap-2">
              <Input value={codexPath} onChange={(event) => setCodexPath(event.target.value)} placeholder="Detected from PATH" />
              <Button
                variant="ghost"
                busy={savePath.isPending}
                onClick={() => savePath.mutate({ kind: "codex", path: codexPath })}
              >
                Save
              </Button>
            </div>
          </Field>
        </div>
        <p className="mt-3 text-xs text-[var(--muted)]">
          Clear a field and save to return to automatic detection. The path is stored only in this device's database.
        </p>
        <ErrorBox error={paths.error ?? savePath.error} />
      </Card>

      <Card
        title="Detected agents"
        subtitle="Version and ACP support come from a real probe, not from assumptions about their flags."
      >
        {agents.isLoading ? <Spinner /> : null}
        {agents.data && agents.data.length === 0 ? (
          <Empty
            title="No agents probed yet"
            hint="Install OpenCode, Kilo, Claude Code (ACP bridge) or Codex (ACP bridge), then run Detect agents. ACP is a JSON-RPC handshake over stdio."
          />
        ) : (
          <Table head={["Agent", "Executable", "Version", "ACP", "Auth", "Last probe", ""]}>
            {(agents.data ?? []).map((agent) => (
              <tr key={agent.id}>
                <Td className="font-medium">{titleCase(agent.kind)}</Td>
                <Td className="mono max-w-[280px] truncate text-xs text-[var(--muted)]">
                  {agent.executable_path ?? "not found"}
                </Td>
                <Td className="mono text-xs">{agent.version ?? "—"}</Td>
                <Td>
                  <Badge tone={agent.acp_supported ? "ok" : "neutral"}>
                    {agent.acp_supported ? "supported" : "not supported"}
                  </Badge>
                </Td>
                <Td>
                  <Badge tone={agent.auth_state === "ok" ? "ok" : agent.auth_state === "required" ? "warn" : "neutral"}>
                    {agent.auth_state ?? "unknown"}
                  </Badge>
                </Td>
                <Td className="text-[var(--muted)]">{formatDate(agent.last_probe)}</Td>
                <Td>
                  {agent.acp_args ? (
                    <span className="mono text-[11px] text-[var(--muted)]">
                      {agent.acp_args.split("\u001f").join(" ")}
                    </span>
                  ) : null}
                </Td>
              </tr>
            ))}
          </Table>
        )}
      </Card>

      <Card
        title="Sub-agents"
        subtitle="Optional fallback and specialist routes. They are configured separately from the main provider route and run in order when a multi-agent task or chat is selected."
        actions={
          <div className="flex items-center gap-2">
            <Badge tone={subagents.data?.enabled ? "ok" : "neutral"}>
              {subagents.data?.enabled ? "enabled" : "disabled"}
            </Badge>
            <Button
              size="sm"
              variant="subtle"
              busy={toggleSubagents.isPending}
              onClick={() => toggleSubagents.mutate(!subagents.data?.enabled)}
            >
              {subagents.data?.enabled ? "Disable" : "Enable"}
            </Button>
            <Button
              size="sm"
              onClick={() => setSubagentOpen(true)}
              disabled={!subagents.data?.enabled}
            >
              <Plus className="h-4 w-4" /> Add sub-agent
            </Button>
          </div>
        }
      >
        <ErrorBox error={subagents.error ?? toggleSubagents.error ?? removeSubagent.error} />
        {subagents.isLoading ? <Spinner /> : null}
        {subagents.data && subagents.data.agents.length === 0 ? (
          <Empty
            title="No sub-agents"
            hint="Enable sub-agents and add at least one provider/model route. Multi-agent tasks and chats will try them in order."
          />
        ) : (
          <Table head={["Name", "Role", "Route", "Status", ""]}>
            {(subagents.data?.agents ?? []).map((agent: AiSubagent) => {
              const provider = providers.data?.find((item) => item.id === agent.provider_id);
              return (
                <tr key={agent.id}>
                  <Td className="font-medium">{agent.name}</Td>
                  <Td><Badge tone="neutral">{agent.role}</Badge></Td>
                  <Td className="mono text-xs text-[var(--muted)]">
                    {provider?.label ?? agent.provider_id} / {agent.model_id}
                  </Td>
                  <Td>
                    <Badge tone={agent.enabled ? "ok" : "neutral"}>
                      {agent.enabled ? "active" : "paused"}
                    </Badge>
                  </Td>
                  <Td>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        if (window.confirm(`Remove ${agent.name}?`)) removeSubagent.mutate(agent.id);
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </Td>
                </tr>
              );
            })}
          </Table>
        )}
      </Card>

      <Modal
        open={subagentOpen}
        title="Add sub-agent"
        onClose={() => setSubagentOpen(false)}
      >
        <SubagentForm
          providers={(providers.data ?? []).map((provider) => ({
            id: provider.id,
            label: provider.label,
          }))}
          onDone={() => {
            setSubagentOpen(false);
            void queryClient.invalidateQueries({ queryKey: ["subagents"] });
          }}
        />
      </Modal>

      <div className="mt-4 grid gap-4 lg:grid-cols-2">
        <Card title="Permission policy">
          <ul className="space-y-2 text-xs text-[var(--muted)]">
            <li>
              â€¢ Agents run as child processes with a working directory chosen by the studio.
            </li>
            <li>
              â€¢ ACP <code className="mono">session/request_permission</code> calls are always
              answered with <code className="mono">cancelled</code>. Capabilities are granted by the
              UI, never by the agent.
            </li>
            <li>
              â€¢ If an agent does not expose ACP, it is reported as unsupported instead of being
              driven with simulated keystrokes.
            </li>
            <li>
              â€¢ Authentication is left to the agent CLI; the studio only reports whether it is
              required.
            </li>
          </ul>
        </Card>
        <Card title="What an adapter must provide">
          <ul className="space-y-2 text-xs text-[var(--muted)]">
            <li>â€¢ A binary name, a version command and documented ACP launch arguments.</li>
            <li>â€¢ A verified handshake at protocol version 1 before use.</li>
            <li>â€¢ Text-only prompts with streamed <code className="mono">agent_message_chunk</code> updates.</li>
            <li>â€¢ A clear failure when the CLI changes its interface.</li>
          </ul>
        </Card>
      </div>
    </>
  );
}
function SubagentForm({
  providers,
  onDone,
}: {
  providers: { id: string; label: string }[];
  onDone: () => void;
}) {
  const [name, setName] = useState("");
  const [role, setRole] = useState("reviewer");
  const [providerId, setProviderId] = useState(providers[0]?.id ?? "");
  const [modelId, setModelId] = useState("");
  const [systemPrompt, setSystemPrompt] = useState("");
  const models = useQuery({
    queryKey: ["provider-models", providerId],
    queryFn: () => api.providerModels(providerId),
    enabled: Boolean(providerId),
  });
  useEffect(() => {
    setModelId((current) => current || models.data?.[0]?.model_id || "");
  }, [models.data]);
  const create = useMutation({
    mutationFn: () =>
      api.subagentCreate({
        name,
        role,
        providerId,
        modelId,
        systemPrompt: systemPrompt || null,
      }),
    onSuccess: () => {
      toast.success("Sub-agent added");
      onDone();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  if (providers.length === 0) {
    return (
      <p className="text-sm text-[var(--muted)]">
        Add an AI provider and load its models before creating a sub-agent.
      </p>
    );
  }

  return (
    <div className="space-y-3">
      <div className="grid gap-3 md:grid-cols-2">
        <Field label="Name">
          <Input value={name} onChange={(event) => setName(event.target.value)} placeholder="Reviewer" />
        </Field>
        <Field label="Role" hint="A short label used in the task and chat UI">
          <Input value={role} onChange={(event) => setRole(event.target.value)} placeholder="reviewer" />
        </Field>
        <Field label="Provider">
          <Select
            value={providerId}
            onChange={(event) => {
              setProviderId(event.target.value);
              setModelId("");
            }}
          >
            {providers.map((provider) => (
              <option key={provider.id} value={provider.id}>
                {provider.label}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="Model">
          <Select value={modelId} onChange={(event) => setModelId(event.target.value)}>
            {(models.data ?? []).map((model) => (
              <option key={model.model_id} value={model.model_id}>
                {model.model_id}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <Field label="System prompt" hint="Optional specialist instruction prepended to this sub-agent call">
        <Textarea
          rows={3}
          value={systemPrompt}
          onChange={(event) => setSystemPrompt(event.target.value)}
          placeholder="You review Laravel-to-Rust conversions for correctness and missing validation."
        />
      </Field>
      <ErrorBox error={models.error ?? create.error} />
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button
          busy={create.isPending}
          disabled={!name.trim() || !providerId || !modelId}
          onClick={() => create.mutate()}
        >
          Add sub-agent
        </Button>
      </div>
    </div>
  );
}
