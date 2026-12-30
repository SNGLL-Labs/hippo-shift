import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openSafeUrl } from "../lib/url";
import {
  ArrowDownToLine,
  Copy,
  Database,
  ExternalLink,
  RefreshCw,
  RotateCcw,
  Server,
  Square,
  Trash2,
  Wrench,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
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
import { formatDate } from "../lib/format";
import { api, approveScope, type DatabaseInstance, type LocalServiceView, type LocalUpdateCheck } from "../lib/ipc";

function stateTone(state: string) {
  if (state === "running") return "ok" as const;
  if (state === "starting" || state === "restarting" || state === "stopping") return "warn" as const;
  if (state === "error") return "bad" as const;
  if (state === "installing" || state === "updating") return "info" as const;
  return "neutral" as const;
}

function runtimeState(view: LocalServiceView) {
  return view.status?.state ?? view.service.state;
}

export default function StudioLocalServices() {
  const queryClient = useQueryClient();
  const services = useQuery({
    queryKey: ["local", "services"],
    queryFn: api.localServices,
    refetchInterval: 2000,
  });
  const adapters = useQuery({ queryKey: ["local", "adapters"], queryFn: api.localAdapters });
  const [installOpen, setInstallOpen] = useState(false);
  const [adapterId, setAdapterId] = useState("caddy");
  const [version, setVersion] = useState("");
  const [port, setPort] = useState("8080");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [portDraft, setPortDraft] = useState("");
  const [checks, setChecks] = useState<Record<string, LocalUpdateCheck>>({});

  const selected = useMemo(
    () => services.data?.find((row) => row.service.id === selectedId) ?? null,
    [services.data, selectedId],
  );

  useEffect(() => {
    if (selected) setPortDraft(String(selected.service.port));
  }, [selected]);

  const catalog = useQuery({
    queryKey: ["local", "catalog", adapterId],
    queryFn: () => api.localCatalog(adapterId),
    enabled: installOpen,
  });

  const installable = (catalog.data ?? []).filter((row) => row.asset_url && row.checksums_url);

  useEffect(() => {
    if (installOpen && installable.length && !installable.some((row) => row.version === version)) {
      setVersion(installable[0].version);
    }
  }, [installOpen, installable, version]);

  const logs = useQuery({
    queryKey: ["local", "logs", selectedId],
    queryFn: () => api.localServiceLogs(selectedId!),
    enabled: Boolean(selectedId),
    refetchInterval: 1500,
  });

  const refresh = () => void queryClient.invalidateQueries({ queryKey: ["local"] });
  const fail = (error: Error) => toast.error(error.message);

  const install = useMutation({
    mutationFn: () => api.localServiceInstall(adapterId, version, Number(port)),
    onSuccess: (view) => {
      toast.success(`${view.service.name} ${view.service.active_version} installed`);
      setInstallOpen(false);
      setSelectedId(view.service.id);
      refresh();
    },
    onError: fail,
  });

  const start = useMutation({
    mutationFn: (id: string) => api.localServiceStart(id),
    onSuccess: refresh,
    onError: fail,
  });
  const stop = useMutation({
    mutationFn: (id: string) => api.localServiceStop(id),
    onSuccess: refresh,
    onError: fail,
  });
  const restart = useMutation({
    mutationFn: (id: string) => api.localServiceRestart(id),
    onSuccess: refresh,
    onError: fail,
  });
  const applyPort = useMutation({
    mutationFn: ({ id, value }: { id: string; value: number }) =>
      api.localServiceSetPort(id, value),
    onSuccess: () => {
      toast.success("Port updated");
      refresh();
    },
    onError: fail,
  });
  const check = useMutation({
    mutationFn: (id: string) => api.localServiceCheckUpdates(id),
    onSuccess: (result, id) => {
      setChecks((current) => ({ ...current, [id]: result }));
      toast.info(
        result.available
          ? `Version ${result.latest} is available`
          : "The installed version is up to date",
      );
      refresh();
    },
    onError: fail,
  });
  const update = useMutation({
    mutationFn: ({ id, version }: { id: string; version: string }) =>
      api.localServiceUpdate(id, version),
    onSuccess: (view) => {
      toast.success(`Updated to ${view.service.active_version}`);
      refresh();
    },
    onError: fail,
  });
  const rollback = useMutation({
    mutationFn: (id: string) => api.localServiceRollback(id),
    onSuccess: (view) => {
      toast.success(`Rolled back to ${view.service.active_version}`);
      refresh();
    },
    onError: fail,
  });
  const uninstallVersion = useMutation({
    mutationFn: ({ id, version }: { id: string; version: string }) =>
      api.localServiceUninstallVersion(id, version),
    onSuccess: () => {
      toast.success("Version removed");
      refresh();
    },
    onError: fail,
  });
  const removeService = useMutation({
    mutationFn: (id: string) => api.localServiceDelete(id),
    onSuccess: () => {
      toast.success("Service removed (files kept)");
      setSelectedId(null);
      refresh();
    },
    onError: fail,
  });

  const selectedCheck = selected ? checks[selected.service.id] : undefined;
  const latest =
    selectedCheck?.latest ?? selected?.service.latest_version ?? undefined;
  const updateAvailable =
    selectedCheck?.available ??
    (latest && selected?.service.active_version
      ? latest !== selected.service.active_version
      : false);

  return (
    <>
      <PageHeader
        title="Studio Local · Services"
        description="Real services on your machine: install a verified release, run it, change its port, check for updates and roll back."
        actions={
          <div className="flex gap-2">
            <Button variant="ghost" onClick={() => services.refetch()} busy={services.isFetching}>
              <RefreshCw className="h-4 w-4" /> Refresh
            </Button>
            <Button onClick={() => setInstallOpen(true)}>
              <Server className="h-4 w-4" /> Install service
            </Button>
          </div>
        }
      />

      <ErrorBox error={services.error} />
      {services.isLoading ? <Spinner /> : null}
      {services.data?.length === 0 ? (
        <Empty
          title="No local services yet"
          hint="Install Caddy to serve local projects over HTTP(S). RustFS and Silo are prepared as adapters in the next phase."
        />
      ) : null}

      {services.data?.length ? (
        <Table head={["Service", "State", "Version", "Port", "Actions"]} empty={false}>
          {services.data.map((view) => {
            const state = runtimeState(view);
            return (
              <tr key={view.service.id}>
                <Td>
                  <button
                    className="text-left font-medium hover:text-[var(--accent)]"
                    onClick={() => setSelectedId(view.service.id)}
                  >
                    {view.service.name}
                  </button>
                  <p className="mono text-[11px] text-[var(--muted)]">{view.service.data_path}</p>
                </Td>
                <Td>
                  <Badge tone={stateTone(state)}>{state}</Badge>
                  {view.status?.pid ? (
                    <p className="mt-1 text-[11px] text-[var(--muted)]">pid {view.status.pid}</p>
                  ) : null}
                </Td>
                <Td className="mono text-xs">
                  {view.service.active_version ?? "—"}
                  {view.service.latest_version && view.service.latest_version !== view.service.active_version ? (
                    <p className="text-[11px] text-[var(--warn)]">
                      {view.service.latest_version} available
                    </p>
                  ) : null}
                </Td>
                <Td className="mono text-xs">{view.service.port}</Td>
                <Td>
                  <div className="flex flex-wrap gap-1">
                    {state === "running" || state === "starting" || state === "restarting" ? (
                      <>
                        <Button size="sm" variant="ghost" onClick={() => stop.mutate(view.service.id)} busy={stop.isPending}>
                          <Square className="h-3.5 w-3.5" /> Stop
                        </Button>
                        <Button size="sm" variant="ghost" onClick={() => restart.mutate(view.service.id)} busy={restart.isPending}>
                          <RotateCcw className="h-3.5 w-3.5" /> Restart
                        </Button>
                      </>
                    ) : (
                      <Button size="sm" variant="subtle" onClick={() => start.mutate(view.service.id)} busy={start.isPending}>
                        Start
                      </Button>
                    )}
                    <Button size="sm" variant="ghost" onClick={() => check.mutate(view.service.id)} busy={check.isPending}>
                      Check updates
                    </Button>
                  </div>
                </Td>
              </tr>
            );
          })}
        </Table>
      ) : null}

      <Modal open={installOpen} title="Install local service" onClose={() => setInstallOpen(false)}>
        <div className="space-y-3">
          <Field label="Service">
            <Select
              value={adapterId}
              onChange={(event) => {
                setAdapterId(event.target.value);
                setVersion("");
              }}
            >
              {(adapters.data ?? []).map((adapter) => (
                <option key={adapter.id} value={adapter.id}>
                  {adapter.label}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Version" hint="Stable releases only; the asset and SHA-256 are verified before extraction.">
            {catalog.isLoading ? (
              <Spinner />
            ) : installable.length ? (
              <Select value={version} onChange={(event) => setVersion(event.target.value)}>
                {installable.map((row) => (
                  <option key={row.version} value={row.version}>
                    {row.version} {row.prerelease ? "(prerelease)" : ""}
                  </option>
                ))}
              </Select>
            ) : (
              <p className="text-xs text-[var(--warn)]">
                No verified binary for this platform in the catalog. RustFS/Silo adapters are completed in the next phase.
              </p>
            )}
          </Field>
          <Field label="Port" hint="Caddy also uses the next port for its local admin API.">
            <Input value={port} onChange={(event) => setPort(event.target.value)} inputMode="numeric" />
          </Field>
          <ErrorBox error={install.error ?? catalog.error} />
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setInstallOpen(false)}>
              Cancel
            </Button>
            <Button
              onClick={() => install.mutate()}
              busy={install.isPending}
              disabled={!version || !installable.length}
            >
              <ArrowDownToLine className="h-4 w-4" /> Install
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        open={selected !== null}
        title={selected ? `${selected.service.name} · ${selected.service.active_version ?? ""}` : "Service"}
        onClose={() => setSelectedId(null)}
      >
        {selected ? (
          <div className="max-h-[75vh] space-y-4 overflow-y-auto pr-1">
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={stateTone(runtimeState(selected))}>{runtimeState(selected)}</Badge>
              {selected.status?.pid ? <span className="mono text-xs">pid {selected.status.pid}</span> : null}
              <span className="text-xs text-[var(--muted)]">{selected.service.adapter}</span>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Port">
                <div className="flex gap-2">
                  <Input
                    value={portDraft}
                    onChange={(event) => setPortDraft(event.target.value)}
                    inputMode="numeric"
                  />
                  <Button
                    variant="ghost"
                    onClick={() =>
                      applyPort.mutate({
                        id: selected.service.id,
                        value: Number(portDraft),
                      })
                    }
                    busy={applyPort.isPending}
                  >
                    Save
                  </Button>
                </div>
              </Field>
              <Field label="URL">
                <div className="flex items-center gap-2 text-sm">
                  <span className="mono truncate">http://127.0.0.1:{selected.service.port}</span>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => void openSafeUrl(`http://127.0.0.1:${selected.service.port}`)}
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                  </Button>
                </div>
              </Field>
            </div>

            <div className="rounded-md border border-[var(--edge)] p-3">
              <div className="flex flex-wrap items-center gap-2">
                <p className="text-sm font-medium">Updates</p>
                <Button size="sm" variant="ghost" onClick={() => check.mutate(selected.service.id)} busy={check.isPending}>
                  Check now
                </Button>
                {selected.service.last_checked ? (
                  <span className="text-[11px] text-[var(--muted)]">
                    last check {formatDate(selected.service.last_checked)}
                  </span>
                ) : null}
              </div>
              <p className="mt-1 text-xs text-[var(--muted)]">
                Active {selected.service.active_version ?? "—"} · latest {latest ?? "—"}
              </p>
              {updateAvailable && latest ? (
                <Button
                  className="mt-2"
                  size="sm"
                  onClick={() =>
                    update.mutate({ id: selected.service.id, version: latest })
                  }
                  busy={update.isPending}
                >
                  Update to {latest}
                </Button>
              ) : null}
            </div>

            <div>
              <p className="mb-2 text-sm font-medium">Installed versions</p>
              <ul className="space-y-1 text-xs">
                {selected.versions.map((row) => (
                  <li
                    key={row.id}
                    className="flex items-center gap-2 rounded border border-[var(--edge)] px-2 py-1.5"
                  >
                    <span className="mono flex-1">{row.version}</span>
                    <Badge tone={row.status === "active" ? "ok" : "neutral"}>{row.status}</Badge>
                    <span className="text-[var(--muted)]">{formatDate(row.installed_at)}</span>
                    {row.status !== "active" ? (
                      <button
                        className="p-1 text-[var(--muted)] hover:text-[var(--bad)]"
                        onClick={() =>
                          uninstallVersion.mutate({
                            id: selected.service.id,
                            version: row.version,
                          })
                        }
                        aria-label={`Uninstall ${row.version}`}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    ) : null}
                  </li>
                ))}
              </ul>
              <div className="mt-2 flex flex-wrap gap-2">
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => rollback.mutate(selected.service.id)}
                  busy={rollback.isPending}
                  disabled={selected.versions.filter((row) => row.status !== "active").length === 0}
                >
                  <RotateCcw className="h-3.5 w-3.5" /> Rollback
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    if (window.confirm("Remove this service record? Files are kept.")) {
                      removeService.mutate(selected.service.id);
                    }
                  }}
                  busy={removeService.isPending}
                >
                  <Wrench className="h-3.5 w-3.5" /> Remove service
                </Button>
              </div>
            </div>

            <div>
              <p className="mb-2 text-sm font-medium">Logs</p>
              <pre className="mono max-h-60 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-2 text-[11px]">
                {(logs.data ?? [])
                  .map((line) => `${line.stderr ? "!" : " "} ${line.line}`)
                  .join("\n") || "No output yet."}
              </pre>
            </div>
          </div>
        ) : null}
      </Modal>
      <DatabasesSection />
    </>
  );
}

function DatabasesSection() {
  const queryClient = useQueryClient();
  const query = useQuery({ queryKey: ["databases"], queryFn: api.databaseInstances, refetchInterval: 4000 });
  const engines = useQuery({ queryKey: ["database-engines"], queryFn: api.databaseEngines });
  const [open, setOpen] = useState(false);
  const [engine, setEngine] = useState("postgres");
  const [version, setVersion] = useState("17");
  const [port, setPort] = useState("5432");
  const [databaseName, setDatabaseName] = useState("app");
  const [username, setUsername] = useState("app");
  const [password, setPassword] = useState("");
  const versions = useQuery({
    queryKey: ["database-versions", engine],
    queryFn: () => api.databaseVersions(engine),
    enabled: open,
  });
  useEffect(() => {
    if (!versions.data?.length) return;
    if (!versions.data.includes(version)) setVersion(versions.data[0]);
  }, [versions.data, version]);
  const refresh = () => void queryClient.invalidateQueries({ queryKey: ["databases"] });
  const create = useMutation({
    mutationFn: () =>
      api.databaseCreate({
        engine,
        version,
        port: Number(port),
        databaseName,
        username,
        password: password || undefined,
      }),
    onSuccess: () => {
      toast.success("Database container started");
      setOpen(false);
      setPassword("");
      refresh();
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const action = useMutation({
    mutationFn: ({ id, value }: { id: string; value: "start" | "stop" }) =>
      api.databaseAction(id, value),
    onSuccess: refresh,
    onError: (error: Error) => toast.error(error.message),
  });
  const remove = useMutation({
    mutationFn: ({ id, dropData }: { id: string; dropData: boolean }) =>
      api.databaseDelete(id, dropData),
    onSuccess: () => {
      toast.success("Database container removed");
      refresh();
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const copy = async (row: DatabaseInstance) => {
    try {
      const secret = await api.databaseCredential(row.id);
      const scheme = row.engine === "postgres" ? "postgres" : row.engine === "mongo" ? "mongodb" : row.engine === "redis" || row.engine === "valkey" ? row.engine : "mysql";
      await navigator.clipboard.writeText(`${scheme}://${row.username}:${secret}@127.0.0.1:${row.port}/${row.database_name}`);
      toast.success("Connection string copied");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };
  const [usersRow, setUsersRow] = useState<DatabaseInstance | null>(null);
  const [newUser, setNewUser] = useState("");
  const [newUserPassword, setNewUserPassword] = useState("");
  const users = useQuery({
    queryKey: ["database-users", usersRow?.id],
    queryFn: () => api.databaseUsers(usersRow!.id),
    enabled: Boolean(usersRow),
  });
  const createUser = useMutation({
    mutationFn: () => api.databaseUserCreate(usersRow!.id, newUser, newUserPassword),
    onSuccess: () => {
      toast.success("Database user created");
      setNewUser("");
      setNewUserPassword("");
      void queryClient.invalidateQueries({ queryKey: ["database-users", usersRow?.id] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const [roleName, setRoleName] = useState("");
  const [grantUser, setGrantUser] = useState("");
  const rolesSupported = ["postgres", "mysql", "mariadb"].includes(usersRow?.engine ?? "");
  const roles = useQuery({
    queryKey: ["database-roles", usersRow?.id],
    queryFn: () => api.databaseRoles(usersRow!.id),
    enabled: Boolean(usersRow) && rolesSupported,
  });
  const grantRole = useMutation({
    mutationFn: async (grant: boolean) => {
      const scope = await api.databaseRoleGrantScope(usersRow!.id, grantUser, roleName, grant);
      const approval = await approveScope("database_role_grant", scope);
      return api.databaseRoleGrant(usersRow!.id, grantUser, roleName, grant, approval.id);
    },
    onSuccess: (_data, grant) => {
      toast.success(grant ? "Role granted" : "Role revoked");
      void queryClient.invalidateQueries({ queryKey: ["database-roles", usersRow?.id] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const [schemaRow, setSchemaRow] = useState<DatabaseInstance | null>(null);
  const [schemaName, setSchemaName] = useState("");
  const schemas = useQuery({
    queryKey: ["database-schemas", schemaRow?.id],
    queryFn: () => api.databaseSchemas(schemaRow!.id),
    enabled: Boolean(schemaRow),
  });
  const createSchema = useMutation({
    mutationFn: () => api.databaseSchemaCreate(schemaRow!.id, schemaName),
    onSuccess: () => {
      toast.success("Database created");
      setSchemaName("");
      void queryClient.invalidateQueries({ queryKey: ["database-schemas", schemaRow?.id] });
    },
    onError: (error: Error) => toast.error(error.message),
  });
  const restore = useMutation({
    mutationFn: async (id: string) => {
      const backups = await api.databaseBackups(id);
      if (!backups.length) throw new Error("Create a backup first");
      if (!window.confirm(`Restore ${backups[0].name} and recreate the database? This destroys current data.`)) {
        throw new Error("cancelled");
      }
      return api.databaseRestore(id, backups[0].path, true);
    },
    onSuccess: () => toast.success("Backup restored"),
    onError: (error: Error) => toast.error(error.message),
  });  const backup = useMutation({
    mutationFn: (id: string) => api.databaseBackup(id),
    onSuccess: (info) => toast.success(`Backup written to ${info.path}`),
    onError: (error: Error) => toast.error(error.message),
  });
  const defaultPort = (id: string) => {
    if (id === "postgres") return "5432";
    if (id === "mongo") return "27017";
    if (id === "redis" || id === "valkey") return "6379";
    return "3306";
  };
  return (
    <div className="mt-6">
      <div className="mb-3 flex items-end justify-between gap-3">
        <div>
          <h2 className="flex items-center gap-2 text-base font-semibold"><Database className="h-4 w-4" /> Databases</h2>
          <p className="text-xs text-[var(--muted)]">Docker-backed PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey with real container state.</p>
        </div>
        <div className="flex gap-2">
          <Button variant="ghost" onClick={() => query.refetch()} busy={query.isFetching}><RefreshCw className="h-4 w-4" /> Refresh</Button>
          <Button onClick={() => { setEngine("postgres"); setPort("5432"); setOpen(true); }}><Database className="h-4 w-4" /> New database</Button>
        </div>
      </div>
      <ErrorBox error={query.error} />
      {query.isLoading ? <Spinner /> : null}
      {query.data?.length === 0 ? <Empty title="No databases yet" hint="Create a local engine and choose its version. Docker must be running." /> : null}
      {query.data?.length ? (
        <Table head={["Engine", "State", "Port", "Database", "User", "Actions"]}>
          {query.data.map((row) => (
            <tr key={row.id}>
              <Td><p className="font-medium">{row.engine}</p><p className="mono text-[11px] text-[var(--muted)]">v{row.version} � {row.container_name}</p></Td>
              <Td><Badge tone={row.state === "running" ? "ok" : row.state === "missing" ? "bad" : "neutral"}>{row.state}</Badge></Td>
              <Td className="mono text-xs">{row.port}</Td>
              <Td className="mono text-xs">{row.database_name}</Td>
              <Td className="mono text-xs">{row.username}</Td>
              <Td>
                <div className="flex flex-wrap gap-1">
                  <Button size="sm" variant="ghost" onClick={() => copy(row)}><Copy className="h-3.5 w-3.5" /> Copy URL</Button>
                  {row.engine !== "redis" && row.engine !== "valkey" ? (
                    <Button size="sm" variant="ghost" onClick={() => setSchemaRow(row)}>Databases</Button>
                  ) : null}
                  {row.engine !== "redis" && row.engine !== "valkey" ? (
                    <Button size="sm" variant="ghost" onClick={() => setUsersRow(row)}>Users</Button>
                  ) : null}
                  {["postgres", "mysql", "mariadb"].includes(row.engine) ? (
                    <Button size="sm" variant="ghost" busy={backup.isPending} onClick={() => backup.mutate(row.id)}>Backup</Button>
                  ) : null}
                  {["postgres", "mysql", "mariadb"].includes(row.engine) ? (
                    <Button size="sm" variant="ghost" busy={restore.isPending} onClick={() => restore.mutate(row.id)}>Restore</Button>
                  ) : null}
                  {row.state === "running" ? (
                    <Button size="sm" variant="ghost" onClick={() => action.mutate({ id: row.id, value: "stop" })}><Square className="h-3.5 w-3.5" /> Stop</Button>
                  ) : (
                    <Button size="sm" variant="ghost" disabled={row.state === "missing"} onClick={() => action.mutate({ id: row.id, value: "start" })}>Start</Button>
                  )}
                  <Button size="sm" variant="ghost" onClick={() => {
                    if (window.confirm(`Remove ${row.engine} ${row.version}? Data is kept unless you choose to delete it in the database folder.`)) {
                      remove.mutate({ id: row.id, dropData: false });
                    }
                  }}><Trash2 className="h-3.5 w-3.5" /> Remove</Button>
                </div>
              </Td>
            </tr>
          ))}
        </Table>
      ) : null}
      <Modal open={open} title="New local database" onClose={() => setOpen(false)}>
        <div className="space-y-3">
          <Field label="Engine">
            <Select value={engine} onChange={(event) => {
              const value = event.target.value;
              setEngine(value);
              setPort(defaultPort(value));
            }}>
              {(engines.data ?? []).map((row) => <option key={row.id} value={row.id}>{row.label}</option>)}
            </Select>
          </Field>
          <Field label="Version" hint="Tags come from Docker Hub.">
            <Select value={version} onChange={(event) => setVersion(event.target.value)} disabled={versions.isLoading}>
              {(versions.data ?? []).map((tag) => <option key={tag} value={tag}>{tag}</option>)}
            </Select>
          </Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Port"><Input value={port} onChange={(event) => setPort(event.target.value)} /></Field>
            <Field label="Database"><Input value={databaseName} onChange={(event) => setDatabaseName(event.target.value)} /></Field>
            <Field label="User"><Input value={username} onChange={(event) => setUsername(event.target.value)} /></Field>
            <Field label="Password" hint="Empty generates a random password."><Input type="password" value={password} onChange={(event) => setPassword(event.target.value)} /></Field>
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setOpen(false)}>Cancel</Button>
            <Button busy={create.isPending} onClick={() => create.mutate()}>Create database</Button>
          </div>
          <ErrorBox error={versions.error ?? create.error} />
        </div>
      </Modal>
      <Modal open={Boolean(schemaRow)} title={`${schemaRow?.engine ?? ""} databases`} onClose={() => setSchemaRow(null)}>
        <div className="space-y-3">
          {schemas.isLoading ? <Spinner /> : null}
          <ErrorBox error={schemas.error} />
          <ul className="mono max-h-56 space-y-1 overflow-auto text-xs">
            {(schemas.data ?? []).map((name) => <li key={name} className="rounded border border-[var(--edge)] px-2 py-1.5">{name}</li>)}
          </ul>
          <Field label="New database" hint="Letters, digits and underscore.">
            <Input value={schemaName} onChange={(event) => setSchemaName(event.target.value)} placeholder="new_database" />
          </Field>
          <div className="flex justify-end">
            <Button busy={createSchema.isPending} disabled={!schemaName.trim()} onClick={() => createSchema.mutate()}>Create database</Button>
          </div>
          <ErrorBox error={createSchema.error} />
        </div>
      </Modal>
      <Modal open={Boolean(usersRow)} title={`${usersRow?.engine ?? ""} users`} onClose={() => setUsersRow(null)}>
        <div className="space-y-3">
          {users.isLoading ? <Spinner /> : null}
          <ErrorBox error={users.error} />
          <ul className="mono max-h-56 space-y-1 overflow-auto text-xs">
            {(users.data ?? []).map((name) => <li key={name} className="rounded border border-[var(--edge)] px-2 py-1.5">{name}</li>)}
          </ul>
          <Field label="New user"><Input value={newUser} onChange={(event) => setNewUser(event.target.value)} /></Field>
          <Field label="Password" hint="At least 8 characters."><Input type="password" value={newUserPassword} onChange={(event) => setNewUserPassword(event.target.value)} /></Field>
          <div className="flex justify-end">
            <Button busy={createUser.isPending} disabled={!newUser.trim() || newUserPassword.length < 8} onClick={() => createUser.mutate()}>Create user</Button>
          </div>
          <ErrorBox error={createUser.error} />
          {rolesSupported ? (
            <div className="space-y-2 border-t border-[var(--edge)] pt-3">
              <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">Roles</p>
              {roles.isLoading ? <Spinner label="Reading roles" /> : null}
              <ErrorBox error={roles.error} />
              <ul className="mono max-h-40 space-y-1 overflow-auto text-xs">
                {(roles.data ?? []).map((name) => <li key={name} className="rounded border border-[var(--edge)] px-2 py-1.5">{name}</li>)}
              </ul>
              <Field label="Role name"><Input value={roleName} onChange={(event) => setRoleName(event.target.value)} /></Field>
              <Field label="Grant to user">
                <Select value={grantUser} onChange={(event) => setGrantUser(event.target.value)}>
                  <option value="">Select user…</option>
                  {(users.data ?? []).map((name) => <option key={name} value={name}>{name}</option>)}
                </Select>
              </Field>
              <div className="flex justify-end gap-2">
                <Button size="sm" variant="ghost" busy={grantRole.isPending} disabled={!roleName.trim() || !grantUser} onClick={() => grantRole.mutate(false)}>Revoke</Button>
                <Button size="sm" busy={grantRole.isPending} disabled={!roleName.trim() || !grantUser} onClick={() => grantRole.mutate(true)}>Grant role</Button>
              </div>
              <ErrorBox error={grantRole.error} />
            </div>
          ) : null}
        </div>
      </Modal>
    </div>
  );
}
