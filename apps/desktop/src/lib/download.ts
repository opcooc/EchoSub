/** Trigger a browser/WebView file download from text content (best effort). */
export function downloadTextFile(filename: string, content: string, mime: string): void {
  try {
    if (typeof document === "undefined") return;
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.rel = "noopener";
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  } catch {
    // Download is best-effort.
  }
}
