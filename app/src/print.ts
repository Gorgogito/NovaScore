/** Printing: the same pages as the PDF, put in the document only for the printer (`@media print` in styles.css). */

/** `paper` in hundredths of a millimetre; A4 without it. Opens the print dialog of the system. */
export function printPages(svgs: string[], paper?: { width: number; height: number }) {
  const [width, height] = paper ? [paper.width / 100, paper.height / 100] : [210, 297];
  document.getElementById("print-root")?.remove();
  const root = document.createElement("div");
  root.id = "print-root";
  root.innerHTML = svgs.join("");
  for (const svg of root.querySelectorAll(":scope > svg")) {
    // the page fills the sheet, as in the PDF; it is not the score on screen
    svg.removeAttribute("class");
    svg.setAttribute("preserveAspectRatio", "none");
  }
  const style = document.createElement("style");
  // a hair shorter than the sheet: rounding must not push a blank page after each one
  style.textContent = `@page { size: ${width}mm ${height}mm; margin: 0 } @media print { #print-root > svg { width: ${width}mm; height: ${height - 0.3}mm } }`;
  root.appendChild(style);
  document.body.appendChild(root);
  window.addEventListener("afterprint", () => root.remove(), { once: true });
  window.print();
}
