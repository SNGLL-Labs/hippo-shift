import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, GitCompareArrows, Play, ShieldCheck, Waypoints } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { PageHeader } from "../components/layout";
import {
  Badge,
  Button,
  Card,
  ErrorBox,
  Field,
  Input,
  Spinner,
  Table,
  Td,
  Textarea,
  type Tone,
} from "../components/ui";
import { formatDate, statusTone, titleCase } from "../lib/format";
import { useSelectedProject } from "../lib/hooks";
import {
  api,
  approveScope,
  type ApiCompatibilityReport,
  type Comparison,
  type CompileReport,
  type GateReport,
  type ReplayReport,
  type SecurityReport,
} from "../lib/ipc";

const LEVELS: [number, string, string][] = [
  [1, "Compilation", "Implemented: cargo check with an approved scope."],
  [2, "Static analysis", "Implemented: cargo clippy --all-targets -D warnings."],
  [3, "Unit tests", "Implemented: cargo test --lib."],
  [4, "Integration tests", "Implemented: cargo test --tests."],
  [5, "Functional tests", "Implemented: HTTP scenario replay against the PHP and Rust servers."],
  [6, "Security", "Implemented: static policy scan for secrets, unsafe code, CORS and TLS hazards."],
  [7, "Behaviour equivalence", "Implemented: JSON/status/header comparison with explicit normalization."],
  [8, "API compatibility", "Implemented: analysed Laravel routes compared with generated Rust routes."],
];

const DEFAULT_SCENARIOS = JSON.stringify(
  [
    { name: "list posts", method: "GET", path: "/api/posts" },
    { name: "show first post", method: "GET", path: "/api/posts/1" },
  ],
  null,
  2,
);

function stateTone(state: string): Tone {
  return state === "passed" ? "ok" : state === "failed" ? "bad" : "warn";
}

export default function Validation() {
  const queryClient = useQueryClient();
  const { projectId, project } = useSelectedProject();
  const [expected, setExpected] = useState(
    '{\n  "status": 200,\n  "content_type": "application/json",\n  "body": { "title": "Hello" }\n}',
  );
  const [actual, setActual] = useState(
    '{\n  "status": 200,\n  "content_type": "application/json",\n  "body": { "title": "Hello" }\n}',
  );
  const [volatileKeys, setVolatileKeys] = useState("id, created_at, updated_at");
  const [acceptedPaths, setAcceptedPaths] = useState("");
  const [ignoreBody, setIgnoreBody] = useState(false);
  const [result, setResult] = useState<Comparison | null>(null);
  const [targetDir, setTargetDir] = useState("");
  const [levelBusy, setLevelBusy] = useState<string | null>(null);
  const [levelReport, setLevelReport] = useState<CompileReport | null>(null);
  const [phpBase, setPhpBase] = useState("http://127.0.0.1:8000");
  const [rustBase, setRustBase] = useState("http://127.0.0.1:8080");
  const [scenarios, setScenarios] = useState(DEFAULT_SCENARIOS);
  const [replayReport, setReplayReport] = useState<ReplayReport | null>(null);
  const [replayBusy, setReplayBusy] = useState(false);
  const [securityReport, setSecurityReport] = useState<SecurityReport | null>(null);
  const [securityBusy, setSecurityBusy] = useState(false);
  const [apiReport, setApiReport] = useState<ApiCompatibilityReport | null>(null);
  const [apiBusy, setApiBusy] = useState(false);

  const invalidateGate = () =>
    queryClient.invalidateQueries({ queryKey: ["validation-gate"] });

  const gate = useQuery<GateReport>({
    queryKey: ["validation-gate", projectId, targetDir],
    queryFn: () => api.validationGate(projectId, targetDir),
    enabled: Boolean(targetDir.trim()),
  });

  const normalizeKeys = () =>
    volatileKeys.split(",").map((item) => item.trim()).filter(Boolean);
  const normalizePaths = () =>
    acceptedPaths.split(",").map((item) => item.trim()).filter(Boolean);

  const compare = useMutation({
    mutationFn: () =>
      api.compare(
        expected,
        actual,
        normalizeKeys(),
        normalizePaths(),
        ignoreBody,
        projectId ?? undefined,
        targetDir || undefined,
      ),
    onSuccess: (comparison) => {
      setResult(comparison);
      toast.success(`Verdict: ${titleCase(comparison.verdict)}`);
      void invalidateGate();
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const pickTarget = async () => {
    const directory = await api.pickDirectory();
    if (directory) setTargetDir(directory);
  };

  const runCompile = async () => {
    if (!targetDir) {
      toast.error("Choose the generated Rust target first");
      return;
    }
    if (!window.confirm(`Run cargo check in ${targetDir}?`)) return;
    setLevelBusy("compile");
    setLevelReport(null);
    try {
      const scope = await api.compileScope(targetDir);
      const approval = await approveScope("cargo_check", scope);
      const report = await api.compile(targetDir, approval.id, projectId ?? undefined);
      setLevelReport(report);
      toast.success(report.success ? "Compilation passed" : "Compilation failed");
      void invalidateGate();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setLevelBusy(null);
    }
  };

  const runLevel = async (level: "static_analysis" | "unit_tests" | "integration_tests") => {
    if (!targetDir) {
      toast.error("Choose the generated Rust target first");
      return;
    }
    if (!window.confirm(`Run ${level.replace("_", " ")} in ${targetDir}?`)) return;
    setLevelBusy(level);
    setLevelReport(null);
    try {
      const scope = await api.validationLevelScope(targetDir, level);
      const approval = await approveScope("cargo_validation", scope);
      const report = await api.validationLevelRun(
        targetDir,
        level,
        approval.id,
        projectId ?? undefined,
      );
      setLevelReport(report);
      toast.success(report.success ? "Validation passed" : "Validation failed");
      void invalidateGate();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setLevelBusy(null);
    }
  };

  const runReplay = async () => {
    if (!phpBase.trim() || !rustBase.trim()) {
      toast.error("Set both the PHP and Rust base URLs");
      return;
    }
    setReplayBusy(true);
    setReplayReport(null);
    try {
      const keys = normalizeKeys();
      const paths = normalizePaths();
      const scope = await api.validationReplayScope(
        phpBase,
        rustBase,
        scenarios,
        keys,
        paths,
        ignoreBody,
      );
      const approval = await approveScope("functional_replay", scope);
      const report = await api.validationReplayRun(
        projectId,
        phpBase,
        rustBase,
        scenarios,
        approval.id,
        targetDir || undefined,
        keys,
        paths,
        ignoreBody,
      );
      setReplayReport(report);
      toast.success(report.summary);
      void invalidateGate();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setReplayBusy(false);
    }
  };

  const runSecurity = async () => {
    if (!targetDir) {
      toast.error("Choose the generated Rust target first");
      return;
    }
    setSecurityBusy(true);
    setSecurityReport(null);
    try {
      const report = await api.validationSecurity(projectId, targetDir);
      setSecurityReport(report);
      toast.success(report.summary);
      void invalidateGate();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setSecurityBusy(false);
    }
  };

  const runApiContract = async () => {
    if (!projectId) {
      toast.error("Select the Laravel project first");
      return;
    }
    if (!targetDir) {
      toast.error("Choose the generated Rust target first");
      return;
    }
    setApiBusy(true);
    setApiReport(null);
    try {
      const report = await api.validationApiContract(projectId, targetDir);
      setApiReport(report);
      toast.success(report.summary);
      void invalidateGate();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setApiBusy(false);
    }
  };

  return (
    <>
      <PageHeader
        title="Testing & Validation"
        description="Compiling is not migrating. Each level answers a different question and differences are reported, never hidden."
        actions={
          <Button onClick={() => compare.mutate()} busy={compare.isPending}>
            <GitCompareArrows className="h-4 w-4" /> Compare responses
          </Button>
        }
      />

      <ErrorBox error={compare.error} />

      <div className="grid gap-4 xl:grid-cols-2">
        <Card title="Expected (PHP backend)">
          <Textarea
            rows={14}
            className="mono text-xs"
            value={expected}
            onChange={(event) => setExpected(event.target.value)}
          />
        </Card>
        <Card title="Actual (Rust backend)">
          <Textarea
            rows={14}
            className="mono text-xs"
            value={actual}
            onChange={(event) => setActual(event.target.value)}
          />
        </Card>
      </div>

      <Card title="Normalization" subtitle="Legitimate differences are explicit, not silent">
        <div className="grid gap-3 md:grid-cols-2">
          <Field label="Volatile keys" hint="Comma separated. Removed from both bodies before comparing.">
            <Input value={volatileKeys} onChange={(event) => setVolatileKeys(event.target.value)} />
          </Field>
          <Field
            label="Accepted JSON paths"
            hint="Comma separated JSON pointers, for example $.token. Reported as accepted differences."
          >
            <Input
              value={acceptedPaths}
              onChange={(event) => setAcceptedPaths(event.target.value)}
            />
          </Field>
        </div>
        <label className="mt-3 flex items-center gap-2 text-xs text-[var(--muted)]">
          <input
            type="checkbox"
            checked={ignoreBody}
            onChange={(event) => setIgnoreBody(event.target.checked)}
          />
          Compare status and content type only
        </label>
      </Card>

      {result ? (
        <div className="mt-4">
          <Card title="Result">
            <Badge tone={statusTone(result.verdict)}>{titleCase(result.verdict)}</Badge>
            {result.differences.length === 0 ? (
              <p className="mt-2 text-sm text-[var(--muted)]">No differences.</p>
            ) : (
              <div className="mt-3">
                <Table head={["Path", "PHP", "Rust", "Accepted"]}>
                  {result.differences.map((difference) => (
                    <tr key={`${difference.path}-${difference.expected}`}>
                      <Td className="mono text-xs">{difference.path}</Td>
                      <Td className="mono max-w-[260px] truncate text-xs">{difference.expected}</Td>
                      <Td className="mono max-w-[260px] truncate text-xs">{difference.actual}</Td>
                      <Td>
                        <Badge tone={difference.accepted ? "warn" : "bad"}>
                          {difference.accepted ? "accepted" : "rejected"}
                        </Badge>
                      </Td>
                    </tr>
                  ))}
                </Table>
              </div>
            )}
          </Card>
        </div>
      ) : null}

      <div className="mt-4">
        <Card
          title="Run validation in a generated target"
          subtitle="Each run uses an approved cargo scope and records evidence in the audit trail."
        >
          <div className="flex flex-wrap items-end gap-2">
            <Field label="Generated Rust target" hint="The directory passed to cargo.">
              <Input
                value={targetDir}
                onChange={(event) => setTargetDir(event.target.value)}
                placeholder="C:\\path\\to\\generated-rust"
              />
            </Field>
            <Button variant="ghost" onClick={() => void pickTarget()}>
              <FolderOpen className="h-4 w-4" /> Choose
            </Button>
            <Button
              variant="ghost"
              busy={levelBusy === "compile"}
              disabled={Boolean(levelBusy)}
              onClick={() => void runCompile()}
            >
              <Play className="h-4 w-4" /> Compilation
            </Button>
            {([
              ["static_analysis", "Static analysis"],
              ["unit_tests", "Unit tests"],
              ["integration_tests", "Integration tests"],
            ] as const).map(([level, label]) => (
              <Button
                key={level}
                variant="ghost"
                busy={levelBusy === level}
                disabled={Boolean(levelBusy)}
                onClick={() => void runLevel(level)}
              >
                <Play className="h-4 w-4" /> {label}
              </Button>
            ))}
          </div>
          <p className="mt-2 text-[11px] text-[var(--muted)]">
            {project ? `Project: ${project.name}` : "No Laravel project selected; evidence is still stored against the target path."}
          </p>
          {levelReport ? (
            <div className="mt-3">
              <Badge tone={levelReport.success ? "ok" : "bad"}>
                {levelReport.success ? "passed" : "failed"}
              </Badge>
              <pre className="thin-scroll mt-2 max-h-72 overflow-auto rounded-md bg-[var(--panel)] p-3 font-mono text-[11px]">
                {levelReport.command}
                {"\n"}
                {levelReport.output}
              </pre>
            </div>
          ) : null}
        </Card>
      </div>

      <div className="mt-4">
        <Card
          title="Functional replay"
          subtitle="Replays each scenario against the PHP and Rust servers and compares status, content type and JSON body. Network calls need approval."
        >
          <div className="grid gap-3 md:grid-cols-2">
            <Field label="PHP base URL" hint="For example http://127.0.0.1:8000">
              <Input value={phpBase} onChange={(event) => setPhpBase(event.target.value)} />
            </Field>
            <Field label="Rust base URL" hint="For example http://127.0.0.1:8080">
              <Input value={rustBase} onChange={(event) => setRustBase(event.target.value)} />
            </Field>
          </div>
          <Field label="Scenarios (JSON)" hint='[{"name":"list","method":"GET","path":"/api/posts"}]'>
            <Textarea
              rows={8}
              className="mono text-xs"
              value={scenarios}
              onChange={(event) => setScenarios(event.target.value)}
            />
          </Field>
          <div className="mt-3 flex items-center justify-between">
            <p className="text-[11px] text-[var(--muted)]">
              Volatile keys, accepted paths and body-only mode above are reused here.
            </p>
            <Button busy={replayBusy} onClick={() => void runReplay()}>
              <Waypoints className="h-4 w-4" /> Run replay
            </Button>
          </div>
          {replayReport ? (
            <div className="mt-3 space-y-3">
              <div className="flex items-center gap-2">
                <Badge tone={replayReport.passed ? "ok" : "bad"}>
                  {replayReport.passed ? "passed" : "failed"}
                </Badge>
                <span className="text-xs text-[var(--muted)]">{replayReport.summary}</span>
              </div>
              <Table head={["Scenario", "Request", "PHP", "Rust", "Verdict"]}>
                {replayReport.cases.map((item) => (
                  <tr key={item.name}>
                    <Td className="text-sm">{item.name}</Td>
                    <Td className="mono text-xs">{item.method} {item.path}</Td>
                    <Td className="text-xs">{item.php_status}</Td>
                    <Td className="text-xs">{item.rust_status}</Td>
                    <Td>
                      <Badge tone={statusTone(item.comparison.verdict)}>
                        {titleCase(item.comparison.verdict)}
                      </Badge>
                    </Td>
                  </tr>
                ))}
              </Table>
            </div>
          ) : null}
        </Card>
      </div>

      <div className="mt-4">
        <Card
          title="Security scan"
          subtitle="Read-only policy scan of the generated target: literal secrets, private keys, unsafe code, wildcard CORS, disabled TLS verification and debug mode."
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs text-[var(--muted)]">
              {targetDir || "Choose a generated Rust target above."}
            </p>
            <Button busy={securityBusy} onClick={() => void runSecurity()} disabled={!targetDir}>
              <ShieldCheck className="h-4 w-4" /> Scan target
            </Button>
          </div>
          {securityReport ? (
            <div className="mt-3 space-y-3">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone={securityReport.passed ? "ok" : "bad"}>
                  {securityReport.passed ? "passed" : "failed"}
                </Badge>
                <span className="text-xs text-[var(--muted)]">{securityReport.summary}</span>
              </div>
              {securityReport.findings.length > 0 ? (
                <Table head={["Severity", "Rule", "File", "Line", "Finding"]}>
                  {securityReport.findings.map((finding, index) => (
                    <tr key={`${finding.rule}-${finding.file}-${finding.line}-${index}`}>
                      <Td>
                        <Badge tone={finding.severity === "high" ? "bad" : "warn"}>
                          {finding.severity}
                        </Badge>
                      </Td>
                      <Td className="mono text-xs">{finding.rule}</Td>
                      <Td className="mono text-xs">{finding.file}</Td>
                      <Td className="text-xs">{finding.line}</Td>
                      <Td className="text-xs text-[var(--muted)]">{finding.excerpt}</Td>
                    </tr>
                  ))}
                </Table>
              ) : (
                <p className="text-sm text-[var(--muted)]">No findings.</p>
              )}
            </div>
          ) : null}
        </Card>
      </div>

      <div className="mt-4">
        <Card
          title="API compatibility"
          subtitle="Compares the routes in the stored Laravel analysis with the generated Rust route files. /api is normalized because laravel-rust mounts API routes under it."
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs text-[var(--muted)]">
              {projectId ? "Uses the selected project analysis." : "Select a Laravel project in the top bar first."}
            </p>
            <Button
              busy={apiBusy}
              onClick={() => void runApiContract()}
              disabled={!projectId || !targetDir}
            >
              <GitCompareArrows className="h-4 w-4" /> Check contract
            </Button>
          </div>
          {apiReport ? (
            <div className="mt-3 space-y-3">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone={apiReport.passed ? "ok" : "bad"}>
                  {apiReport.passed ? "passed" : "failed"}
                </Badge>
                <span className="text-xs text-[var(--muted)]">{apiReport.summary}</span>
              </div>
              {apiReport.missing.length > 0 ? (
                <Table head={["Missing method", "Missing path"]}>
                  {apiReport.missing.map((route) => (
                    <tr key={`${route.method}-${route.path}`}>
                      <Td className="mono text-xs">{route.method}</Td>
                      <Td className="mono text-xs">{route.path}</Td>
                    </tr>
                  ))}
                </Table>
              ) : null}
              {apiReport.unexpected.length > 0 ? (
                <p className="text-xs text-[var(--muted)]">
                  {apiReport.unexpected.length} generated route(s) are not in the analysed Laravel contract.
                </p>
              ) : null}
            </div>
          ) : null}
        </Card>
      </div>

      <div className="mt-4">
        <Card
          title="Evidence gate"
          subtitle="Ready only when the latest evidence for all eight levels passed. A newer failure overrides an older pass."
          actions={
            <Button
              size="sm"
              variant="ghost"
              busy={gate.isFetching}
              disabled={!targetDir}
              onClick={() => void gate.refetch()}
            >
              Refresh gate
            </Button>
          }
        >
          {!targetDir ? (
            <p className="text-xs text-[var(--muted)]">Choose a generated target to load its evidence.</p>
          ) : gate.isLoading ? (
            <Spinner label="Loading evidence" />
          ) : gate.data ? (
            <div className="space-y-3">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone={gate.data.ready ? "ok" : "warn"}>
                  {gate.data.ready ? "ready" : "not ready"}
                </Badge>
                <span className="text-xs text-[var(--muted)]">{gate.data.summary}</span>
              </div>
              <Table head={["Level", "State", "Summary", "Recorded"]}>
                {LEVELS.map(([level, name]) => {
                  const record = gate.data?.latest.find((item) => item.level === level);
                  return (
                    <tr key={level}>
                      <Td className="text-xs font-medium">{level}. {name}</Td>
                      <Td>
                        <Badge tone={stateTone(record?.state ?? "missing")}>
                          {record ? titleCase(record.state) : "Missing"}
                        </Badge>
                      </Td>
                      <Td className="text-xs text-[var(--muted)]">{record?.summary ?? "No evidence recorded."}</Td>
                      <Td className="text-xs text-[var(--muted)]">{record?.created_at ? formatDate(record.created_at) : "-"}</Td>
                    </tr>
                  );
                })}
              </Table>
            </div>
          ) : (
            <ErrorBox error={gate.error} />
          )}
        </Card>
      </div>

      <div className="mt-4">
        <Card title="Validation levels">
          <ul className="space-y-2 text-xs">
            {LEVELS.map(([level, name, description]) => (
              <li key={level} className="flex gap-3">
                <Badge tone={description.startsWith("Implemented") ? "ok" : "warn"}>
                  {level}
                </Badge>
                <div>
                  <p className="font-medium text-[var(--ink)]">{name}</p>
                  <p className="text-[var(--muted)]">{description}</p>
                </div>
              </li>
            ))}
          </ul>
        </Card>
      </div>
    </>
  );
}



