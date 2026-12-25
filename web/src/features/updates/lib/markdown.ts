/**
 * The small part of Markdown release notes use: headings, paragraphs, nested lists, fenced
 * code, bold, italic, inline code and http(s) links. Everything else stays plain text.
 */
export type Inline =
  | { type: "text"; text: string }
  | { type: "code"; text: string }
  | { type: "bold" | "italic"; children: Inline[] }
  | { type: "link"; href: string; children: Inline[] }

export type ListItem = { content: Inline[]; children: Block[] }

export type Block =
  | { type: "heading"; level: number; content: Inline[] }
  | { type: "paragraph"; content: Inline[] }
  | { type: "code"; text: string }
  | { type: "list"; ordered: boolean; start: number; items: ListItem[] }

const FENCE = /^\s*(```|~~~)/
const HEADING = /^ {0,3}(#{1,6})\s+(.*?)(?:\s+#+)?\s*$/
const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/

const indentOf = (line: string) => line.length - line.trimStart().length

const startsBlock = (line: string) =>
  FENCE.test(line) || HEADING.test(line) || ITEM.test(line)

export function parseMarkdown(source: string): Block[] {
  return parseBlocks(source.replace(/\r\n?/g, "\n").split("\n"))
}

function parseBlocks(lines: string[]): Block[] {
  const blocks: Block[] = []
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    const fence = line.match(FENCE)
    const heading = line.match(HEADING)
    if (!line.trim()) {
      i++
    } else if (fence) {
      const indent = indentOf(line)
      const code: string[] = []
      for (i++; i < lines.length; i++) {
        if (lines[i].trim().startsWith(fence[1])) break
        code.push(lines[i].slice(Math.min(indent, indentOf(lines[i]))))
      }
      i++
      blocks.push({ type: "code", text: code.join("\n") })
    } else if (heading) {
      blocks.push({
        type: "heading",
        level: heading[1].length,
        content: parseInline(heading[2]),
      })
      i++
    } else if (ITEM.test(line)) {
      i = parseList(lines, i, blocks)
    } else {
      const text = [line.trim()]
      for (i++; i < lines.length; i++) {
        if (!lines[i].trim() || startsBlock(lines[i])) break
        text.push(lines[i].trim())
      }
      blocks.push({ type: "paragraph", content: parseInline(text.join(" ")) })
    }
  }
  return blocks
}

/** Reads the list starting at `lines[i]`; returns the index after it. */
function parseList(lines: string[], i: number, blocks: Block[]): number {
  const first = lines[i].match(ITEM)!
  const indent = first[1].length
  const ordered = /\d/.test(first[2])
  const items: ListItem[] = []

  while (i < lines.length) {
    const item = lines[i].match(ITEM)
    if (
      !item ||
      item[1].length > indent + 1 ||
      /\d/.test(item[2]) !== ordered
    ) {
      break
    }
    const text = [item[3].trim()]
    // Wrapped lines of the item's own text.
    for (i++; i < lines.length; i++) {
      if (!lines[i].trim() || startsBlock(lines[i])) break
      text.push(lines[i].trim())
    }
    // Everything indented further belongs to the item (nested lists, code).
    const nested: string[] = []
    while (i < lines.length) {
      if (!lines[i].trim()) {
        const next = lines.slice(i + 1).find((l) => l.trim())
        if (next === undefined || indentOf(next) <= indent + 1) break
      } else if (indentOf(lines[i]) <= indent + 1) {
        break
      }
      nested.push(lines[i])
      i++
    }
    const cut = Math.min(
      ...nested.filter((l) => l.trim()).map((l) => indentOf(l))
    )
    items.push({
      content: parseInline(text.join(" ")),
      children: parseBlocks(nested.map((l) => l.slice(cut))),
    })
    // A blank line between items keeps the list going.
    let next = i
    while (next < lines.length && !lines[next].trim()) next++
    if (next < lines.length && ITEM.test(lines[next])) i = next
  }

  blocks.push({
    type: "list",
    ordered,
    start: ordered ? Number.parseInt(first[2], 10) : 1,
    items,
  })
  return i
}

const INLINE = new RegExp(
  [
    /\\([\\`*_[\]()#+\-.!<>])/u, // 1: escaped character
    /(`+)([\s\S]*?[^`])\2(?!`)/u, // 2, 3: inline code
    /(!?)\[((?:\\.|[^[\]]|\[[^\]]*\])*)\]\(\s*((?:[^\s()]|\([^\s()]*\))+)(?:\s+"[^"]*")?\s*\)/u, // 4, 5, 6: link
    /\*\*(?=\S)([\s\S]*?\S)\*\*(?!\*)/u, // 7: bold
    /(?<![\p{L}\p{N}_])__(?=\S)([\s\S]*?\S)__(?![\p{L}\p{N}_])/u, // 8: bold
    /\*(?=[^\s*])([\s\S]*?[^\s*])\*(?!\*)/u, // 9: italic
    /(?<![\p{L}\p{N}_])_(?=[^\s_])([\s\S]*?[^\s_])_(?![\p{L}\p{N}_])/u, // 10: italic
  ]
    .map((part) => part.source)
    .join("|"),
  "u"
)

export function parseInline(text: string): Inline[] {
  const out: Inline[] = []
  const plain = (value: string) => {
    const last = out[out.length - 1]
    if (last?.type === "text") last.text += value
    else if (value) out.push({ type: "text", text: value })
  }
  let rest = text
  while (rest) {
    const match = INLINE.exec(rest)
    if (!match) {
      plain(rest)
      break
    }
    plain(rest.slice(0, match.index))
    rest = rest.slice(match.index + match[0].length)
    const [whole, escaped, , code, bang, label, href] = match
    const bold = match[7] ?? match[8]
    const italic = match[9] ?? match[10]
    if (escaped !== undefined) plain(escaped)
    else if (code !== undefined) out.push({ type: "code", text: code })
    else if (href !== undefined) {
      // Images and anything but http(s) stay as written.
      if (bang || !/^https?:\/\//i.test(href)) plain(whole)
      else out.push({ type: "link", href, children: parseInline(label) })
    } else if (bold !== undefined) {
      out.push({ type: "bold", children: parseInline(bold) })
    } else {
      out.push({ type: "italic", children: parseInline(italic) })
    }
  }
  return out
}
