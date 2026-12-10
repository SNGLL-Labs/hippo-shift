import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { KeyRound, Plug, Plus, Trash2 } from "lucide-react";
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
  Select,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { api, type Provider } from "../lib/ipc";

const KINDS = [
  ["openai", "OpenAI"],
  ["openrouter", "OpenRouter"],
  ["deepseek", "DeepSeek"],
  ["meta", "Meta AI (Model API)"],
  ["ollama", "Ollama (local)"],
  ["anthropic", "Anthropic"],
  ["gemini", "Google Gemini"],
  ["custom_openai", "Custom (OpenAI-compatible)"],
] as const;

const PURPOSES = [
  ["analysis", "Analysis"],
  ["planning", "Planning"],
  ["conversion", "Conversion"],
  ["repair", "Repair"],
  ["security_review", "Security review"],
  ["documentation", "Documentation"],
  ["git", "Git assistant"],
  ["chat", "Chat assistant"],
] as const;

export default function Providers() {
  const queryClient = useQueryClient();
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const [adding, setAdding] = useState(false);
  const [selected, setSelected] = useState<Provider | null>(null);

  const [kind, setKind] = useState<string>("openrouter");
  const [label, setLabel] = useState("OpenRouter");
  const [baseUrl, setBaseUrl] = useState("");
  const [apiKey, setApiKey] = useState("");

  const models = useQuery({
    queryKey: ["provider-models", selected?.id],
    queryFn: () => api.providerModels(selected?.id ?? ""),
    enabled: selected !== null,
  });

  const add = useMutation({
    mutationFn: () =>
      api.providerAdd(kind, label.trim() || kind, baseUrl || undefined, apiKey || undefined),
    onSuccess: () => {
      toast.success("Provider saved; the key is in the OS keychain");
      setAdding(false);
      setApiKey("");
      void queryClient.invalidateQueries({ queryKey: ["providers"] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const testDraft = useMutation({
    mutationFn: () =>
      api.providerTestDraft(kind, baseUrl || undefined, apiKey || undefined),
    onSuccess: (list) => {
      toast.success(`Connection works: ${list.length} models available`);
    },
  });

  const test = useMutation({
    mutationFn: (provider: Provider) => api.providerTest(provider.id),
    onSuccess: (list) => {
      toast.success(`Connection works: ${list.length} models available`);
      void queryClient.invalidateQueries({ queryKey: ["provider-models"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const setModel = useMutation({
    mutationFn: (input: { providerId: string; modelId: string; purpose: string }) =>
      api.providerSetModel(input.providerId, input.modelId, input.purpose),
    onSuccess: () => {
      toast.success("Model assigned");
      void queryClient.invalidateQueries({ queryKey: ["provider-models"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const remove = useMutation({
    mutationFn: (provider: Provider) => api.providerDelete(provider.id),
    onSuccess: () => {
      toast.success("Provider and key removed");
      if (selected) {
        setSelected(null);
      }
      void queryClient.invalidateQueries({ queryKey: ["providers"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  return (
    <>
      <PageHeader
        title="AI Providers"
        description="Direct provider APIs: OpenAI, OpenRouter, DeepSeek and Meta AI, plus local or custom endpoints. The first configured model for a purpose runs first; the next provider is the automatic fallback. Keys stay in the OS keychain."
        actions={
          <Button
            onClick={() => {
              testDraft.reset();
              setAdding(true);
            }}
          >
            <Plus className="h-4 w-4" /> Add provider
          </Button>
        }
      />

      <ErrorBox error={providers.error} />

      <div className="grid gap-4 xl:grid-cols-[1.2fr_1fr]">
        <Card title="Configured providers">
          {providers.isLoading ? <Spinner /> : null}
          {providers.data && providers.data.length === 0 ? (
            <Empty
              title="No providers"
              hint="Add OpenRouter, a direct provider, a local Ollama instance, or any OpenAI-compatible endpoint."
            />
          ) : (
            <ul className="space-y-2">
              {(providers.data ?? []).map((provider) => (
                <li
                  key={provider.id}
                  className={`rounded-lg border p-3 ${
                    selected?.id === provider.id
                      ? "border-[var(--accent)]"
                      : "border-[var(--edge)]"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <p className="text-sm font-medium">{provider.label}</p>
                      <p className="mono text-[11px] text-[var(--muted)]">
                        {provider.kind} · {provider.base_url}
                      </p>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <Badge tone={provider.credential_ref ? "ok" : "warn"}>
                        {provider.credential_ref ? (
                          <>
                            <KeyRound className="mr-1 h-3 w-3" /> key
                          </>
                        ) : (
                          "no key"
                        )}
                      </Badge>
                    </div>
                  </div>
                  <div className="mt-2 flex flex-wrap gap-1.5">
                    <Button
                      size="sm"
                      variant="subtle"
                      busy={test.isPending && test.variables?.id === provider.id}
                      onClick={() => test.mutate(provider)}
                    >
                      <Plug className="h-3.5 w-3.5" /> Test & load models
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setSelected(provider)}>
                      Models
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => remove.mutate(provider)}
                      aria-label={`Delete ${provider.label}`}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card
          title={selected ? `Models · ${selected.label}` : "Models"}
          subtitle="Assign a model per purpose. The planner, converter and reviewer can use different models."
        >
          {selected === null ? (
            <Empty title="Select a provider" hint="Test the connection first to load its models." />
          ) : models.isLoading ? (
            <Spinner />
          ) : (
            <ErrorBox error={models.error} />
          )}

          {selected !== null && models.data ? (
            models.data.length === 0 ? (
              <Empty
                title="No models loaded"
                hint="Run Test & load models to fetch the provider's model catalog."
              />
            ) : (
              <Table head={["Model", "Purpose", ""]}>
                {(models.data ?? []).map((model) => (
                  <tr key={model.id}>
                    <Td className="mono text-xs">{model.model_id}</Td>
                    <Td>
                      <Select
                        defaultValue={model.purpose}
                        onChange={(event) =>
                          setModel.mutate({
                            providerId: model.provider_id,
                            modelId: model.model_id,
                            purpose: event.target.value,
                          })
                        }
                      >
                        <option value="">any</option>
                        {PURPOSES.map(([value, text]) => (
                          <option key={value} value={value}>
                            {text}
                          </option>
                        ))}
                      </Select>
                    </Td>
                    <Td>
                      {model.purpose ? (
                        <Badge tone="ok">{model.purpose}</Badge>
                      ) : (
                        <Badge tone="neutral">unassigned</Badge>
                      )}
                    </Td>
                  </tr>
                ))}
              </Table>
            )
          ) : null}
        </Card>
      </div>

      <div className="mt-4">
        <Card
          title="Automatic fallback order"
          subtitle="Providers are tried in this order. A failed call moves to the next provider that has a model assigned to the same purpose."
        >
          {(providers.data ?? []).length === 0 ? (
            <Empty title="No fallback order yet" hint="Add at least two providers to get automatic failover." />
          ) : (
            <ol className="space-y-2 text-sm">
              {(providers.data ?? []).map((provider, index) => (
                <li key={provider.id} className="flex items-center gap-3 rounded-md border border-[var(--edge)] px-3 py-2">
                  <Badge tone={index === 0 ? "ok" : "neutral"}>{index + 1}</Badge>
                  <span className="font-medium">{provider.label}</span>
                  <span className="mono text-xs text-[var(--muted)]">{provider.base_url}</span>
                  {!provider.enabled ? <Badge tone="warn">disabled</Badge> : null}
                </li>
              ))}
            </ol>
          )}
          <p className="mt-3 text-xs text-[var(--muted)]">
            Sub-agents are separate: enable them in Agents &amp; CLI to configure specialist routes for multi-agent tasks.
          </p>
        </Card>
      </div>

      <Modal open={adding} title="Add AI provider" onClose={() => setAdding(false)}>
        <div className="space-y-3">
          <Field label="Provider">
            <Select
              value={kind}
              onChange={(event) => {
                setKind(event.target.value);
                const match = KINDS.find(([value]) => value === event.target.value);
                if (match) {
                  setLabel(match[1]);
                }
              }}
            >
              {KINDS.map(([value, text]) => (
                <option key={value} value={value}>
                  {text}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Label">
            <Input value={label} onChange={(event) => setLabel(event.target.value)} />
          </Field>
          <Field
            label="Base URL"
            hint="Leave empty to use the provider default. Required for custom OpenAI-compatible endpoints."
          >
            <Input
              value={baseUrl}
              onChange={(event) => setBaseUrl(event.target.value)}
              placeholder="https://..."
            />
          </Field>
          <Field
            label="API key"
            hint="Stored in the OS keychain. Not required for Ollama. Never logged."
          >
            <Input
              type="password"
              value={apiKey}
              onChange={(event) => setApiKey(event.target.value)}
              autoComplete="off"
            />
          </Field>
          <ErrorBox error={testDraft.error} />
          {testDraft.isSuccess ? (
            <p className="rounded-md border border-[var(--ok)]/40 bg-[var(--ok)]/10 px-3 py-2 text-xs text-[var(--ok)]">
              Connection works: {testDraft.data?.length ?? 0} models available.
            </p>
          ) : null}
          <div className="flex justify-end gap-2">
            <Button
              variant="ghost"
              busy={testDraft.isPending}
              onClick={() => testDraft.mutate()}
            >
              <Plug className="h-4 w-4" /> Test connection
            </Button>
            <Button variant="ghost" onClick={() => setAdding(false)}>
              Cancel
            </Button>
            <Button busy={add.isPending} onClick={() => add.mutate()}>
              Save provider
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
