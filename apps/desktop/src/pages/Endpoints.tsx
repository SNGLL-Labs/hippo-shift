import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, PlayCircle, RefreshCw, ScanSearch } from "lucide-react";
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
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
  Select,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import { useAppStore } from "../stores/app";
import {
  api,
  type ApiEndpoint,
  type EndpointBatchResult,
  type EndpointTestResult,
} from "../lib/ipc";

function methodTone(method: string) {
  switch (method.toUpperCase()) {
    case "GET":
      return "ok" as const;
    case "POST":
      return "info" as const;
    case "PUT":
    case "PATCH":
      return "warn" as const;
    case "DELETE":
      return "bad" as const;
    default:
      return "neutral" as const;
  }
}

function parseParams(endpoint: ApiEndpoint | null): string[] {
  if (!endpoint) return [];
  try {
    const parsed = JSON.parse(endpoint.params_json) as unknown;
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
  } catch {
    return [];
  }
}

export default function Endpoints() {
  const queryClient = useQueryClient();
  const { projectId: globalProjectId, projects } = useSelectedProject();
  const setSelectedProjectId = useAppStore((state) => state.setSelectedProjectId);
  const [localProjectId, setLocalProjectId] = useState<string | null>(null);
  const projectId = localProjectId ?? globalProjectId;
  const activeProject = projects.find((project) => project.id === projectId) ?? null;
  const [search, setSearch] = useState("");
  const [showInactive, setShowInactive] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [baseUrl, setBaseUrl] = useState("http://127.0.0.1:8000");
  const [paramValues, setParamValues] = useState<Record<string, string>>({});
  const [queryJson, setQueryJson] = useState("{}");
  const [bodyJson, setBodyJson] = useState("{}");
  const [authProfileId, setAuthProfileId] = useState("");
  const [profileName, setProfileName] = useState("");
  const [profileSecret, setProfileSecret] = useState("");
  const [profileHeader, setProfileHeader] = useState("Authorization");
  const [profileScheme, setProfileScheme] = useState("Bearer");
  const [batchResults, setBatchResults] = useState<EndpointBatchResult[] | null>(null);
  const [result, setResult] = useState<EndpointTestResult | null>(null);

  const endpoints = useQuery({
    queryKey: ["api-endpoints", projectId, showInactive],
    queryFn: () => api.endpointsList(projectId ?? "", !showInactive),
    enabled: projectId !== null,
  });

  const selected =
    endpoints.data?.find((endpoint) => endpoint.id === selectedId) ?? endpoints.data?.[0] ?? null;
  const params = useMemo(() => parseParams(selected), [selected]);

  const profiles = useQuery({
    queryKey: ["api-auth-profiles", projectId],
    queryFn: () => api.endpointAuthProfiles(projectId ?? ""),
    enabled: projectId !== null,
  });

  const runs = useQuery({
    queryKey: ["endpoint-runs", selected?.id],
    queryFn: () => api.endpointTestRuns(selected?.id ?? ""),
    enabled: Boolean(selected?.id),
  });

  const scan = useMutation({
    mutationFn: (input: { projectId: string; force: boolean }) =>
      api.endpointsScan(input.projectId, input.force),
    onSuccess: (view, input) => {
      toast.success(
        view.unchanged
          ? "No changes since the last scan"
          : `Scanned ${view.endpoints.length} endpoints`,
      );
      void queryClient.invalidateQueries({ queryKey: ["api-endpoints", input.projectId] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const importProject = useMutation({
    mutationFn: async () => {
      const directory = await api.pickDirectory();
      if (!directory) return null;
      return api.projectAdd(directory);
    },
    onSuccess: (added) => {
      if (!added) return;
      setLocalProjectId(added.id);
      setSelectedProjectId(added.id);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      toast.success(`Imported ${added.name}; scanning its endpoints…`);
      scan.mutate({ projectId: added.id, force: true });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const test = useMutation({
    mutationFn: () => {
      if (!selected) throw new Error("Select an endpoint first");
      return api.endpointTestRun({
        endpointId: selected.id,
        baseUrl,
        pathParamsJson: JSON.stringify(paramValues),
        queryJson,
        bodyJson: ["GET", "DELETE", "HEAD"].includes(selected.method.toUpperCase())
          ? undefined
          : bodyJson,
        authProfileId: authProfileId || undefined,
      });
    },
    onSuccess: (outcome) => {
      setResult(outcome);
      toast.success(`HTTP ${outcome.status ?? "error"} in ${outcome.duration_ms} ms`);
      void queryClient.invalidateQueries({ queryKey: ["endpoint-runs", selected?.id] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const saveProfile = useMutation({
    mutationFn: () =>
      api.endpointAuthProfileSave({
        projectId: projectId ?? "",
        name: profileName,
        secret: profileSecret,
        headerName: profileHeader,
        scheme: profileScheme,
      }),
    onSuccess: (profile) => {
      setAuthProfileId(profile.id);
      setProfileSecret("");
      toast.success("Auth profile saved to keyring");
      void queryClient.invalidateQueries({ queryKey: ["api-auth-profiles", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const deleteProfile = useMutation({
    mutationFn: (id: string) => api.endpointAuthProfileDelete(id),
    onSuccess: () => {
      toast.success("Auth profile deleted");
      void queryClient.invalidateQueries({ queryKey: ["api-auth-profiles", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const batchSmoke = useMutation({
    mutationFn: () => {
      if (!window.confirm("Run a smoke test against every active GET endpoint?")) {
        throw new Error("cancelled");
      }
      return api.endpointBatchSmoke(projectId ?? "", baseUrl, authProfileId || undefined);
    },
    onSuccess: (results) => {
      setBatchResults(results);
      const failed = results.filter((result) => result.error || (result.status ?? 500) >= 400).length;
      toast.success(
        failed ? `Smoke finished with ${failed} failure(s)` : `Smoke passed (${results.length} GETs)`,
      );
      void queryClient.invalidateQueries({ queryKey: ["endpoint-runs"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const exportOpenApi = useMutation({
    mutationFn: () => api.endpointsExportOpenApi(projectId ?? ""),
    onSuccess: (json) => {
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = "openapi.json";
      link.click();
      URL.revokeObjectURL(url);
      toast.success("OpenAPI exported");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return (endpoints.data ?? []).filter(
      (endpoint) =>
        !needle ||
        endpoint.path.toLowerCase().includes(needle) ||
        endpoint.method.toLowerCase().includes(needle) ||
        (endpoint.handler ?? "").toLowerCase().includes(needle),
    );
  }, [endpoints.data, search]);

  if (!projectId) {
    return (
      <>
        <PageHeader
          title="API Explorer"
          description="Routes extracted from the Laravel project, stored locally and testable in place."
        />
        <Empty
          title="Import a project to scan its endpoints"
          hint="Pick the Laravel folder below (or in Projects) to extract every route into the local catalog and test it here."
          action={
            <div className="mt-2 flex flex-wrap items-center gap-3">
              <Button onClick={() => importProject.mutate()} busy={importProject.isPending}>
                <FolderPlus className="h-4 w-4" /> Import project & scan
              </Button>
              <Link to="/projects" className="text-sm text-[var(--accent)] hover:underline">
                Go to Projects
              </Link>
            </div>
          }
        />
        <ErrorBox error={importProject.error} />
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="API Explorer"
        description="Scan routes from code into the local catalog, rescan when routes change, and send test requests without leaving the app."
        actions={
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              variant="subtle"
              onClick={() => scan.mutate({ projectId: projectId ?? "", force: false })}
              busy={scan.isPending}
            >
              <ScanSearch className="h-3.5 w-3.5" /> Scan
            </Button>
            <Button
              size="sm"
              onClick={() => scan.mutate({ projectId: projectId ?? "", force: true })}
              busy={scan.isPending}
            >
              <RefreshCw className="h-3.5 w-3.5" /> Rescan
            </Button>
          </div>
        }
      />

      <ErrorBox error={endpoints.error ?? scan.error ?? importProject.error ?? test.error} />

      <div className="mb-4 grid gap-3 lg:grid-cols-2">
        <Card
          title="Project"
          subtitle="Choose the Laravel project whose endpoints this explorer will scan and test."
          actions={
            <Button
              size="sm"
              onClick={() => importProject.mutate()}
              busy={importProject.isPending}
            >
              <FolderPlus className="h-3.5 w-3.5" /> Import project & scan
            </Button>
          }
        >
          <Field label="Project to explore">
            <Select
              value={projectId ?? ""}
              onChange={(event) => {
                const next = event.target.value || null;
                setLocalProjectId(next);
                setSelectedProjectId(next);
                setSelectedId(null);
                setResult(null);
                setBatchResults(null);
              }}
            >
              <option value="">Select a project…</option>
              {projects.map((project) => (
                <option key={project.id} value={project.id}>
                  {project.name}
                </option>
              ))}
            </Select>
          </Field>
          {activeProject ? (
            <p className="mono mt-2 break-all text-[11px] text-[var(--muted)]">
              {activeProject.resolved_path}
              {activeProject.laravel_version ? ` · Laravel ${activeProject.laravel_version}` : ""}
            </p>
          ) : (
            <p className="mt-2 text-xs text-[var(--muted)]">
              No project imported yet. Use *Import project & scan* and pick the folder that
              contains `composer.json`.
            </p>
          )}
        </Card>

        <Card
          title="Guide — what is this?"
          subtitle="How the API Explorer works, in order."
        >
          <ol className="list-decimal space-y-1.5 pl-5 text-xs leading-relaxed text-[var(--muted)]">
            <li>
              <strong className="text-[var(--ink)]">Import or select a project.</strong> The
              folder must be a Laravel app (it contains `composer.json`). Importing selects it
              here and scans automatically.
            </li>
            <li>
              <strong className="text-[var(--ink)]">Scan.</strong> Hippo reads `routes/*.php`
              (including groups and `resource` routes) and stores every endpoint in the local
              SQLite catalog with method, path, handler and source line.
            </li>
            <li>
              <strong className="text-[var(--ink)]">Rescan.</strong> If the project tree hash
              did not change, Scan reuses the catalog; Rescan forces a fresh pass. Routes that
              disappear stay as *stale* instead of being deleted.
            </li>
            <li>
              <strong className="text-[var(--ink)]">Test.</strong> Pick an endpoint, set the
              base URL (https, or http on loopback), fill path params/query/body — the body
              example comes from the controller’s `FormRequest` rules — optionally attach an
              auth profile, and send. Every run is saved to the history below.
            </li>
            <li>
              <strong className="text-[var(--ink)]">Smoke & OpenAPI.</strong> *Smoke GETs*
              exercises every active GET; *Export OpenAPI* downloads an OpenAPI 3 document
              built from the catalog.
            </li>
          </ol>
        </Card>
      </div>

      <Card
        title="Catalog"
        subtitle="Persisted in local SQLite. Rescan reuses the tree hash: unchanged projects are not rescanned unless you force it."
        actions={
          <div className="flex items-center gap-2">
            <label className="flex items-center gap-1.5 text-[11px] text-[var(--muted)]">
              <input
                type="checkbox"
                checked={showInactive}
                onChange={(event) => setShowInactive(event.target.checked)}
              />
              Show inactive
            </label>
            <Badge tone="neutral">{filtered.length} endpoints</Badge>
            <Button
              size="sm"
              variant="subtle"
              onClick={() => batchSmoke.mutate()}
              busy={batchSmoke.isPending}
              disabled={filtered.length === 0}
            >
              Smoke GETs
            </Button>
            <Button
              size="sm"
              variant="subtle"
              onClick={() => exportOpenApi.mutate()}
              busy={exportOpenApi.isPending}
              disabled={filtered.length === 0}
            >
              Export OpenAPI
            </Button>
          </div>
        }
      >
        <Field label="Filter">
          <Input
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder="route, method or handler…"
          />
        </Field>
        <div className="mt-3">
          {endpoints.isLoading ? (
            <Spinner label="Loading catalog" />
          ) : filtered.length === 0 ? (
            <Empty
              title="No endpoints yet"
              hint="Run a scan to extract routes from routes/*.php into the local catalog."
              action={
                <Button size="sm" className="mt-2" onClick={() => scan.mutate({ projectId: projectId ?? "", force: true })} busy={scan.isPending}>
                  Scan now
                </Button>
              }
            />
          ) : (
            <Table head={["Method", "Path", "Handler", "Source", "State"]}>
              {filtered.map((endpoint) => (
                <tr
                  key={endpoint.id}
                  className={selected?.id === endpoint.id ? "bg-[var(--accent-soft)]/40" : ""}
                >
                  <Td>
                    <button
                      type="button"
                      className="text-left"
                      onClick={() => {
                        setSelectedId(endpoint.id);
                        setResult(null);
                      }}
                    >
                      <Badge tone={methodTone(endpoint.method)}>{endpoint.method}</Badge>
                    </button>
                  </Td>
                  <Td className="mono max-w-[360px] truncate text-xs">{endpoint.path}</Td>
                  <Td className="mono max-w-[220px] truncate text-[11px] text-[var(--muted)]">
                    {endpoint.handler ?? "—"}
                  </Td>
                  <Td className="text-[11px] text-[var(--muted)]">
                    {endpoint.source}:{endpoint.line}
                  </Td>
                  <Td>
                    {endpoint.is_active ? (
                      <Badge tone="ok">active</Badge>
                    ) : (
                      <Badge tone="neutral">stale</Badge>
                    )}
                  </Td>
                </tr>
              ))}
            </Table>
          )}
        </div>
        {batchResults?.length ? (
          <div className="mt-4">
            <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
              Smoke results
            </p>
            <Table head={["Path", "Status", "Duration", "Error"]}>
              {batchResults.map((item) => (
                <tr key={item.endpoint_id}>
                  <Td className="mono max-w-[320px] truncate text-xs">{item.path}</Td>
                  <Td>{item.status ?? "—"}</Td>
                  <Td className="text-xs">{item.duration_ms} ms</Td>
                  <Td className="max-w-[260px] truncate text-[11px] text-[var(--bad)]">
                    {item.error ?? "—"}
                  </Td>
                </tr>
              ))}
            </Table>
          </div>
        ) : null}
      </Card>

      {selected ? (
        <Card
          title={`${selected.method} ${selected.path}`}
          subtitle={`${selected.handler ?? "No handler"} · ${selected.source}:${selected.line}`}
          actions={
            <Button size="sm" onClick={() => test.mutate()} busy={test.isPending}>
              <PlayCircle className="h-3.5 w-3.5" /> Send request
            </Button>
          }
        >
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Base URL" hint="https, or http on loopback">
              <Input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} />
            </Field>
            <Field label="Auth profile" hint="Secrets live in the OS keyring">
              <Select value={authProfileId} onChange={(event) => setAuthProfileId(event.target.value)}>
                <option value="">None</option>
                {(profiles.data ?? []).map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name} ({profile.header_name}: {profile.scheme || "raw"})
                  </option>
                ))}
              </Select>
            </Field>
          </div>
          <div className="mt-3 grid gap-3 rounded-md border border-[var(--edge)] p-3 sm:grid-cols-2">
            <Field label="New profile name">
              <Input value={profileName} onChange={(event) => setProfileName(event.target.value)} />
            </Field>
            <Field label="Secret" hint="Stored only in keyring">
              <Input
                type="password"
                value={profileSecret}
                onChange={(event) => setProfileSecret(event.target.value)}
              />
            </Field>
            <Field label="Header">
              <Input value={profileHeader} onChange={(event) => setProfileHeader(event.target.value)} />
            </Field>
            <Field label="Scheme">
              <Select value={profileScheme} onChange={(event) => setProfileScheme(event.target.value)}>
                <option value="Bearer">Bearer</option>
                <option value="">Raw value</option>
                <option value="ApiKey">ApiKey</option>
              </Select>
            </Field>
            <div className="flex items-end gap-2 sm:col-span-2">
              <Button
                size="sm"
                variant="subtle"
                onClick={() => saveProfile.mutate()}
                busy={saveProfile.isPending}
                disabled={!profileName.trim() || !profileSecret}
              >
                Save profile
              </Button>
              {profiles.data?.map((profile) => (
                <Button
                  key={profile.id}
                  size="sm"
                  variant="ghost"
                  onClick={() => deleteProfile.mutate(profile.id)}
                >
                  Delete {profile.name}
                </Button>
              ))}
            </div>
          </div>
          {params.length ? (
            <div className="mt-3 grid gap-3 sm:grid-cols-2">
              {params.map((param) => (
                <Field key={param} label={`Path param: ${param}`}>
                  <Input
                    value={paramValues[param] ?? ""}
                    onChange={(event) =>
                      setParamValues({ ...paramValues, [param]: event.target.value })
                    }
                  />
                </Field>
              ))}
            </div>
          ) : null}
          <div className="mt-3 grid gap-3 lg:grid-cols-2">
            <Field label="Query JSON">
              <textarea
                className="mono h-24 w-full rounded-md border border-[var(--edge)] bg-[var(--surface)] p-2 text-xs"
                value={queryJson}
                onChange={(event) => setQueryJson(event.target.value)}
              />
            </Field>
            {!["GET", "DELETE", "HEAD"].includes(selected.method.toUpperCase()) ? (
              <Field label="Body JSON">
                {selected.body_schema_json ? (
                  <button
                    type="button"
                    className="mb-1 text-[11px] text-[var(--accent)] hover:underline"
                    onClick={() => {
                      try {
                        const schema = JSON.parse(selected.body_schema_json ?? "{}") as {
                          example?: unknown;
                        };
                        if (schema.example) {
                          setBodyJson(JSON.stringify(schema.example, null, 2));
                        }
                      } catch {
                        // Malformed stored schema: leave the editor untouched.
                      }
                    }}
                  >
                    Fill example from FormRequest rules
                  </button>
                ) : null}
                <textarea
                  className="mono h-24 w-full rounded-md border border-[var(--edge)] bg-[var(--surface)] p-2 text-xs"
                  value={bodyJson}
                  onChange={(event) => setBodyJson(event.target.value)}
                />
              </Field>
            ) : null}
          </div>
          {result ? (
            <div className="mt-3 space-y-2">
              <p className="text-xs text-[var(--muted)]">
                HTTP {result.status ?? "error"} · {result.duration_ms} ms
                {result.truncated ? " · body truncated at 1 MiB" : ""}
              </p>
              <pre className="mono max-h-72 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[11px]">
                {result.body_excerpt || "(empty body)"}
              </pre>
            </div>
          ) : null}
          {runs.data?.length ? (
            <div className="mt-4">
              <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                History
              </p>
              <Table head={["When", "Base", "Status", "Duration", "Error"]}>
                {runs.data.map((run) => (
                  <tr key={run.id}>
                    <Td className="text-[11px] text-[var(--muted)]">{formatDate(run.created_at)}</Td>
                    <Td className="mono max-w-[220px] truncate text-[11px]">{run.base_url}</Td>
                    <Td>{run.response_status ?? "—"}</Td>
                    <Td className="text-xs">{run.duration_ms ?? "—"} ms</Td>
                    <Td className="max-w-[260px] truncate text-[11px] text-[var(--bad)]">
                      {run.error ?? "—"}
                    </Td>
                  </tr>
                ))}
              </Table>
            </div>
          ) : null}
        </Card>
      ) : null}
    </>
  );
}
