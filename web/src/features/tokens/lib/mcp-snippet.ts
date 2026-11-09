/** Token names end up in actor labels: 1-40 characters of a-z, 0-9, `.`, `_`, `-`. */
export const TOKEN_NAME_PATTERN = /^[a-z0-9._-]{1,40}$/

export function validTokenName(name: string): boolean {
  return TOKEN_NAME_PATTERN.test(name)
}

/** `claude mcp add` line for the panel's HTTP MCP endpoint. */
export function mcpSnippet(panelUrl: string, token: string): string {
  const base = panelUrl.replace(/\/+$/, "")
  return `claude mcp add --transport http metrial ${base}/mcp --header "Authorization: Bearer ${token}"`
}

/** Environment for `metrial remote` on another machine. */
export function remoteSnippet(panelUrl: string, token: string): string {
  const base = panelUrl.replace(/\/+$/, "")
  return `METRIAL_URL=${base} METRIAL_TOKEN=${token} metrial remote tools`
}
