import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Camera, FileText, Image as ImageIcon, MessageSquare, Paperclip, Plus, Send, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import logo from "../assets/hippo.png";
import { Markdown } from "./markdown";
import { ScreenshotEditor, type ScreenshotDraft } from "./screenshot-editor";
import { Button, Spinner } from "./ui";
import { api, approveScope, type ChatAttachment, type ChatConversation } from "../lib/ipc";
import { useAppStore } from "../stores/app";

const WIDTH_KEY = "hippo-shift-chat-width";

type PendingFile = { id: string; name: string; dataUrl: string; kind: "image" | "document" };

export function ChatRail() {
  const { t } = useTranslation();
  const projectId = useAppStore((state) => state.selectedProjectId);
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(true);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [width, setWidth] = useState(() => Number(localStorage.getItem(WIDTH_KEY)) || 380);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [engineKind, setEngineKind] = useState<"provider" | "agent">("provider");
  const [strategy, setStrategy] = useState("single");
  const [mode, setMode] = useState("ask");
  const [agentKind, setAgentKind] = useState("opencode");
  const [draft, setDraft] = useState("");
  const [screenshot, setScreenshot] = useState<ScreenshotDraft | null>(null);
  const [screenshotOpen, setScreenshotOpen] = useState(false);
  const [files, setFiles] = useState<PendingFile[]>([]);
  const fileInput = useRef<HTMLInputElement>(null);
  const [streaming, setStreaming] = useState("");
  const dragging = useRef(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  const subagents = useQuery({ queryKey: ["subagents"], queryFn: api.subagentsGet });
  const canUseMulti = Boolean(subagents.data?.enabled && subagents.data.agents.length);

  const conversations = useQuery({
    queryKey: ["chat", "conversations", projectId],
    queryFn: () => api.chatConversations(projectId),
  });
  const detail = useQuery({
    queryKey: ["chat", "detail", activeId],
    queryFn: () => api.chatConversationDetail(activeId!),
    enabled: Boolean(activeId),
  });
  const currentMode = detail.data?.conversation.mode;

  useEffect(() => {
    localStorage.setItem(WIDTH_KEY, String(width));
  }, [width]);

  useEffect(() => {
    if (!activeId && conversations.data?.length) {
      setActiveId(conversations.data[0].id);
    }
  }, [activeId, conversations.data]);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    void listen<{ conversation_id: string; delta: string }>("chat://delta", (event) => {
      if (event.payload.conversation_id === activeId) {
        setStreaming((value) => value + event.payload.delta);
      }
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, [activeId]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight });
  }, [detail.data?.messages.length, streaming]);

  const create = useMutation({
    mutationFn: () =>
      api.chatConversationCreate({
        projectId,
        title: t("chat.newChat"),
        mode,
        engineKind,
        strategy,
        agentKind: engineKind === "agent" ? agentKind : null,
      }),
    onSuccess: (conversation) => {
      setActiveId(conversation.id);
      setHistoryOpen(false);
      void queryClient.invalidateQueries({ queryKey: ["chat", "conversations"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const addFiles = async (incoming: FileList | null) => {
    if (!incoming) return;
    const selected = Array.from(incoming);
    for (const file of selected) {
      if (file.size > 8 * 1024 * 1024) {
        toast.error(`${file.name} is larger than 8 MiB`);
        continue;
      }
      if (files.length >= 5) {
        toast.error("Attach at most 5 files");
        break;
      }
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result));
        reader.onerror = () => reject(reader.error ?? new Error("could not read file"));
        reader.readAsDataURL(file);
      }).catch((error: Error) => {
        toast.error(error.message);
        return null;
      });
      if (!dataUrl) continue;
      setFiles((current) => [
        ...current,
        {
          id: crypto.randomUUID(),
          name: file.name,
          dataUrl,
          kind: file.type.startsWith("image/") ? "image" : "document",
        },
      ]);
    }
    if (fileInput.current) fileInput.current.value = "";
  };

  const send = useMutation({
    mutationFn: async () => {
      const text = draft.trim();
      if (!text && !screenshot && files.length === 0) throw new Error(t("chat.placeholder"));
      const planning = mode === "plan" || currentMode === "plan";
      const orchestrate = mode === "orchestrate" || currentMode === "orchestrate";
      const building = mode === "build" || currentMode === "build";
      if ((planning || orchestrate || building) && (screenshot || files.length > 0)) {
        throw new Error(t("chat.planNoAttachment"));
      }
      let conversationId = activeId;
      if (!conversationId) {
        const conversation = await api.chatConversationCreate({
          projectId,
          title: t("chat.newChat"),
          mode,
          engineKind,
          strategy,
          agentKind: engineKind === "agent" ? agentKind : null,
        });
        conversationId = conversation.id;
        setActiveId(conversation.id);
      }
      const attachmentIds: string[] = [];
      if (screenshot) {
        const saved = await api.chatAttachmentSave(
          conversationId,
          screenshot.dataUrl,
          screenshot.annotationsJson,
          screenshot.width,
          screenshot.height,
        );
        attachmentIds.push(saved.id);
      }
      for (const file of files) {
        const saved = await api.chatAttachmentImport(conversationId, file.name, file.dataUrl);
        attachmentIds.push(saved.id);
      }
      setStreaming("");
      if (planning) {
        return api.chatPlan(conversationId, text);
      }
      if (orchestrate) {
        return api.chatOrchestrate(conversationId, text);
      }
      if (building) {
        if (!projectId) throw new Error(t("skills.noProject"));
        const build = await api.chatBuildScope(projectId);
        if (!window.confirm(t("chat.buildConfirm").replace("{{path}}", build.target_dir))) {
          throw new Error(t("skills.cancelled"));
        }
        const approval = await approveScope("cargo_check", build.scope);
        return api.chatBuild(conversationId, text, approval.id);
      }
      return api.chatSend(conversationId, text, attachmentIds);
    },
    onSuccess: () => {
      setDraft("");
      setScreenshot(null);
      setFiles([]);
      setStreaming("");
      void queryClient.invalidateQueries({ queryKey: ["chat"] });
      void queryClient.invalidateQueries({ queryKey: ["plan"] });
      void queryClient.invalidateQueries({ queryKey: ["runs"] });
    },
    onError: (error: Error) => {
      setStreaming("");
      toast.error(error.message);
    },
  });

  const remove = useMutation({
    mutationFn: (id: string) => api.chatConversationDelete(id),
    onSuccess: (_, id) => {
      if (activeId === id) setActiveId(null);
      void queryClient.invalidateQueries({ queryKey: ["chat"] });
    },
    onError: (error: Error) => toast.error(error.message),
  });

  const rename = useMutation({
    mutationFn: (conversation: ChatConversation) => {
      const title = window.prompt(t("chat.rename"), conversation.title)?.trim();
      if (!title) throw new Error("cancelled");
      return api.chatConversationUpdate(
        conversation.id,
        title,
        conversation.mode,
        conversation.engine_kind,
        conversation.strategy,
        conversation.agent_kind,
      );
    },
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["chat"] }),
    onError: (error: Error) => {
      if (error.message !== "cancelled") toast.error(error.message);
    },
  });

  const messages = detail.data?.messages ?? [];
  const current = detail.data?.conversation;

  if (!open) {
    return (
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="flex w-11 shrink-0 flex-col items-center gap-2 border-l border-[var(--edge)] bg-[var(--surface)] py-3 text-[var(--muted)] hover:text-[var(--ink)]"
        aria-label={t("chat.show")}
        title={t("chat.show")}
      >
        <MessageSquare className="h-5 w-5" />
      </button>
    );
  }

  return (
    <aside
      className="relative flex shrink-0 flex-col border-l border-[var(--edge)] bg-[var(--surface)]"
      style={{ width }}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        className="absolute left-0 top-0 h-full w-1 cursor-col-resize hover:bg-[var(--brand)]/30"
        onPointerDown={() => {
          dragging.current = true;
          const move = (event: PointerEvent) => {
            if (!dragging.current) return;
            setWidth(Math.min(640, Math.max(320, window.innerWidth - event.clientX)));
          };
          const up = () => {
            dragging.current = false;
            window.removeEventListener("pointermove", move);
            window.removeEventListener("pointerup", up);
          };
          window.addEventListener("pointermove", move);
          window.addEventListener("pointerup", up);
        }}
      />

      <div className="flex items-center justify-between gap-2 border-b border-[var(--edge)] px-3 py-2">
        <div className="flex min-w-0 items-center gap-2">
          <img src={logo} alt="" className="h-7 w-7 rounded-md object-cover" />
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold leading-tight">Hippo Shift</p>
            <p className="truncate text-[10px] uppercase tracking-widest text-[var(--muted)]">
              {t("common.migrationStudio")}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            className="rounded p-1.5 text-[var(--muted)] hover:bg-[var(--panel)] hover:text-[var(--ink)]"
            onClick={() => setHistoryOpen((value) => !value)}
            aria-label={t("chat.history")}
            title={t("chat.history")}
          >
            <MessageSquare className="h-4 w-4" />
          </button>
          <button
            type="button"
            className="rounded p-1.5 text-[var(--muted)] hover:bg-[var(--panel)] hover:text-[var(--ink)]"
            onClick={() => create.mutate()}
            aria-label={t("chat.newChat")}
            title={t("chat.newChat")}
          >
            <Plus className="h-4 w-4" />
          </button>
          <button
            type="button"
            className="rounded p-1.5 text-[var(--muted)] hover:bg-[var(--panel)] hover:text-[var(--ink)]"
            onClick={() => setOpen(false)}
            aria-label={t("chat.hide")}
            title={t("chat.hide")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {historyOpen ? (
        <div className="max-h-56 overflow-y-auto border-b border-[var(--edge)] p-2">
          {conversations.data?.length ? (
            conversations.data.map((conversation) => (
              <div
                key={conversation.id}
                className={`group flex items-center gap-1 rounded px-2 py-1.5 text-xs ${
                  activeId === conversation.id ? "bg-[var(--panel)]" : "hover:bg-[var(--panel)]/60"
                }`}
              >
                <button
                  className="min-w-0 flex-1 truncate text-left"
                  onClick={() => {
                    setActiveId(conversation.id);
                    setHistoryOpen(false);
                  }}
                >
                  {conversation.title}
                </button>
                <button
                  className="p-1 text-[var(--muted)] hover:text-[var(--ink)]"
                  onClick={() => rename.mutate(conversation)}
                  aria-label={t("chat.rename")}
                >
                  âœŽ
                </button>
                <button
                  className="p-1 text-[var(--muted)] hover:text-[var(--bad)]"
                  onClick={() => {
                    if (window.confirm(t("chat.deleteConfirm"))) remove.mutate(conversation.id);
                  }}
                  aria-label={t("chat.delete")}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            ))
          ) : (
            <p className="px-2 py-3 text-xs text-[var(--muted)]">{t("chat.noConversations")}</p>
          )}
        </div>
      ) : null}

      <div ref={scrollRef} className="thin-scroll min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-3">
        {!activeId && messages.length === 0 ? (
          <div className="mt-8 text-center">
            <p className="text-sm font-medium">{t("chat.empty")}</p>
            <p className="mt-1 text-xs text-[var(--muted)]">{t("chat.emptyHint")}</p>
          </div>
        ) : null}
        {detail.isLoading ? <Spinner /> : null}
        {messages.map((message) => (
          <div
            key={message.id}
            className={`rounded-md px-3 py-2 text-sm ${
              message.role === "user"
                ? "ml-6 bg-[var(--brand)] text-white"
                : "mr-2 bg-[var(--panel)]"
            }`}
          >
            {message.role === "assistant" ? (
              message.content ? (
                <Markdown>{message.content}</Markdown>
              ) : message.status === "streaming" ? (
                <p className="text-xs text-[var(--muted)]">{t("chat.connecting")}</p>
              ) : null
            ) : (
              <p className="whitespace-pre-wrap">{message.content}</p>
            )}
            {message.error ? (
              <p className="mt-1 text-xs text-[var(--bad)]">
                {t("chat.failed")}: {message.error}
              </p>
            ) : null}
            {detail.data?.attachments
              .filter((attachment) => attachment.message_id === message.id)
              .map((attachment) => (
                <AttachmentThumb key={attachment.id} attachment={attachment} />
              ))}
          </div>
        ))}
        {streaming ? (
          <div className="mr-2 rounded-md bg-[var(--panel)] px-3 py-2 text-sm">
            <Markdown>{streaming}</Markdown>
          </div>
        ) : null}
        {send.isPending && !streaming ? (
          <p className="text-xs text-[var(--muted)]">{t("chat.connecting")}</p>
        ) : null}
      </div>

      <div className="border-t border-[var(--edge)] p-3">
        <div className="mb-2 flex items-center gap-2">
          <span className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
            {t("chat.mode")}
          </span>
          <select
            value={current?.mode ?? mode}
            onChange={(event) => {
              const value = event.target.value;
              setMode(value);
              if (!current) return;
              void api.chatConversationUpdate(
                current.id,
                current.title,
                value,
                current.engine_kind,
                current.strategy,
                current.agent_kind,
              ).then(() => queryClient.invalidateQueries({ queryKey: ["chat"] }));
            }}
            className="rounded border border-[var(--edge)] bg-[var(--bg)] px-2 py-1 text-xs"
          >
            <option value="ask">{t("chat.ask")}</option>
            <option value="plan">{t("chat.plan")}</option>
            <option value="orchestrate">{t("chat.orchestrate")}</option>
            <option value="build">{t("chat.build")}</option>
          </select>
          <select
            value={current?.engine_kind ?? engineKind}
            onChange={(event) => {
              const value = event.target.value as "provider" | "agent";
              if (!current) {
                setEngineKind(value);
                return;
              }
              void api
                .chatConversationUpdate(
                  current.id,
                  current.title,
                  current.mode,
                  value,
                  current.strategy,
                  value === "agent" ? current.agent_kind ?? agentKind : null,
                )
                .then(() => queryClient.invalidateQueries({ queryKey: ["chat"] }));
            }}
            className="rounded border border-[var(--edge)] bg-[var(--bg)] px-2 py-1 text-xs"
            aria-label={t("chat.engine")}
          >
            <option value="provider">{t("chat.provider")}</option>
            <option value="agent">{t("chat.agent")}</option>
          </select>
          {canUseMulti && (current?.engine_kind ?? engineKind) === "provider" ? (
            <select
              value={current?.strategy ?? strategy}
              onChange={(event) => {
                const value = event.target.value;
                setStrategy(value);
                if (!current) return;
                void api
                  .chatConversationUpdate(
                    current.id,
                    current.title,
                    current.mode,
                    current.engine_kind,
                    value,
                    current.agent_kind,
                  )
                  .then(() => queryClient.invalidateQueries({ queryKey: ["chat"] }));
              }}
              className="rounded border border-[var(--edge)] bg-[var(--bg)] px-2 py-1 text-xs"
              aria-label="AI strategy"
              title="Single uses the main route; multi uses the configured sub-agents as fallbacks"
            >
              <option value="single">1 agent</option>
              <option value="multi">Multi-agent</option>
            </select>
          ) : null}          {(current?.engine_kind ?? engineKind) === "agent" ? (
            <select
              value={current?.agent_kind ?? agentKind}
              onChange={(event) => {
                const value = event.target.value;
                setAgentKind(value);
                if (!current) return;
                void api
                  .chatConversationUpdate(
                    current.id,
                    current.title,
                    current.mode,
                    "agent",
                    current.strategy,
                    value,
                  )
                  .then(() => queryClient.invalidateQueries({ queryKey: ["chat"] }));
              }}
              className="rounded border border-[var(--edge)] bg-[var(--bg)] px-2 py-1 text-xs"
              aria-label={t("chat.agent")}
            >
              <option value="opencode">OpenCode</option>
              <option value="kilo">Kilo</option>
            </select>
          ) : null}
          <span className="ml-auto text-[11px] text-[var(--muted)]">
            {current?.engine_kind === "agent" || (!current && engineKind === "agent")
              ? `${t("chat.agent")} · ${current?.agent_kind ?? agentKind}`
              : t("chat.provider")}
          </span>
        </div>
        {screenshot ? (
          <div className="mb-2 flex items-start gap-2 rounded-md border border-[var(--edge)] bg-[var(--panel)] p-2">
            <img
              src={screenshot.dataUrl}
              alt={t("chat.attachScreenshot")}
              className="max-h-24 rounded border border-[var(--edge)]"
            />
            <button
              type="button"
              onClick={() => setScreenshot(null)}
              className="ml-auto rounded p-1 text-[var(--muted)] hover:text-[var(--bad)]"
              aria-label={t("chat.removeAttachment")}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}
        {files.map((file) => (
          <div
            key={file.id}
            className="mb-2 flex items-center gap-2 rounded-md border border-[var(--edge)] bg-[var(--panel)] p-2"
          >
            {file.kind === "image" ? (
              <img
                src={file.dataUrl}
                alt={file.name}
                className="max-h-20 max-w-32 rounded border border-[var(--edge)]"
              />
            ) : (
              <FileText className="h-6 w-6 shrink-0 text-[var(--muted)]" />
            )}
            <span className="min-w-0 flex-1 truncate text-xs">{file.name}</span>
            <button
              type="button"
              onClick={() => setFiles((current) => current.filter((item) => item.id !== file.id))}
              className="rounded p-1 text-[var(--muted)] hover:text-[var(--bad)]"
              aria-label={t("chat.removeAttachment")}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ))}
        <div className="flex items-end gap-2">
          <input
            ref={fileInput}
            type="file"
            multiple
            accept="image/png,image/jpeg,image/webp,image/gif,.pdf,.txt,.md,.csv,.json,.yaml,.yml,.doc,.docx,.xls,.xlsx,.ppt,.pptx,.zip,.log"
            className="hidden"
            onChange={(event) => void addFiles(event.target.files)}
          />
          <Button
            variant="ghost"
            onClick={() => fileInput.current?.click()}
            aria-label={t("chat.attachFile")}
            title={t("chat.attachFile")}
          >
            <Paperclip className="h-4 w-4" />
          </Button>
          <Button
            variant="ghost"
            onClick={() => setScreenshotOpen(true)}
            aria-label={t("chat.attachScreenshot")}
            title={t("chat.attachScreenshot")}
          >
            <Camera className="h-4 w-4" />
          </Button>
          <textarea
            rows={2}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                if (!send.isPending) send.mutate();
              }
            }}
            placeholder={t("chat.placeholder")}
            className="thin-scroll max-h-32 min-h-[38px] flex-1 resize-none rounded-md border border-[var(--edge)] bg-[var(--bg)] px-2.5 py-2 text-sm"
          />
          <Button
            onClick={() => send.mutate()}
            busy={send.isPending}
            disabled={!draft.trim() && !screenshot && files.length === 0}
            aria-label={t("chat.send")}
          >
            <Send className="h-4 w-4" />
          </Button>
        </div>
        <p className="mt-1 text-[10px] text-[var(--muted)]">
          {projectId ? "" : t("chat.emptyHint")}
        </p>
      </div>
      <ScreenshotEditor
        open={screenshotOpen}
        onClose={() => setScreenshotOpen(false)}
        onAttach={(value) => {
          setScreenshot(value);
          setScreenshotOpen(false);
        }}
      />
    </aside>
  );
}

function AttachmentThumb({ attachment }: { attachment: ChatAttachment }) {
  const { t } = useTranslation();
  const isImage = attachment.kind === "image" || attachment.kind === "screenshot";
  const data = useQuery({
    queryKey: ["chat-attachment", attachment.id],
    queryFn: () => api.chatAttachmentData(attachment.id),
    staleTime: Infinity,
    enabled: isImage,
  });
  if (!isImage) {
    const name = attachment.path.split(/[\\/]/).pop() ?? attachment.path;
    return (
      <button
        type="button"
        onClick={() => void revealItemInDir(attachment.path)}
        className="mt-2 flex max-w-full items-center gap-2 rounded-md border border-[var(--edge)] bg-[var(--panel)] px-2 py-1.5 text-left text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
      >
        <FileText className="h-4 w-4 shrink-0" />
        <span className="truncate">{name.replace(/^[^-]+-\d+-/, "")}</span>
      </button>
    );
  }
  if (data.error) {
    return <p className="mt-2 text-[11px] text-[var(--bad)]">{t("chat.attachmentFailed")}</p>;
  }
  if (!data.data) {
    return <ImageIcon className="mt-2 h-4 w-4 text-[var(--muted)]" />;
  }
  return (
    <img
      src={data.data}
      alt={t("chat.screenshot")}
      className="mt-2 max-h-56 rounded-md border border-[var(--edge)]"
    />
  );
}





