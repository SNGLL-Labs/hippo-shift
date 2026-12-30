import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FlaskConical, ListPlus, PlayCircle, ShieldCheck } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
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
  KeyValueList,
  Select,
  Spinner,
  Table,
  Td,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import {
  api,
  approveScope,
  type DatabaseArtifacts,
  type DatabaseConnectionTest,
  type DatabaseCutover,
  type DatabaseDataCopyReport,
  type DatabaseDataHashReport,
  type DatabaseManualObject,
  type DatabaseSchemaReport,
  type DatabaseValidation,
  type DatabaseWorktree,
} from "../lib/ipc";

type EndpointForm = {
  host: string;
  port: string;
  database: string;
  username: string;
  password: string;
};

const emptyForm = (port: string): EndpointForm => ({
  host: "127.0.0.1",
  port,
  database: "",
  username: "",
  password: "",
});

function severityTone(severity: string) {
  switch (severity) {
    case "blocker":
    case "high":
      return "bad" as const;
    case "medium":
      return "warn" as const;
    default:
      return "neutral" as const;
  }
}

export default function DatabasePort() {
  const queryClient = useQueryClient();
  const { projectId } = useSelectedProject();
  const [sourceForm, setSourceForm] = useState<EndpointForm>(emptyForm("3306"));
  const [targetForm, setTargetForm] = useState<EndpointForm>(emptyForm("5432"));
  const [targetVersion, setTargetVersion] = useState("18");
  const [test, setTest] = useState<DatabaseConnectionTest | null>(null);
  const [artifacts, setArtifacts] = useState<DatabaseArtifacts | null>(null);
  const [schemaValidation, setSchemaValidation] = useState<DatabaseValidation | null>(null);
  const [worktree, setWorktree] = useState<DatabaseWorktree | null>(null);
  const [dataCopy, setDataCopy] = useState<DatabaseDataCopyReport | null>(null);
  const [dataHash, setDataHash] = useState<DatabaseDataHashReport | null>(null);
  const [schemaReport, setSchemaReport] = useState<DatabaseSchemaReport | null>(null);
  const [appTests, setAppTests] = useState<DatabaseValidation | null>(null);
  const [cutover, setCutover] = useState<DatabaseCutover | null>(null);
  const [mysqlBase, setMysqlBase] = useState("http://127.0.0.1:8000");
  const [postgresBase, setPostgresBase] = useState("http://127.0.0.1:8001");
  const [scenarios, setScenarios] = useState("[]");
  const [replay, setReplay] = useState<string | null>(null);
  const [manualType, setManualType] = useState("view");
  const [manualName, setManualName] = useState("");
  const [manualSql, setManualSql] = useState("");
  const [manualResult, setManualResult] = useState<DatabaseManualObject | null>(null);
  const profiles = useQuery({ queryKey: ["database-profiles"], queryFn: api.databaseProfiles });
  const secretStore = useQuery({
    queryKey: ["database-secret-store"],
    queryFn: api.databaseSecretStoreStatus,
  });
  const endpoints = useQuery({
    queryKey: ["database-endpoints", projectId],
    queryFn: () => api.databaseEndpoints(projectId ?? ""),
    enabled: projectId !== null,
  });
  const analysis = useQuery({
    queryKey: ["database-analysis", projectId],
    queryFn: () => api.databaseAnalysisLatest(projectId ?? ""),
    enabled: projectId !== null,
  });
  const plan = useQuery({
    queryKey: ["database-plan", projectId],
    queryFn: () => api.databasePlanGet(projectId ?? ""),
    enabled: projectId !== null,
  });
  const manualObjects = useQuery({
    queryKey: ["database-manual-objects", plan.data?.run.id],
    queryFn: () => api.databaseManualObjects(plan.data?.run.id ?? ""),
    enabled: Boolean(plan.data?.run.id),
  });

  const source = useMemo(
    () => endpoints.data?.find((endpoint) => endpoint.role === "source" && endpoint.engine === "mysql"),
    [endpoints.data],
  );
  const target = useMemo(
    () => endpoints.data?.find((endpoint) => endpoint.role === "target" && endpoint.engine === "postgres"),
    [endpoints.data],
  );
  const findings = useQuery({
    queryKey: ["database-findings", analysis.data?.run.id],
    queryFn: () => api.databaseFindings(analysis.data?.run.id ?? ""),
    enabled: Boolean(analysis.data?.run.id),
  });

  useEffect(() => {
    if (profiles.data && !profiles.data.some((profile) => profile.version === targetVersion)) {
      setTargetVersion(profiles.data[0]?.version ?? "18");
    }
  }, [profiles.data, targetVersion]);

  const createEndpoint = useMutation({
    mutationFn: (role: "source" | "target") =>
      role === "source"
        ? api.databaseEndpointCreate({
            projectId: projectId ?? "",
            role: "source",
            engine: "mysql",
            host: sourceForm.host,
            port: Number(sourceForm.port),
            databaseName: sourceForm.database,
            username: sourceForm.username,
            sslMode: "prefer",
            password: sourceForm.password,
          })
        : api.databaseEndpointCreate({
            projectId: projectId ?? "",
            role: "target",
            engine: "postgres",
            host: targetForm.host,
            port: Number(targetForm.port),
            databaseName: targetForm.database,
            username: targetForm.username,
            sslMode: "prefer",
            password: targetForm.password,
          }),
    onSuccess: (endpoint) => {
      toast.success(`${titleCase(endpoint.role)} endpoint saved`);
      if (endpoint.role === "source") {
        setSourceForm((current) => ({ ...current, password: "" }));
      } else {
        setTargetForm((current) => ({ ...current, password: "" }));
      }
      void queryClient.invalidateQueries({ queryKey: ["database-endpoints", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const deleteEndpoint = useMutation({
    mutationFn: (id: string) => api.databaseEndpointDelete(id),
    onSuccess: () => {
      toast.success("Endpoint deleted");
      void queryClient.invalidateQueries({ queryKey: ["database-endpoints", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const testEndpoint = useMutation({
    mutationFn: (id: string) => api.databaseEndpointTest(projectId ?? "", id),
    onSuccess: (result) => {
      setTest(result);
      toast.success(result.target_profile ? `PostgreSQL ${result.target_profile} detected` : "Connection OK");
      void queryClient.invalidateQueries({ queryKey: ["database-endpoints", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const runAnalysis = useMutation({
    mutationFn: () =>
      api.databaseAnalysisRun(projectId ?? "", source?.id ?? "", targetVersion),
    onSuccess: (view) => {
      setArtifacts(null);
      toast.success(
        `${view.analysis.summary.tables} tables, ${view.analysis.summary.blockers} blockers`,
      );
      void queryClient.invalidateQueries({ queryKey: ["database-analysis", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["database-findings"] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const generatePlan = useMutation({
    mutationFn: () =>
      api.databasePlanGenerate(projectId ?? "", source?.id ?? "", target?.id ?? null, targetVersion),
    onSuccess: () => {
      toast.success("Database plan generated");
      void queryClient.invalidateQueries({ queryKey: ["database-plan", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
      void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const approvePlan = useMutation({
    mutationFn: () => api.databasePlanApprove(plan.data?.version.id ?? ""),
    onSuccess: () => {
      toast.success("Database plan approved");
      void queryClient.invalidateQueries({ queryKey: ["database-plan", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const generateArtifacts = useMutation({
    mutationFn: () => api.databaseArtifacts(plan.data?.run.id ?? ""),
    onSuccess: (bundle) => {
      setArtifacts(bundle);
      toast.success("Artifacts written to the run folder");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const prepareWorktree = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      if (!window.confirm("Create a Git worktree and write the PostgreSQL artifacts there?")) {
        throw new Error("cancelled");
      }
      const scope = await api.databaseWorktreeScope(runId);
      const approval = await approveScope("database_worktree_prepare", scope);
      return api.databaseWorktreePrepare(runId, approval.id);
    },
    onSuccess: (result) => {
      setWorktree(result);
      toast.success(`Worktree ready: ${result.branch}`);
      void queryClient.invalidateQueries({ queryKey: ["database-plan", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const applySchema = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      if (
        !window.confirm(
          "Apply the generated schema to the selected PostgreSQL target? This writes to the target database.",
        )
      ) {
        throw new Error("cancelled");
      }
      const scope = await api.databaseSchemaScope(runId);
      const approval = await approveScope("database_schema_apply", scope);
      return api.databaseSchemaApply(runId, approval.id);
    },
    onSuccess: (validation) => {
      setSchemaValidation(validation);
      toast.success("Schema applied to the PostgreSQL target");
      void queryClient.invalidateQueries({ queryKey: ["database-plan", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const copyData = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      if (
        !window.confirm(
          "Copy every analyzed table from MySQL into the isolated PostgreSQL target? The source stays read-only.",
        )
      ) {
        throw new Error("cancelled");
      }
      const scope = await api.databaseDataScope(runId);
      const approval = await approveScope("database_data_copy", scope);
      return api.databaseDataCopy(runId, approval.id);
    },
    onSuccess: (report) => {
      setDataCopy(report);
      toast.success(`${report.tables} tables, ${report.rows} rows copied`);
      void queryClient.invalidateQueries({ queryKey: ["database-plan", projectId] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const verifySchema = useMutation({
    mutationFn: () => api.databaseSchemaVerify(plan.data?.run.id ?? ""),
    onSuccess: (report) => {
      setSchemaReport(report);
      if (report.passed) {
        toast.success("PostgreSQL schema matches");
      } else {
        toast.error("Schema differences detected");
      }
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const verifyData = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      if (!window.confirm("Hash every table on both databases and compare canonical rows?")) {
        throw new Error("cancelled");
      }
      const scope = await api.databaseHashScope(runId);
      const approval = await approveScope("database_verify_data", scope);
      return api.databaseVerifyData(runId, approval.id);
    },
    onSuccess: (report) => {
      setDataHash(report);
      toast.success(`Canonical hashes match for ${report.tables} tables`);
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const runAppTests = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      if (!window.confirm("Run PHPUnit/Pest against the PostgreSQL target from the worktree?")) {
        throw new Error("cancelled");
      }
      const scope = await api.databaseAppTestScope(runId);
      const approval = await approveScope("database_app_tests", scope);
      return api.databaseAppTests(runId, approval.id);
    },
    onSuccess: (validation) => {
      setAppTests(validation);
      toast.success("PHP tests passed on PostgreSQL");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const saveManual = useMutation({
    mutationFn: () =>
      api.databaseManualObjectSave(
        plan.data?.run.id ?? "",
        manualType,
        manualName,
        manualSql,
      ),
    onSuccess: (object) => {
      setManualResult(object);
      toast.success("Manual object saved");
      void queryClient.invalidateQueries({ queryKey: ["database-manual-objects"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const applyManual = useMutation({
    mutationFn: async (object: DatabaseManualObject) => {
      const runId = plan.data?.run.id ?? "";
      const scope = await api.databaseManualObjectScope(runId, object.id);
      const approval = await approveScope("database_manual_object_apply", scope);
      return api.databaseManualObjectApply(runId, object.id, approval.id);
    },
    onSuccess: (object) => {
      setManualResult(object);
      toast.success(`${object.object_type} ${object.object_name} applied`);
      void queryClient.invalidateQueries({ queryKey: ["database-manual-objects"] });
      void queryClient.invalidateQueries({ queryKey: ["database-findings"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const runReplay = useMutation({
    mutationFn: async () => {
      const runId = plan.data?.run.id ?? "";
      const scope = await api.databaseReplayScope(
        runId,
        mysqlBase,
        postgresBase,
        scenarios,
      );
      const approval = await approveScope("database_replay", scope);
      return api.databaseReplayRun(
        runId,
        mysqlBase,
        postgresBase,
        scenarios,
        approval.id,
      );
    },
    onSuccess: (report) => {
      setReplay(report.summary);
      toast.success(report.summary);
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const prepareCutover = useMutation({
    mutationFn: () => api.databaseCutoverPrepare(plan.data?.run.id ?? ""),
    onSuccess: (report) => {
      setCutover(report);
      toast.success("Cutover runbook ready");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const rollbackCutover = useMutation({
    mutationFn: () => api.databaseCutoverRollback(plan.data?.run.id ?? ""),
    onSuccess: (report) => {
      setCutover(report);
      toast.success("Rollback recorded; MySQL remains intact");
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const decideFinding = useMutation({
    mutationFn: ({
      id,
      decision,
    }: {
      id: string;
      decision: "accepted" | "rejected" | "fixed" | "deviation";
    }) => api.databaseFindingDecide(id, decision),
    onSuccess: () => {
      toast.success("Finding updated");
      void queryClient.invalidateQueries({ queryKey: ["database-findings"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  if (!projectId) {
    return (
      <>
        <PageHeader
          title="MySQL to PostgreSQL"
          description="Database portability analysis and 1:1 migration planning for a Laravel project."
        />
        <Empty
          title="Select a project first"
          hint="The database portability path reads the selected Laravel project and never modifies the MySQL source."
          action={
            <Link to="/projects" className="mt-2 text-sm text-[var(--accent)] hover:underline">
              Go to Projects
            </Link>
          }
        />
      </>
    );
  }

  const view = analysis.data?.analysis;
  const databasePlan = plan.data;
  const selectedProfile = profiles.data?.find((profile) => profile.version === targetVersion);

  return (
    <>
      <PageHeader
        title="MySQL to PostgreSQL"
        description="Analyze the Laravel code and schema, produce a 1:1 PostgreSQL plan, then validate before a controlled cutover. This is database portability, not PHP to Rust conversion."
        actions={
          <Button
            onClick={() => generateArtifacts.mutate()}
            disabled={!databasePlan?.version.approved_at}
            busy={generateArtifacts.isPending}
          >
            <FlaskConical className="h-4 w-4" /> Generate artifacts
          </Button>
        }
      />

      <ErrorBox
        error={
          endpoints.error ??
          analysis.error ??
          plan.error ??
          runAnalysis.error ??
          generatePlan.error ??
          testEndpoint.error
        }
      />
      {secretStore.data === false ? (
        <p className="mb-4 rounded-md border border-[var(--warn)]/40 bg-[var(--warn)]/10 px-3 py-2 text-xs text-[var(--warn)]">
          OS keyring unavailable: database passwords cannot be stored securely on this system.
          Saving endpoints will fail closed until a keyring backend is available.
        </p>
      ) : null}

      <div className="mb-4 grid gap-3 lg:grid-cols-2">
        <Card
          title="Source MySQL 8.0/8.4"
          subtitle="Read-only endpoint. The password is stored in the OS keyring, never in SQLite."
          actions={
            source ? (
              <Badge tone={source.last_test_state === "ok" ? "ok" : "warn"}>
                {source.last_test_state ?? "not tested"}
              </Badge>
            ) : null
          }
        >
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Host">
              <Input
                value={sourceForm.host}
                onChange={(event) => setSourceForm({ ...sourceForm, host: event.target.value })}
              />
            </Field>
            <Field label="Port">
              <Input
                value={sourceForm.port}
                onChange={(event) => setSourceForm({ ...sourceForm, port: event.target.value })}
              />
            </Field>
            <Field label="Database">
              <Input
                value={sourceForm.database}
                onChange={(event) => setSourceForm({ ...sourceForm, database: event.target.value })}
              />
            </Field>
            <Field label="Username">
              <Input
                value={sourceForm.username}
                onChange={(event) => setSourceForm({ ...sourceForm, username: event.target.value })}
              />
            </Field>
            <Field label="Password" hint="Write-only">
              <Input
                type="password"
                value={sourceForm.password}
                onChange={(event) => setSourceForm({ ...sourceForm, password: event.target.value })}
              />
            </Field>
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button
              size="sm"
              onClick={() => createEndpoint.mutate("source")}
              busy={createEndpoint.isPending}
              disabled={!sourceForm.database || !sourceForm.username}
            >
              Save source
            </Button>
            {source ? (
              <>
                <Button
                  size="sm"
                  variant="subtle"
                  onClick={() => testEndpoint.mutate(source.id)}
                  busy={testEndpoint.isPending}
                >
                  Test source
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => deleteEndpoint.mutate(source.id)}
                >
                  Remove
                </Button>
              </>
            ) : null}
          </div>
        </Card>

        <Card
          title="Target PostgreSQL"
          subtitle="PostgreSQL 18 is stable; 19 is preview until its integration matrix is verified."
          actions={
            target ? (
              <Badge tone={target.last_test_state === "ok" ? "ok" : "warn"}>
                {target.last_test_state ?? "not tested"}
              </Badge>
            ) : null
          }
        >
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Host">
              <Input
                value={targetForm.host}
                onChange={(event) => setTargetForm({ ...targetForm, host: event.target.value })}
              />
            </Field>
            <Field label="Port">
              <Input
                value={targetForm.port}
                onChange={(event) => setTargetForm({ ...targetForm, port: event.target.value })}
              />
            </Field>
            <Field label="Database">
              <Input
                value={targetForm.database}
                onChange={(event) => setTargetForm({ ...targetForm, database: event.target.value })}
              />
            </Field>
            <Field label="Username">
              <Input
                value={targetForm.username}
                onChange={(event) => setTargetForm({ ...targetForm, username: event.target.value })}
              />
            </Field>
            <Field label="Password" hint="Write-only">
              <Input
                type="password"
                value={targetForm.password}
                onChange={(event) => setTargetForm({ ...targetForm, password: event.target.value })}
              />
            </Field>
            <Field label="PostgreSQL target" hint={selectedProfile?.notes.join(" ")}>
              <Select
                value={targetVersion}
                onChange={(event) => setTargetVersion(event.target.value)}
              >
                {(profiles.data ?? []).map((profile) => (
                  <option key={profile.version} value={profile.version}>
                    PostgreSQL {profile.version}
                    {profile.preview ? " (preview)" : ""}
                  </option>
                ))}
              </Select>
            </Field>
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button
              size="sm"
              onClick={() => createEndpoint.mutate("target")}
              busy={createEndpoint.isPending}
              disabled={!targetForm.database || !targetForm.username}
            >
              Save target
            </Button>
            {target ? (
              <>
                <Button
                  size="sm"
                  variant="subtle"
                  onClick={() => testEndpoint.mutate(target.id)}
                  busy={testEndpoint.isPending}
                >
                  Test target
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => deleteEndpoint.mutate(target.id)}
                >
                  Remove
                </Button>
              </>
            ) : null}
          </div>
          {test ? (
            <p className="mono mt-2 max-h-20 overflow-auto text-[11px] text-[var(--muted)]">
              {test.detail} {test.version}
              {test.extensions.length
                ? ` · ${test.extensions.length} extension(s) available · CREATE=${test.can_create}`
                : ""}
            </p>
          ) : null}
        </Card>
      </div>

      <Card
        title="Database portability analysis"
        subtitle="Static code/migration analysis first. Live MySQL introspection is represented by the endpoint preflight and remains read-only."
        actions={
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              variant="subtle"
              onClick={() => runAnalysis.mutate()}
              busy={runAnalysis.isPending}
              disabled={!source}
            >
              <PlayCircle className="h-3.5 w-3.5" /> Analyze
            </Button>
            <Button
              size="sm"
              onClick={() => generatePlan.mutate()}
              busy={generatePlan.isPending}
              disabled={!view || !source}
            >
              <ListPlus className="h-3.5 w-3.5" /> Generate plan
            </Button>
          </div>
        }
      >
        {analysis.isLoading ? <Spinner label="Loading stored analysis" /> : null}
        {!view ? (
          <Empty
            title="No database analysis yet"
            hint="Save a MySQL source endpoint, run Project Analysis, then analyze the portability surface."
          />
        ) : (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
              <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
                <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Tables</p>
                <p className="text-lg font-semibold">{view.summary.tables}</p>
              </div>
              <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
                <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Columns</p>
                <p className="text-lg font-semibold">{view.summary.columns}</p>
              </div>
              <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
                <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Blockers</p>
                <p className="text-lg font-semibold text-[var(--bad)]">{view.summary.blockers}</p>
              </div>
              <div className="rounded-lg border border-[var(--edge)] bg-[var(--surface)] p-3">
                <p className="text-[11px] uppercase tracking-wider text-[var(--muted)]">Target</p>
                <p className="text-lg font-semibold">PostgreSQL {view.target_profile}</p>
              </div>
            </div>

            <KeyValueList
              items={[
                { label: "Source", value: view.source_version },
                { label: "Fingerprint", value: view.source_fingerprint },
                { label: "Generated", value: formatDate(view.generated_at) },
                {
                  label: "Extensions",
                  value: view.required_extensions.join(", ") || "none detected",
                },
              ]}
            />

            <Table head={["Table", "Status", "Risk", "Columns", "Target"]}>
              {view.objects.map((object) => (
                <tr key={object.id}>
                  <Td className="mono text-xs">{object.name}</Td>
                  <Td>
                    <Badge tone={statusTone(object.status)}>{titleCase(object.status)}</Badge>
                  </Td>
                  <Td>
                    <Badge tone={severityTone(object.risk)}>{titleCase(object.risk)}</Badge>
                  </Td>
                  <Td className="text-xs">{object.columns.length}</Td>
                  <Td className="mono text-xs">{object.target_name}</Td>
                </tr>
              ))}
            </Table>

            <div>
              <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                Findings
              </p>
              <Table head={["Severity", "Rule", "Object", "Location", "Detail", "Decision"]}>
                {(findings.data ?? []).map((finding) => (
                  <tr key={finding.id}>
                    <Td>
                      <Badge tone={severityTone(finding.severity)}>
                        {titleCase(finding.severity)}
                      </Badge>
                    </Td>
                    <Td className="mono text-xs">{finding.rule_id}</Td>
                    <Td className="mono text-xs">{finding.object_name ?? "—"}</Td>
                    <Td className="max-w-[210px] truncate text-[11px] text-[var(--muted)]">
                      {finding.file ? `${finding.file}:${finding.line ?? ""}` : "—"}
                    </Td>
                    <Td className="text-xs text-[var(--muted)]">{finding.detail}</Td>
                    <Td>
                      <Select
                        value={finding.decision}
                        onChange={(event) =>
                          decideFinding.mutate({
                            id: finding.id,
                            decision: event.target.value as
                              | "accepted"
                              | "rejected"
                              | "fixed"
                              | "deviation",
                          })
                        }
                      >
                        <option value="pending">pending</option>
                        <option value="accepted">accepted</option>
                        <option value="fixed">fixed</option>
                        <option value="deviation">deviation</option>
                        <option value="rejected">rejected</option>
                      </Select>
                    </Td>
                  </tr>
                ))}
              </Table>
            </div>
          </div>
        )}
      </Card>

      {databasePlan ? (
        <Card
          title="Database plan"
          subtitle={`Version ${databasePlan.version.version}; ${databasePlan.tasks.length} tasks`}
          actions={
            <div className="flex flex-wrap gap-2">
              <Badge tone={databasePlan.blockers > 0 ? "bad" : "ok"}>
                {databasePlan.blockers} blockers
              </Badge>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => approvePlan.mutate()}
                busy={approvePlan.isPending}
                disabled={Boolean(databasePlan.version.approved_at)}
              >
                <ShieldCheck className="h-3.5 w-3.5" />
                {databasePlan.version.approved_at ? "Approved" : "Approve plan"}
              </Button>
            </div>
          }
        >
          <div className="space-y-3">
            {databasePlan.phases.map((phase) => (
              <div key={phase.id} className="rounded-md border border-[var(--edge)] p-3">
                <p className="text-sm font-semibold">{phase.name}</p>
                <p className="mb-2 text-[11px] text-[var(--muted)]">
                  Weight {phase.weight} · {phase.state}
                </p>
                <ul className="space-y-1.5">
                  {databasePlan.tasks
                    .filter((task) => task.phase_id === phase.id)
                    .map((task) => (
                      <li key={task.id} className="flex items-start justify-between gap-3 text-xs">
                        <span>{task.title}</span>
                        <Badge tone={severityTone(task.risk ?? "low")}>
                          {task.risk ?? "low"}
                        </Badge>
                      </li>
                    ))}
                </ul>
              </div>
            ))}
          </div>
        </Card>
      ) : null}

      {artifacts ? (
        <Card
          title="Generated artifacts"
          subtitle={`${artifacts.files.length} files written under the run folder`}
          actions={
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={artifacts.blockers > 0 ? "bad" : "ok"}>
                {artifacts.code_changes} code changes
              </Badge>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => prepareWorktree.mutate()}
                busy={prepareWorktree.isPending}
              >
                Create worktree
              </Button>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => applySchema.mutate()}
                busy={applySchema.isPending}
              >
                Apply schema
              </Button>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => copyData.mutate()}
                busy={copyData.isPending}
              >
                Copy data
              </Button>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => verifySchema.mutate()}
                busy={verifySchema.isPending}
              >
                Verify schema
              </Button>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => verifyData.mutate()}
                busy={verifyData.isPending}
              >
                Verify hashes
              </Button>
              <Button
                size="sm"
                variant="subtle"
                onClick={() => runAppTests.mutate()}
                busy={runAppTests.isPending}
              >
                Run app tests
              </Button>
              <Button
                size="sm"
                onClick={() => prepareCutover.mutate()}
                busy={prepareCutover.isPending}
              >
                Prepare cutover
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => rollbackCutover.mutate()}
                busy={rollbackCutover.isPending}
              >
                Rollback
              </Button>
            </div>
          }
        >
          <ul className="mono space-y-1 text-[11px] text-[var(--muted)]">
            {artifacts.files.map((file) => (
              <li key={file} className="truncate">
                {file}
              </li>
            ))}
          </ul>
          {worktree ? (
            <p className="mono mt-2 break-all rounded-md border border-[var(--ok)]/30 bg-[var(--ok)]/5 p-2 text-[11px] text-[var(--ok)]">
              {worktree.branch} → {worktree.worktree}
            </p>
          ) : null}
          {schemaValidation ? (
            <p className="mt-2 text-xs text-[var(--muted)]">
              Schema apply: {schemaValidation.state} · {schemaValidation.kind}
            </p>
          ) : null}
          {dataCopy ? (
            <p className="mt-2 text-xs text-[var(--muted)]">
              Data copy: {dataCopy.state} · {dataCopy.tables} tables · {dataCopy.rows} rows
            </p>
          ) : null}
          {schemaReport ? (
            <p className="mt-2 text-xs text-[var(--muted)]">
              Schema diff: {schemaReport.passed ? "passed" : "failed"} · {schemaReport.tables} tables ·{" "}
              {schemaReport.columns} columns
            </p>
          ) : null}
          {dataHash ? (
            <p className="mt-2 text-xs text-[var(--muted)]">
              Canonical hashes: {dataHash.state} · {dataHash.tables} tables
            </p>
          ) : null}
          {appTests ? (
            <p className="mt-2 text-xs text-[var(--muted)]">
              PHP tests: {appTests.state} · {appTests.kind}
            </p>
          ) : null}
          {cutover ? (
            <div className="mt-2 space-y-1">
              <p className="text-xs text-[var(--muted)]">
                Cutover: {cutover.state} · {cutover.file}
              </p>
              <pre className="mono max-h-48 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[11px]">
                {cutover.runbook}
              </pre>
            </div>
          ) : null}
          <pre className="mono mt-3 max-h-80 overflow-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[11px]">
            {artifacts.schema_sql}
          </pre>
        </Card>
      ) : null}

      <Card
        title="Manual database objects"
        subtitle="Vistas, triggers, routines y eventos requieren SQL PostgreSQL revisado. Aplicarlo marca el blocker como resuelto."
      >
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Object type">
            <Select value={manualType} onChange={(event) => setManualType(event.target.value)}>
              <option value="view">view</option>
              <option value="trigger">trigger</option>
              <option value="routine">routine</option>
              <option value="event">event</option>
            </Select>
          </Field>
          <Field label="Object name">
            <Input value={manualName} onChange={(event) => setManualName(event.target.value)} />
          </Field>
        </div>
        <Field label="PostgreSQL SQL">
          <textarea
            className="mono mt-1 h-28 w-full rounded-md border border-[var(--edge)] bg-[var(--surface)] p-2 text-xs"
            value={manualSql}
            onChange={(event) => setManualSql(event.target.value)}
            placeholder="CREATE VIEW ... AS ..."
          />
        </Field>
        <div className="mt-2 flex flex-wrap gap-2">
          <Button
            size="sm"
            onClick={() => saveManual.mutate()}
            busy={saveManual.isPending}
            disabled={!manualName || !manualSql}
          >
            Save draft
          </Button>
          {manualResult ? (
            <Button
              size="sm"
              variant="subtle"
              onClick={() => applyManual.mutate(manualResult)}
              busy={applyManual.isPending}
            >
              Apply {manualResult.object_name}
            </Button>
          ) : null}
        </div>
        {manualObjects.data?.length ? (
          <ul className="mt-3 space-y-1 text-xs">
            {manualObjects.data.map((object) => (
              <li key={object.id} className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  className="truncate text-left text-[var(--accent)] hover:underline"
                  onClick={() => {
                    setManualResult(object);
                    setManualType(object.object_type);
                    setManualName(object.object_name);
                    setManualSql(object.target_sql);
                  }}
                >
                  {object.object_type} · {object.object_name}
                </button>
                <Badge tone={object.state === "applied" ? "ok" : object.state === "failed" ? "bad" : "warn"}>
                  {object.state}
                </Badge>
              </li>
            ))}
          </ul>
        ) : null}
      </Card>

      <Card
        title="HTTP replay"
        subtitle="Run the same scenarios against the MySQL-backed and PostgreSQL-backed app instances."
      >
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="MySQL app base URL">
            <Input value={mysqlBase} onChange={(event) => setMysqlBase(event.target.value)} />
          </Field>
          <Field label="PostgreSQL app base URL">
            <Input
              value={postgresBase}
              onChange={(event) => setPostgresBase(event.target.value)}
            />
          </Field>
        </div>
        <Field label="Scenarios JSON" hint='[{"name":"health","method":"GET","path":"/up"}]'>
          <textarea
            className="mono mt-1 h-24 w-full rounded-md border border-[var(--edge)] bg-[var(--surface)] p-2 text-xs"
            value={scenarios}
            onChange={(event) => setScenarios(event.target.value)}
          />
        </Field>
        <div className="mt-3 flex items-center gap-2">
          <Button
            size="sm"
            onClick={() => runReplay.mutate()}
            busy={runReplay.isPending}
            disabled={!plan.data}
          >
            Run replay
          </Button>
          {replay ? <span className="text-xs text-[var(--muted)]">{replay}</span> : null}
        </div>
      </Card>

      <Card title="Safety contract">
        <div className="grid gap-2 text-xs text-[var(--muted)] md:grid-cols-2">
          <p>
            <strong className="text-[var(--ink)]">Source is untouched.</strong> Analysis and
            preflight are read-only; no MySQL write is executed here.
          </p>
          <p>
            <strong className="text-[var(--ink)]">1:1 is not assumed.</strong> A blocker or
            unapproved deviation prevents plan approval and cutover.
          </p>
          <p>
            <strong className="text-[var(--ink)]">PostgreSQL 19 is preview.</strong> Use 18 unless
            the target matrix is verified.
          </p>
          <p>
            <strong className="text-[var(--ink)]">No silent data loss.</strong> Data copy,
            canonical hashes, app tests and cutover remain explicit, auditable stages.
          </p>
        </div>
      </Card>
    </>
  );
}
