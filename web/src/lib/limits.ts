/** Plan limits use 0 = unlimited for every limit (disk, traffic, counts, CPU, memory, backups). */
export function isUnlimited(limit: number): boolean {
  return limit <= 0
}

/** Whether a count limit leaves room for one more item when `used` exist. */
export function hasRoom(limit: number, used: number): boolean {
  return isUnlimited(limit) || used < limit
}
