import ReactMarkdown from "react-markdown";
import rehypeSanitize from "rehype-sanitize";
import remarkGfm from "remark-gfm";

export function Markdown({ children }: { children: string }) {
  return (
    <div className="space-y-3 text-sm leading-relaxed text-[var(--ink)]">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeSanitize]}
        components={{
          h1: (props) => <h1 className="text-xl font-semibold" {...props} />,
          h2: (props) => <h2 className="mt-4 text-lg font-semibold" {...props} />,
          h3: (props) => <h3 className="mt-3 text-base font-semibold" {...props} />,
          p: (props) => <p className="text-sm text-[var(--muted)]" {...props} />,
          ul: (props) => <ul className="list-disc space-y-1 pl-5" {...props} />,
          ol: (props) => <ol className="list-decimal space-y-1 pl-5" {...props} />,
          li: (props) => <li className="text-sm text-[var(--muted)]" {...props} />,
          code: (props) => (
            <code
              className="mono rounded bg-[var(--panel)] px-1 py-0.5 text-[12px] text-[var(--ink)]"
              {...props}
            />
          ),
          pre: (props) => (
            <pre
              className="mono overflow-x-auto rounded-md border border-[var(--edge)] bg-[var(--bg)] p-3 text-[12px]"
              {...props}
            />
          ),
          a: (props) => (
            <a
              className="text-[var(--accent)] underline"
              target="_blank"
              rel="noreferrer"
              {...props}
            />
          ),
          blockquote: (props) => (
            <blockquote
              className="border-l-2 border-[var(--accent)] pl-3 text-[var(--muted)]"
              {...props}
            />
          ),
          table: (props) => (
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm" {...props} />
            </div>
          ),
          th: (props) => <th className="border-b border-[var(--edge)] px-2 py-1" {...props} />,
          td: (props) => <td className="border-b border-[var(--edge)]/60 px-2 py-1" {...props} />,
        }}
      >
        {children}
      </ReactMarkdown>
    </div>
  );
}
