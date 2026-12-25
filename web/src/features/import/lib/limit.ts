/** Runs at most `max` of the given tasks at once; the others wait their turn. */
export function limiter(max: number) {
  let running = 0
  const waiting: (() => void)[] = []
  return async function <T>(task: () => Promise<T>): Promise<T> {
    if (running >= max) {
      // The finished task hands its place over.
      await new Promise<void>((resolve) => waiting.push(resolve))
    } else {
      running += 1
    }
    try {
      return await task()
    } finally {
      const next = waiting.shift()
      if (next) next()
      else running -= 1
    }
  }
}
