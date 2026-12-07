import { useQuery } from "@tanstack/react-query";
import { ArrowRight, Crop, Eraser, Square, Type, Undo2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, Spinner } from "./ui";
import { api, type MonitorInfo, type ScreenshotCapture, type WindowInfo } from "../lib/ipc";

export type ScreenshotDraft = {
  dataUrl: string;
  width: number;
  height: number;
  annotationsJson: string;
};

type Tool = "arrow" | "box" | "text" | "blur";
type Point = { x: number; y: number };
type Annotation =
  | { kind: "arrow" | "box" | "blur"; start: Point; end: Point; color: string }
  | { kind: "text"; at: Point; text: string; color: string };

const TOOLS: { id: Tool; icon: typeof ArrowRight; label: string }[] = [
  { id: "arrow", icon: ArrowRight, label: "Arrow" },
  { id: "box", icon: Square, label: "Box" },
  { id: "text", icon: Type, label: "Text" },
  { id: "blur", icon: Eraser, label: "Blur" },
];

export function ScreenshotEditor({
  open,
  onClose,
  onAttach,
}: {
  open: boolean;
  onClose: () => void;
  onAttach: (draft: ScreenshotDraft) => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"region" | "window" | "full">("region");
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [monitorId, setMonitorId] = useState<number | null>(null);
  const [capture, setCapture] = useState<ScreenshotCapture | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [selection, setSelection] = useState<{ x: number; y: number; w: number; h: number } | null>(
    null,
  );
  const selecting = useRef<Point | null>(null);
  const imageBox = useRef<DOMRect | null>(null);

  const windowsQuery = useQuery({
    queryKey: ["screenshot-windows"],
    queryFn: api.screenshotWindows,
    enabled: open && tab === "window",
  });

  const loadMonitor = useCallback(async (id: number | null) => {
    setBusy(true);
    setError(null);
    try {
      const result = await api.screenshotCapture("monitor", id ?? undefined);
      setCapture(result);
      setSelection(null);
      setEditing(null);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setTab("region");
    setEditing(null);
    setSelection(null);
    setError(null);
    void api
      .screenshotMonitors()
      .then((items) => {
        setMonitors(items);
        const primary = items.find((item) => item.primary) ?? items[0];
        setMonitorId(primary?.id ?? null);
        return loadMonitor(primary?.id ?? null);
      })
      .catch((reason) => setError(String(reason)));
  }, [open, loadMonitor]);

  if (!open) return null;

  const chooseWindow = async (window: WindowInfo) => {
    setBusy(true);
    setError(null);
    try {
      const result = await api.screenshotCapture("window", window.id);
      setCapture(result);
      setEditing(result.data_url);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  const cropSelection = async () => {
    if (!capture || !selection || !imageBox.current) return;
    const box = imageBox.current;
    const ratio = capture.width / box.width;
    const x = Math.max(0, Math.round(selection.x * ratio));
    const y = Math.max(0, Math.round(selection.y * ratio));
    const w = Math.min(capture.width - x, Math.round(selection.w * ratio));
    const h = Math.min(capture.height - y, Math.round(selection.h * ratio));
    if (w < 8 || h < 8) {
      setError(t("screenshot.tooSmall"));
      return;
    }
    const image = await loadImage(capture.data_url);
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const context = canvas.getContext("2d");
    if (!context) return;
    context.drawImage(image, x, y, w, h, 0, 0, w, h);
    setEditing(canvas.toDataURL("image/png"));
  };

  const pointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!imageBox.current) imageBox.current = event.currentTarget.getBoundingClientRect();
    const point = localPoint(event, event.currentTarget);
    selecting.current = point;
    setSelection({ x: point.x, y: point.y, w: 0, h: 0 });
  };

  const pointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!selecting.current) return;
    const point = localPoint(event, event.currentTarget);
    const start = selecting.current;
    setSelection({
      x: Math.min(start.x, point.x),
      y: Math.min(start.y, point.y),
      w: Math.abs(point.x - start.x),
      h: Math.abs(point.y - start.y),
    });
  };

  const pointerUp = () => {
    selecting.current = null;
  };

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/70 p-4">
      <div className="flex max-h-[94vh] w-full max-w-6xl flex-col overflow-hidden rounded-xl border border-[var(--edge)] bg-[var(--surface)] shadow-2xl">
        <header className="flex items-center justify-between border-b border-[var(--edge)] px-4 py-3">
          <div>
            <h2 className="text-sm font-semibold">{t("screenshot.title")}</h2>
            <p className="text-[11px] text-[var(--muted)]">{t("screenshot.hint")}</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("screenshot.close")}
            className="rounded p-1 text-[var(--muted)] hover:bg-[var(--panel)] hover:text-[var(--ink)]"
          >
            <X className="h-4 w-4" />
          </button>
        </header>

        {!editing ? (
          <>
            <div className="flex flex-wrap items-center gap-2 border-b border-[var(--edge)] px-4 py-2">
              {(["region", "window", "full"] as const).map((value) => (
                <Button
                  key={value}
                  size="sm"
                  variant={tab === value ? "subtle" : "ghost"}
                  onClick={() => {
                    setTab(value);
                    setSelection(null);
                    if (value !== "window") void loadMonitor(monitorId);
                  }}
                >
                  {t(`screenshot.${value}`)}
                </Button>
              ))}
              {tab !== "window" ? (
                <select
                  value={monitorId ?? ""}
                  onChange={(event) => {
                    const value = Number(event.target.value);
                    setMonitorId(value);
                    void loadMonitor(value);
                  }}
                  className="ml-auto rounded border border-[var(--edge)] bg-[var(--bg)] px-2 py-1 text-xs"
                  aria-label={t("screenshot.monitor")}
                >
                  {monitors.map((monitor) => (
                    <option key={monitor.id} value={monitor.id}>
                      {monitor.name} · {monitor.width}×{monitor.height}
                    </option>
                  ))}
                </select>
              ) : null}
            </div>
            <div className="thin-scroll min-h-0 flex-1 overflow-auto p-4">
              {busy || windowsQuery.isLoading ? <Spinner label={t("screenshot.capturing")} /> : null}
              {error ? <p className="mb-3 text-xs text-[var(--bad)]">{error}</p> : null}
              {tab === "window" ? (
                <div className="grid gap-2 md:grid-cols-2">
                  {(windowsQuery.data ?? []).map((window) => (
                    <button
                      key={window.id}
                      type="button"
                      onClick={() => void chooseWindow(window)}
                      className="rounded-lg border border-[var(--edge)] bg-[var(--panel)] p-3 text-left hover:border-[var(--brand)]"
                    >
                      <p className="truncate text-sm font-medium">{window.title}</p>
                      <p className="truncate text-[11px] text-[var(--muted)]">
                        {window.app_name} · {window.width}×{window.height}
                      </p>
                    </button>
                  ))}
                  {!(windowsQuery.data ?? []).length && !windowsQuery.isLoading ? (
                    <p className="text-xs text-[var(--muted)]">{t("screenshot.noWindows")}</p>
                  ) : null}
                </div>
              ) : capture ? (
                <div className="space-y-3">
                  {tab === "region" ? (
                    <p className="text-xs text-[var(--muted)]">{t("screenshot.drag")}</p>
                  ) : null}
                  <div
                    ref={(node) => {
                      imageBox.current = node?.getBoundingClientRect() ?? null;
                    }}
                    className="relative mx-auto w-fit max-w-full select-none"
                    onPointerDown={tab === "region" ? pointerDown : undefined}
                    onPointerMove={tab === "region" ? pointerMove : undefined}
                    onPointerUp={tab === "region" ? pointerUp : undefined}
                  >
                    <img
                      src={capture.data_url}
                      alt=""
                      draggable={false}
                      className="max-h-[62vh] max-w-full rounded border border-[var(--edge)]"
                    />
                    {selection ? (
                      <div
                        className="pointer-events-none absolute border-2 border-[var(--brand)] bg-[var(--brand)]/15"
                        style={{
                          left: selection.x,
                          top: selection.y,
                          width: selection.w,
                          height: selection.h,
                        }}
                      />
                    ) : null}
                  </div>
                  <div className="flex justify-end gap-2">
                    {tab === "region" ? (
                      <Button disabled={!selection} onClick={() => void cropSelection()}>
                        <Crop className="h-4 w-4" /> {t("screenshot.crop")}
                      </Button>
                    ) : (
                      <Button onClick={() => setEditing(capture.data_url)}>
                        {t("screenshot.useCapture")}
                      </Button>
                    )}
                  </div>
                </div>
              ) : null}
            </div>
          </>
        ) : (
          <AnnotationEditor
            dataUrl={editing}
            onCancel={() => {
              setEditing(null);
              setSelection(null);
            }}
            onAttach={onAttach}
          />
        )}
      </div>
    </div>
  );
}

function AnnotationEditor({
  dataUrl,
  onCancel,
  onAttach,
}: {
  dataUrl: string;
  onCancel: () => void;
  onAttach: (draft: ScreenshotDraft) => void;
}) {
  const { t } = useTranslation();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const drawing = useRef<Point | null>(null);
  const [tool, setTool] = useState<Tool>("arrow");
  const [color, setColor] = useState("#ef4444");
  const [annotations, setAnnotations] = useState<Annotation[]>([]);
  const [preview, setPreview] = useState<Annotation | null>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });

  useEffect(() => {
    let active = true;
    void loadImage(dataUrl).then((image) => {
      if (!active) return;
      imageRef.current = image;
      setSize({ width: image.naturalWidth, height: image.naturalHeight });
    });
    return () => {
      active = false;
    };
  }, [dataUrl]);

  const redraw = useCallback(() => {
    const canvas = canvasRef.current;
    const image = imageRef.current;
    if (!canvas || !image) return;
    const context = canvas.getContext("2d");
    if (!context) return;
    context.clearRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    for (const annotation of annotations) paint(context, image, annotation, canvas);
    if (preview) paint(context, image, preview, canvas);
  }, [annotations, preview]);

  useEffect(() => {
    if (canvasRef.current && size.width) {
      canvasRef.current.width = size.width;
      canvasRef.current.height = size.height;
      redraw();
    }
  }, [size, redraw]);

  const local = (event: React.PointerEvent<HTMLCanvasElement>): Point => {
    const canvas = event.currentTarget;
    const rect = canvas.getBoundingClientRect();
    return {
      x: ((event.clientX - rect.left) / rect.width) * canvas.width,
      y: ((event.clientY - rect.top) / rect.height) * canvas.height,
    };
  };

  const down = (event: React.PointerEvent<HTMLCanvasElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    drawing.current = local(event);
  };

  const move = (event: React.PointerEvent<HTMLCanvasElement>) => {
    if (!drawing.current || tool === "text") return;
    setPreview({
      kind: tool,
      start: drawing.current,
      end: local(event),
      color,
    });
  };

  const up = (event: React.PointerEvent<HTMLCanvasElement>) => {
    const start = drawing.current;
    drawing.current = null;
    if (!start) return;
    const end = local(event);
    if (tool === "text") {
      const text = window.prompt(t("screenshot.textPrompt"))?.trim();
      if (text) setAnnotations((value) => [...value, { kind: "text", at: start, text, color }]);
      setPreview(null);
      return;
    }
    const distance = Math.hypot(end.x - start.x, end.y - start.y);
    if (distance > 4) {
      setAnnotations((value) => [...value, { kind: tool, start, end, color }]);
    }
    setPreview(null);
  };

  const attach = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const output = document.createElement("canvas");
    output.width = canvas.width;
    output.height = canvas.height;
    output.getContext("2d")?.drawImage(canvas, 0, 0);
    onAttach({
      dataUrl: canvas.toDataURL("image/png"),
      width: canvas.width,
      height: canvas.height,
      annotationsJson: JSON.stringify(annotations),
    });
  };

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-b border-[var(--edge)] px-4 py-2">
        {TOOLS.map(({ id, icon: Icon, label }) => (
          <Button
            key={id}
            size="sm"
            variant={tool === id ? "subtle" : "ghost"}
            onClick={() => setTool(id)}
            title={label}
          >
            <Icon className="h-3.5 w-3.5" /> {label}
          </Button>
        ))}
        <input
          type="color"
          value={color}
          onChange={(event) => setColor(event.target.value)}
          aria-label={t("screenshot.color")}
          className="h-8 w-10 rounded border border-[var(--edge)] bg-transparent"
        />
        <Button
          size="sm"
          variant="ghost"
          disabled={!annotations.length}
          onClick={() => setAnnotations((value) => value.slice(0, -1))}
        >
          <Undo2 className="h-3.5 w-3.5" /> {t("screenshot.undo")}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={!annotations.length}
          onClick={() => setAnnotations([])}
        >
          <Eraser className="h-3.5 w-3.5" /> {t("screenshot.clear")}
        </Button>
      </div>
      <div className="thin-scroll min-h-0 flex-1 overflow-auto p-4">
        <canvas
          ref={canvasRef}
          className="mx-auto max-h-[62vh] max-w-full touch-none rounded border border-[var(--edge)]"
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
        />
        <p className="mt-2 text-center text-[11px] text-[var(--muted)]">
          {t("screenshot.visionWarning")}
        </p>
      </div>
      <footer className="flex justify-end gap-2 border-t border-[var(--edge)] px-4 py-3">
        <Button variant="ghost" onClick={onCancel}>
          {t("screenshot.back")}
        </Button>
        <Button onClick={attach}>{t("screenshot.attach")}</Button>
      </footer>
    </>
  );
}

function paint(
  context: CanvasRenderingContext2D,
  image: HTMLImageElement,
  annotation: Annotation,
  canvas: HTMLCanvasElement,
) {
  const scale = Math.max(1.5, canvas.width / 900);
  context.save();
  context.strokeStyle = annotation.color;
  context.fillStyle = annotation.color;
  context.lineWidth = scale * 2;
  if (annotation.kind === "blur") {
    const x = Math.min(annotation.start.x, annotation.end.x);
    const y = Math.min(annotation.start.y, annotation.end.y);
    const width = Math.abs(annotation.end.x - annotation.start.x);
    const height = Math.abs(annotation.end.y - annotation.start.y);
    context.beginPath();
    context.rect(x, y, width, height);
    context.clip();
    context.filter = "blur(10px)";
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
  } else if (annotation.kind === "box") {
    context.strokeRect(
      annotation.start.x,
      annotation.start.y,
      annotation.end.x - annotation.start.x,
      annotation.end.y - annotation.start.y,
    );
  } else if (annotation.kind === "arrow") {
    context.beginPath();
    context.moveTo(annotation.start.x, annotation.start.y);
    context.lineTo(annotation.end.x, annotation.end.y);
    context.stroke();
    const angle = Math.atan2(annotation.end.y - annotation.start.y, annotation.end.x - annotation.start.x);
    const head = 12 * scale;
    context.beginPath();
    context.moveTo(annotation.end.x, annotation.end.y);
    context.lineTo(
      annotation.end.x - head * Math.cos(angle - Math.PI / 6),
      annotation.end.y - head * Math.sin(angle - Math.PI / 6),
    );
    context.lineTo(
      annotation.end.x - head * Math.cos(angle + Math.PI / 6),
      annotation.end.y - head * Math.sin(angle + Math.PI / 6),
    );
    context.closePath();
    context.fill();
  } else if (annotation.kind === "text") {
    context.font = `600 ${Math.max(16, 22 * scale)}px system-ui, sans-serif`;
    context.fillText(annotation.text, annotation.at.x, annotation.at.y);
  }
  context.restore();
}

function localPoint(event: React.PointerEvent<HTMLDivElement>, element: HTMLElement): Point {
  const rect = element.getBoundingClientRect();
  return { x: event.clientX - rect.left, y: event.clientY - rect.top };
}

function loadImage(source: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("cannot load the screenshot"));
    image.src = source;
  });
}
