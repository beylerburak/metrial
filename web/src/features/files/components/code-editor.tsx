/**
 * CodeMirror 6 editor. Loaded lazily (see `lazy-code-editor.tsx`) so neither CodeMirror nor
 * any language reaches the main bundle; languages are split further by file extension.
 */
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands"
import {
  bracketMatching,
  foldGutter,
  HighlightStyle,
  indentOnInput,
  StreamLanguage,
  syntaxHighlighting,
  type LanguageSupport,
  type StreamParser,
} from "@codemirror/language"
import {
  highlightSelectionMatches,
  search,
  searchKeymap,
} from "@codemirror/search"
import { Compartment, EditorState, type Extension } from "@codemirror/state"
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view"
import { tags } from "@lezer/highlight"
import { useEffect, useRef } from "react"

import { extension } from "../lib/file-types"

type CodeEditorProps = {
  fileName: string
  initialText: string
  onChange: (text: string) => void
  onSave: () => void
}

const legacy = (parser: Promise<StreamParser<unknown>>) =>
  parser.then((p) => StreamLanguage.define(p))

/** Language by extension, each a separate chunk. */
function loadLanguage(
  name: string
): Promise<LanguageSupport | Extension> | null {
  const lower = name.toLowerCase()
  switch (extension(name)) {
    case "js":
    case "mjs":
    case "cjs":
    case "jsx":
      return import("@codemirror/lang-javascript").then((m) =>
        m.javascript({ jsx: true })
      )
    case "ts":
    case "tsx":
      return import("@codemirror/lang-javascript").then((m) =>
        m.javascript({ jsx: true, typescript: true })
      )
    case "json":
    case "map":
      return import("@codemirror/lang-json").then((m) => m.json())
    case "html":
    case "htm":
    case "vue":
    case "twig":
    case "tpl":
      return import("@codemirror/lang-html").then((m) => m.html())
    case "php":
    case "phtml":
      return import("@codemirror/lang-php").then((m) => m.php())
    case "css":
    case "scss":
    case "less":
      return import("@codemirror/lang-css").then((m) => m.css())
    case "md":
    case "markdown":
      return import("@codemirror/lang-markdown").then((m) => m.markdown())
    case "xml":
    case "svg":
      return import("@codemirror/lang-xml").then((m) => m.xml())
    case "yml":
    case "yaml":
      return import("@codemirror/lang-yaml").then((m) => m.yaml())
    case "py":
      return import("@codemirror/lang-python").then((m) => m.python())
    case "sql":
      return import("@codemirror/lang-sql").then((m) => m.sql())
    case "sh":
    case "bash":
      return legacy(
        import("@codemirror/legacy-modes/mode/shell").then((m) => m.shell)
      )
    case "conf":
      return lower.includes("nginx")
        ? legacy(
            import("@codemirror/legacy-modes/mode/nginx").then((m) => m.nginx)
          )
        : legacy(
            import("@codemirror/legacy-modes/mode/properties").then(
              (m) => m.properties
            )
          )
    case "ini":
    case "env":
    case "htaccess":
    case "toml":
      return legacy(
        import("@codemirror/legacy-modes/mode/properties").then(
          (m) => m.properties
        )
      )
    default:
      return null
  }
}

/** Colors come from the theme tokens, so both themes follow automatically. */
const theme = EditorView.theme({
  "&": {
    height: "100%",
    fontSize: "0.8125rem",
    color: "var(--foreground)",
    backgroundColor: "var(--background)",
  },
  ".cm-scroller": {
    fontFamily: "var(--font-mono)",
    lineHeight: "1.6",
  },
  ".cm-content": { caretColor: "var(--foreground)" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--foreground)" },
  "&.cm-focused": { outline: "none" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection":
    {
      backgroundColor: "var(--gray-alpha-200) !important",
    },
  ".cm-gutters": {
    backgroundColor: "var(--background)",
    color: "var(--muted-foreground)",
    border: "none",
    borderRight: "1px solid var(--gray-alpha-150)",
  },
  ".cm-activeLine": { backgroundColor: "var(--gray-alpha-50)" },
  ".cm-activeLineGutter": {
    backgroundColor: "var(--gray-alpha-100)",
    color: "var(--foreground)",
  },
  ".cm-matchingBracket": {
    backgroundColor: "var(--gray-alpha-200)",
    outline: "none",
  },
  ".cm-searchMatch": { backgroundColor: "var(--gray-alpha-200)" },
  ".cm-panels": {
    backgroundColor: "var(--popover)",
    color: "var(--popover-foreground)",
    borderColor: "var(--gray-alpha-150)",
  },
  ".cm-panel input, .cm-panel button": { fontSize: "0.8125rem" },
  ".cm-textfield": {
    border: "1px solid var(--gray-alpha-200)",
    borderRadius: "var(--radius-sm)",
    backgroundColor: "var(--background)",
  },
  ".cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--gray-alpha-100)",
    border: "1px solid var(--gray-alpha-200)",
    borderRadius: "var(--radius-sm)",
  },
})

const highlight = HighlightStyle.define([
  {
    tag: [tags.keyword, tags.operatorKeyword, tags.modifier],
    color: "var(--chart-1)",
  },
  {
    tag: [tags.string, tags.special(tags.string), tags.regexp],
    color: "var(--chart-2)",
  },
  {
    tag: [tags.number, tags.bool, tags.null, tags.atom],
    color: "var(--chart-3)",
  },
  {
    tag: [tags.function(tags.variableName), tags.function(tags.propertyName)],
    color: "var(--chart-4)",
  },
  {
    tag: [tags.typeName, tags.className, tags.tagName],
    color: "var(--chart-5)",
  },
  { tag: [tags.attributeName, tags.propertyName], color: "var(--chart-4)" },
  {
    tag: [tags.comment, tags.meta],
    color: "var(--muted-foreground)",
    fontStyle: "italic",
  },
  { tag: tags.heading, fontWeight: "600" },
  { tag: tags.link, textDecoration: "underline" },
  { tag: tags.invalid, color: "var(--destructive)" },
])

export default function CodeEditor({
  fileName,
  initialText,
  onChange,
  onSave,
}: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null)
  const callbacks = useRef({ onChange, onSave })

  useEffect(() => {
    callbacks.current = { onChange, onSave }
  }, [onChange, onSave])

  useEffect(() => {
    if (!host.current) return
    const language = new Compartment()
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: initialText,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          foldGutter(),
          history(),
          drawSelection(),
          indentOnInput(),
          bracketMatching(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          search({ top: true }),
          syntaxHighlighting(highlight),
          theme,
          language.of([]),
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => {
                callbacks.current.onSave()
                return true
              },
            },
            indentWithTab,
            ...defaultKeymap,
            ...historyKeymap,
            ...searchKeymap,
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) {
              callbacks.current.onChange(update.state.doc.toString())
            }
          }),
        ],
      }),
    })
    view.focus()
    let alive = true
    void loadLanguage(fileName)?.then((support) => {
      if (alive) {
        view.dispatch({ effects: language.reconfigure(support) })
      }
    })
    return () => {
      alive = false
      view.destroy()
    }
    // The document is owned by CodeMirror after mount; a new file remounts via `key`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return <div ref={host} className="h-full min-h-0 overflow-hidden" />
}
