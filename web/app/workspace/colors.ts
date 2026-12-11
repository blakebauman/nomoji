/** Red, green and blue, from 0 to 1. */
export type Color = readonly [number, number, number];

/** What a CSS color is, from 0 to 1. `element` says whether it is light or dark. */
export function readColor(element: HTMLElement, name: string): Color {
  const probe = document.createElement("span");
  probe.style.color = `var(${name})`;
  element.append(probe);
  const css = getComputedStyle(probe).color;
  probe.remove();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const pen = canvas.getContext("2d");
  if (!pen) return [0.5, 0.5, 0.5];
  pen.fillStyle = css;
  pen.fillRect(0, 0, 1, 1);
  const [red = 0, green = 0, blue = 0] = pen.getImageData(0, 0, 1, 1).data;
  return [red / 255, green / 255, blue / 255];
}
