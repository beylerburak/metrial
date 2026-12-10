export const CARD_W = 224
export const CARD_BODY_H = 90
export const FOOTER_ROW_H = 30
/** Card border (1px top + bottom). */
export const CARD_BORDER = 2
export const GAP_X = 40
export const GAP_Y = 72
/** Space between the graph and the column of unconnected cards. */
export const ISOLATED_GAP_X = 64
export const ISOLATED_GAP_Y = 24
export const CANVAS_PAD = 40

export function cardHeight(footerRows: number): number {
  return CARD_BODY_H + footerRows * FOOTER_ROW_H + CARD_BORDER
}
