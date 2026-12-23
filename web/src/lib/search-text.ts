const FOLDED: Record<string, string> = { ı: "i", ø: "o", ß: "ss" }

/** Lower case without accents, so "istanbul" finds "İstanbul" and "sirket" finds "Şirket". */
export function foldText(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/[ıøß]/g, (c) => FOLDED[c])
}

/** 0 = no match. Every word of `query` must occur; a text that starts with the query ranks first. */
export function matchScore(text: string, query: string): number {
  const folded = foldText(text)
  const wanted = foldText(query).trim()
  if (!wanted.split(/\s+/).every((word) => folded.includes(word))) return 0
  return folded.startsWith(wanted) ? 1 : 0.5
}
