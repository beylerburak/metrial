import { createCn } from "cn/config"

/**
 * Class merger aware of the custom tokens declared in the @theme block of
 * index.css, so e.g. `rounded-item` and `rounded-lg` resolve as conflicts.
 */
export const cn = createCn({
  extend: {
    theme: {
      radius: ["kbd", "control", "item", "card-inner", "card-outer", "table"],
      // Type scale additions (xm = 13px): font sizes, not colours.
      text: ["caption", "xm", "2xs", "md"],
      shadow: ["popover-sm", "natural-xs", "natural-md"],
      tracking: ["title"],
    },
  },
})
