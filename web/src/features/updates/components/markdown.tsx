import { Fragment, useMemo, type ReactNode } from "react"

import { inlineLinkClass } from "@/components/shared/page"

import { parseMarkdown, type Block, type Inline } from "../lib/markdown"

/** Renders release notes as React elements (never as HTML). */
export function Markdown({ source }: { source: string }) {
  const blocks = useMemo(() => parseMarkdown(source), [source])
  return (
    <div className="flex flex-col gap-3 text-sm leading-6 break-words">
      {blocks.map(renderBlock)}
    </div>
  )
}

function renderBlock(block: Block, key: number): ReactNode {
  switch (block.type) {
    case "heading": {
      // Under the page's h1, the section's h2 and the release's h3.
      const Tag = block.level <= 3 ? "h4" : "h5"
      return (
        <Tag key={key} className="font-semibold not-first:mt-1">
          {renderInline(block.content)}
        </Tag>
      )
    }
    case "paragraph":
      return <p key={key}>{renderInline(block.content)}</p>
    case "code":
      return (
        <pre
          key={key}
          // Focusable so a keyboard can scroll a long line.
          tabIndex={0}
          className="overflow-x-auto rounded-lg bg-gray-alpha-100 px-3 py-2 font-mono text-xm leading-5 focus-ring"
        >
          <code>{block.text}</code>
        </pre>
      )
    case "list": {
      const Tag = block.ordered ? "ol" : "ul"
      return (
        <Tag
          key={key}
          start={block.ordered ? block.start : undefined}
          className={
            block.ordered
              ? "flex list-decimal flex-col gap-1 pl-5"
              : "flex list-disc flex-col gap-1 pl-5"
          }
        >
          {block.items.map((item, index) => (
            <li key={index} className="marker:text-subtle">
              {renderInline(item.content)}
              {item.children.length ? (
                <div className="mt-1 flex flex-col gap-1">
                  {item.children.map(renderBlock)}
                </div>
              ) : null}
            </li>
          ))}
        </Tag>
      )
    }
  }
}

function renderInline(nodes: Inline[]): ReactNode {
  return nodes.map((node, key) => {
    switch (node.type) {
      case "text":
        return <Fragment key={key}>{node.text}</Fragment>
      case "code":
        return (
          <code
            key={key}
            className="rounded-md bg-gray-alpha-100 px-1 py-0.5 font-mono text-xm"
          >
            {node.text}
          </code>
        )
      case "bold":
        return (
          <strong key={key} className="font-semibold">
            {renderInline(node.children)}
          </strong>
        )
      case "italic":
        return <em key={key}>{renderInline(node.children)}</em>
      case "link":
        return (
          <a
            key={key}
            href={node.href}
            target="_blank"
            rel="noopener noreferrer"
            className={inlineLinkClass}
          >
            {renderInline(node.children)}
          </a>
        )
    }
  })
}
