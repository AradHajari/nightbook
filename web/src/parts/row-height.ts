/** Every row with a name is so high, so that neither a mouse nor a finger hits the one beside it. */
export const rowHeight = () => (matchMedia("(pointer: coarse)").matches ? 44 : 34)
