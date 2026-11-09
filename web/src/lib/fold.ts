// Case- and accent-insensitive text for client-side search ("ayse" finds "Ayşe Yılmaz").
// Same table as src/core/fold.rs: Turkish letters and common Latin accents become ASCII.
const FROM = "İIıŞşĞğÜüÖöÇçÂâÎîÛûÀÁÄÃÅàáäãåÈÉÊËèéêëÌÍÏìíïÒÓÔÕòóôõÙÚùúÑñÝýÿ"
const TO = "iiissgguuooccaaiiuuaaaaaaaaaaeeeeeeeeiiiiiioooooooouuuunnyyy"

const TABLE = new Map<string, string>(
  Array.from(FROM).map((c, i) => [c, TO[i]])
)

/** Lowercases `text` and replaces accented and Turkish letters with their ASCII letter. */
export function fold(text: string): string {
  let out = ""
  for (const c of text) out += TABLE.get(c) ?? c.toLowerCase()
  return out
}
