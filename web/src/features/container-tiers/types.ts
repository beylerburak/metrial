/** Container capability tier (docs/container-tiers.md); plans offer standard or extended. */
export type ContainerTier = "standard" | "extended" | "trusted"

export type PlanContainerTier = Exclude<ContainerTier, "trusted">
