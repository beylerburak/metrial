import { mcpSnippet } from "./mcp-snippet"

export const AGENTS = [
  "claude",
  "cursor",
  "vscode",
  "codex",
  "gemini",
  "windsurf",
] as const
export type Agent = (typeof AGENTS)[number]

export function mcpUrl(panelUrl: string): string {
  return `${panelUrl.replace(/\/+$/, "")}/mcp`
}

/**
 * The copyable config for one agent. Formats follow each tool's own docs (see docs/mcp.md,
 * "Connecting an agent"). Codex takes the token from an environment variable
 * (`bearer_token_env_var`); VS Code asks for it once through an `inputs` prompt.
 */
export function agentSnippet(
  agent: Agent,
  panelUrl: string,
  token: string
): string {
  const url = mcpUrl(panelUrl)
  const header = `Bearer ${token}`
  switch (agent) {
    case "claude":
      return mcpSnippet(panelUrl, token)
    case "cursor":
      return json({
        mcpServers: { metrial: { url, headers: { Authorization: header } } },
      })
    case "vscode":
      return json({
        inputs: [
          {
            type: "promptString",
            id: "metrial-token",
            description: "metrial API token",
            password: true,
          },
        ],
        servers: {
          metrial: {
            type: "http",
            url,
            headers: { Authorization: "Bearer ${input:metrial-token}" },
          },
        },
      })
    case "codex":
      return [
        `# shell profile: export METRIAL_TOKEN=${token}`,
        `[mcp_servers.metrial]`,
        `url = "${url}"`,
        `bearer_token_env_var = "METRIAL_TOKEN"`,
      ].join("\n")
    case "gemini":
      return json({
        mcpServers: {
          metrial: { httpUrl: url, headers: { Authorization: header } },
        },
      })
    case "windsurf":
      return json({
        mcpServers: {
          metrial: { serverUrl: url, headers: { Authorization: header } },
        },
      })
  }
}

function json(value: unknown): string {
  return JSON.stringify(value, null, 2)
}

/** Short English prompt to paste into any agent; the token is real only when `token` is. */
export function setupPrompt(panelUrl: string, token: string): string {
  return [
    "metrial is a web-hosting control panel (customers, domains, mail, databases, deployments). Connect to it over MCP.",
    "",
    `MCP URL: ${mcpUrl(panelUrl)} (Streamable HTTP, header "Authorization: Bearer <token>").`,
    `Token: ${token}`,
    "Put the token in your MCP config (the Bearer header, or the token prompt/environment variable your client uses); never echo it back or store it anywhere else.",
    "",
    "First steps:",
    "1. List the available tools.",
    "2. Run the `doctor` tool and report what it finds.",
    "3. Ask me before calling any destructive tool (remove, disconnect, delete); those need `confirm: true`.",
    "",
    "Customers' data is private: read only what the task needs and do not copy it elsewhere.",
  ].join("\n")
}
