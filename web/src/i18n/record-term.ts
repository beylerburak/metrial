import { createContext, useContext } from "react"

/**
 * One engine, two concepts: a record without a customer is a project, one with a customer is that
 * customer's subscription. Texts about a record are written once and read in the open term.
 */
export type RecordTerm = "project" | "subscription"

/** Every form the texts use, as it reads for a project, with its counterpart. */
const FORMS = {
  project: "subscription",
  projects: "subscriptions",
  proje: "abonelik",
  projeyi: "aboneliği",
  projenin: "aboneliğin",
  projeye: "aboneliğe",
  projede: "abonelikte",
  projeyle: "abonelikle",
  projesi: "aboneliği",
  projesiyle: "aboneliğiyle",
  projeler: "abonelikler",
  projeleri: "abonelikleri",
  projelerde: "aboneliklerde",
  projelerinde: "aboneliklerinde",
  // Deploying: "yayın" in projects, the hosting panels' "dağıtım" in subscriptions.
  yayın: "dağıtım",
  yayını: "dağıtımı",
  yayının: "dağıtımın",
  yayınlar: "dağıtımlar",
  yayınla: "dağıt",
  yayınlanan: "dağıtılan",
  yayınlandı: "dağıtıldı",
  yayınlanmadı: "dağıtılmadı",
  yayınlanmaz: "dağıtılmaz",
  "yayına alır": "dağıtır",
} as const

type Form = keyof typeof FORMS
/** `w.project`, `w.Projeyi`…: the word in the term the dictionary is built for. */
export type RecordWords = Readonly<Record<Form | Capitalize<Form>, string>>

const capitalized = (word: string) => word[0].toUpperCase() + word.slice(1)

function wordsFor(term: RecordTerm): RecordWords {
  return Object.fromEntries(
    Object.entries(FORMS).flatMap(([project, subscription]) => {
      const word = term === "project" ? project : subscription
      return [
        [project, word],
        [capitalized(project), capitalized(word)],
      ]
    })
  ) as RecordWords
}

export const RECORD_WORDS: Record<RecordTerm, RecordWords> = {
  project: wordsFor("project"),
  subscription: wordsFor("subscription"),
}

const RecordTermContext = createContext<RecordTerm>("project")

export const RecordTermProvider = RecordTermContext.Provider

/** The term of the open view. */
export function useRecordTerm(): RecordTerm {
  return useContext(RecordTermContext)
}
