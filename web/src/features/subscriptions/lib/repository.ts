/** `owner/name` of a clone URL (`git@host:owner/name.git`, `https://host/owner/name`). */
export function shortRepository(url: string): string {
  const path = url
    .replace(/^[a-z+]+:\/\/[^/]+\//i, "")
    .replace(/^[^/]*@?[^/]*:/, "")
    .replace(/\.git\/?$/, "")
    .replace(/^\/+|\/+$/g, "")
  return path.split("/").slice(-2).join("/") || url
}
