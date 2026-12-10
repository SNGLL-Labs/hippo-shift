import { useMutation, useQuery } from "@tanstack/react-query";
import { Copy, FolderOpen, RefreshCw, Smartphone } from "lucide-react";
import { useState } from "react";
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
  Table,
  Td,
  Textarea,
  type Tone,
} from "../components/ui";
import { useSelectedProject } from "../lib/hooks";
import { api, type FlutterReport } from "../lib/ipc";

function mappingTone(status: string): Tone {
  switch (status) {
    case "mapped":
      return "ok";
    case "laravel_mapped":
      return "info";
    case "rust_missing":
      return "warn";
    default:
      return "bad";
  }
}

function mappingLabel(status: string) {
  switch (status) {
    case "mapped":
      return "mapped";
    case "laravel_mapped":
      return "Laravel mapped";
    case "rust_missing":
      return "Rust missing";
    default:
      return "unmatched";
  }
}

export default function Compatibility() {
  const { projectId } = useSelectedProject();
  const [flutterDir, setFlutterDir] = useState("");
  const [rustDir, setRustDir] = useState("");
  const [report, setReport] = useState<FlutterReport | null>(null);

  const detail = useQuery({
    queryKey: ["project", projectId],
    queryFn: () => api.projectOpen(projectId ?? ""),
    enabled: projectId !== null,
  });

  const scan = useMutation({
    mutationFn: () => {
      if (!projectId) throw new Error("Select the Laravel project first");
      if (!flutterDir.trim()) throw new Error("Choose the Flutter project folder");
      return api.flutterContract(projectId, flutterDir.trim(), rustDir.trim() || undefined);
    },
    onSuccess: (result) => {
      setReport(result);
      toast.success(result.summary);
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const endpoints = detail.data?.endpoints ?? [];

  const choose = async (setter: (value: string) => void) => {
    const directory = await api.pickDirectory();
    if (directory) setter(directory);
  };

  const copyContract = async () => {
    if (!report?.contract_test) return;
    await navigator.clipboard.writeText(report.contract_test);
    toast.success("Contract test copied");
  };

  return (
    <>
      <PageHeader
        title="API Compatibility"
        description="Parse Flutter/Dart HTTP calls and map them to the stored Laravel endpoints and, when supplied, the generated Rust routes."
      />

      <ErrorBox error={detail.error ?? scan.error} />

      <Card
        title="Flutter / Dart contract scan"
        subtitle="Read-only. No Flutter file is modified; the generated contract test is offered as copyable output."
        actions={
          <Button
            busy={scan.isPending}
            disabled={!projectId || !flutterDir.trim()}
            onClick={() => scan.mutate()}
          >
            <RefreshCw className="h-4 w-4" /> Scan calls
          </Button>
        }
      >
        {!projectId ? (
          <Empty
            title="Select the Laravel project first"
            hint="Flutter calls are mapped against the routes stored in the selected project analysis."
          />
        ) : (
          <>
            <div className="grid gap-3 md:grid-cols-2">
              <Field label="Flutter project directory" hint="The folder that contains pubspec.yaml and lib/.">
                <div className="flex gap-2">
                  <Input
                    value={flutterDir}
                    onChange={(event) => setFlutterDir(event.target.value)}
                    placeholder="C:\\work\\mobile-app"
                  />
                  <Button
                    variant="ghost"
                    type="button"
                    onClick={() => void choose(setFlutterDir)}
                  >
                    <FolderOpen className="h-4 w-4" />
                  </Button>
                </div>
              </Field>
              <Field
                label="Generated Rust target (optional)"
                hint="Adds a Rust column by reading src/routes. Leave empty to map Laravel only."
              >
                <div className="flex gap-2">
                  <Input
                    value={rustDir}
                    onChange={(event) => setRustDir(event.target.value)}
                    placeholder="C:\\work\\blog-rust"
                  />
                  <Button variant="ghost" type="button" onClick={() => void choose(setRustDir)}>
                    <FolderOpen className="h-4 w-4" />
                  </Button>
                </div>
              </Field>
            </div>
            <p className="mt-3 flex items-center gap-2 text-xs text-[var(--muted)]">
              <Smartphone className="h-3.5 w-3.5" />
              Detects http, Dio and Request calls, base URLs, path parameters, auth headers,
              refresh-token flows and request body field names.
            </p>
          </>
        )}
      </Card>

      {report ? (
        <div className="mt-4 space-y-4">
          <Card title="Flutter mapping result">
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={report.unmapped === 0 ? "ok" : "warn"}>{report.summary}</Badge>
              <Badge tone="neutral">{report.files_scanned} Dart files</Badge>
              <Badge tone="neutral">{report.calls.length} calls</Badge>
              <Badge tone="neutral">{report.services.length} {report.services.length === 1 ? "service" : "services"}</Badge>
              <Badge tone={report.mapped > 0 ? "ok" : "warn"}>{report.mapped} mapped</Badge>
              <Badge tone={report.unmapped === 0 ? "ok" : "bad"}>{report.unmapped} unmatched</Badge>
              <Badge tone={report.rust_checked ? "ok" : "neutral"}>
                {report.rust_checked ? `${report.rust_present} Rust routes` : "Rust not checked"}
              </Badge>
            </div>
            {report.base_urls.length > 0 ? (
              <p className="mt-3 text-xs text-[var(--muted)]">
                Base URLs: <span className="mono">{report.base_urls.join(", ")}</span>
              </p>
            ) : null}
            <div className="mt-3">
              {report.mappings.length === 0 ? (
                <p className="text-sm text-[var(--muted)]">No HTTP calls were found in Dart files.</p>
              ) : (
                <Table
                  head={[
                    "Service",
                    "Method",
                    "Dart call",
                    "Payload fields",
                    "Laravel endpoint",
                    "Rust route",
                    "Status",
                    "Location",
                  ]}
                >
                  {report.mappings.map((mapping, index) => (
                    <tr key={`${mapping.call.file}-${mapping.call.line}-${index}`}>
                      <Td className="text-xs">{mapping.call.service ?? "—"}</Td>
                      <Td className="mono text-xs font-semibold">{mapping.call.method}</Td>
                      <Td className="mono text-xs">{mapping.call.path}</Td>
                      <Td className="text-xs">
                        {mapping.call.payload_fields.join(", ") || "—"}
                      </Td>
                      <Td className="mono text-xs">
                        {mapping.laravel
                          ? `${mapping.laravel.method} ${mapping.laravel.path}`
                          : "—"}
                      </Td>
                      <Td className="mono text-xs">
                        {mapping.rust ? `${mapping.rust.method} ${mapping.rust.path}` : "—"}
                      </Td>
                      <Td>
                        <Badge tone={mappingTone(mapping.status)}>
                          {mappingLabel(mapping.status)}
                        </Badge>
                      </Td>
                      <Td className="mono text-[11px] text-[var(--muted)]">
                        {mapping.call.file}:{mapping.call.line}
                      </Td>
                    </tr>
                  ))}
                </Table>
              )}
            </div>
          </Card>

          {report.refresh_flows.length > 0 ? (
            <Card title="Refresh-token flows" subtitle="Detected structurally; review before relying on them">
              <Table head={["File", "Line", "Marker"]}>
                {report.refresh_flows.map((flow, index) => (
                  <tr key={`${flow.file}-${flow.line}-${index}`}>
                    <Td className="mono text-xs">{flow.file}</Td>
                    <Td className="text-xs">{flow.line}</Td>
                    <Td className="mono text-xs">{flow.marker}</Td>
                  </tr>
                ))}
              </Table>
            </Card>
          ) : null}

          {report.contract_test ? (
            <Card
              title="Generated contract test"
              subtitle="Smoke test for mapped routes. Add fixtures before asserting payloads; it is not written into the Flutter project."
              actions={
                <Button size="sm" variant="ghost" onClick={() => void copyContract()}>
                  <Copy className="h-3.5 w-3.5" /> Copy
                </Button>
              }
            >
              <Textarea
                readOnly
                rows={12}
                className="mono text-[11px]"
                value={report.contract_test}
              />
            </Card>
          ) : null}
        </div>
      ) : null}

      {projectId ? (
        <div className="mt-4 grid gap-4 xl:grid-cols-[1.6fr_1fr]">
          <Card
            title="Extracted Laravel endpoints"
            subtitle={`${endpoints.length} routes stored for this project`}
          >
            {endpoints.length === 0 ? (
              <Empty
                title="No endpoints recorded"
                hint="Run the project analysis to populate this list."
              />
            ) : (
              <Table head={["Method", "Path", "Handler", "Middleware", "Source"]}>
                {endpoints.map((endpoint) => (
                  <tr key={endpoint.id}>
                    <Td className="mono text-xs font-semibold">{endpoint.method}</Td>
                    <Td className="mono text-xs">{endpoint.path}</Td>
                    <Td className="mono text-xs text-[var(--muted)]">{endpoint.handler ?? "—"}</Td>
                    <Td className="text-xs text-[var(--muted)]">{endpoint.middleware ?? "—"}</Td>
                    <Td className="text-[11px] text-[var(--muted)]">{endpoint.source ?? "—"}</Td>
                  </tr>
                ))}
              </Table>
            )}
          </Card>

          <Card title="What this mapping guarantees">
            <ul className="space-y-2 text-xs text-[var(--muted)]">
              <li>• `/api` is normalized on both sides before matching.</li>
              <li>• Path parameters are compared as segments, not literal IDs.</li>
              <li>• Laravel method/path/handler and generated Rust method/path are shown separately.</li>
              <li>• Unmatched calls are listed explicitly; nothing is silently approximated.</li>
              <li>• Dart bodies, headers and refresh flows are evidence for review, not auto-rewritten.</li>
            </ul>
            <Link
              to="/validation"
              className="mt-3 inline-block text-xs text-[var(--accent)] hover:underline"
            >
              Verify generated Rust routes in Testing & Validation
            </Link>
          </Card>
        </div>
      ) : null}
    </>
  );
}

