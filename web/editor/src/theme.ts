import { EditorView } from "@codemirror/view";

const mono = "ui-monospace, 'Cascadia Mono', Menlo, monospace";

/** Colors come from the page's CSS variables. */
export const theme = EditorView.theme({
  "&": { height: "100%", color: "var(--ink)", backgroundColor: "var(--bg)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { overflow: "auto", font: "var(--text-size, 15px) / 1.6 system-ui, sans-serif" },
  ".cm-content": {
    // Fill the pane, so that clicking anywhere below the text puts the cursor in it.
    flexBasis: "0",
    maxWidth: "var(--line-width, 720px)",
    minHeight: "100%",
    margin: "0 auto",
    padding: "28px 32px 40vh",
    caretColor: "var(--ink)",
  },
  ".cm-line": { padding: "0" },
  ".cm-heading": { fontWeight: "650", lineHeight: "1.3", paddingTop: "0.5em" },
  ".cm-h1": { fontSize: "1.65em" },
  ".cm-h2": { fontSize: "1.4em" },
  ".cm-h3": { fontSize: "1.2em" },
  ".cm-h4": { fontSize: "1.08em" },
  ".cm-h6": { color: "var(--muted)" },
  ".cm-em": { fontStyle: "italic" },
  ".cm-strong": { fontWeight: "650" },
  ".cm-strike": { textDecoration: "line-through", color: "var(--muted)" },
  ".cm-link": {
    color: "var(--accent)",
    textDecoration: "underline",
    textUnderlineOffset: "2px",
    cursor: "pointer",
  },
  ".cm-agent": { backgroundColor: "var(--agent)" },
  ".cm-tag": { color: "var(--accent)" },
  ".cm-tooltip": {
    border: "1px solid var(--line)",
    borderRadius: "7px",
    color: "var(--ink)",
    backgroundColor: "var(--bg)",
    boxShadow: "0 6px 20px oklch(0 0 0 / 0.16)",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul": {
    maxHeight: "min(260px, 40vh)",
    padding: "4px",
    fontFamily: "inherit",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li": {
    padding: "4px 8px",
    borderRadius: "4px",
    lineHeight: "1.4",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": {
    color: "var(--ink)",
    backgroundColor: "var(--selected)",
  },
  ".cm-completionDetail": { marginLeft: "1em", fontStyle: "normal", color: "var(--muted)" },
  ".cm-code": {
    fontFamily: mono,
    fontSize: "0.9em",
    padding: "1px 4px",
    borderRadius: "3px",
    backgroundColor: "var(--hover)",
  },
  ".cm-codeblock": {
    fontFamily: mono,
    fontSize: "0.9em",
    padding: "0 12px",
    backgroundColor: "var(--panel)",
  },
  ".cm-bullet": { display: "inline-block", fontSize: "1.3em", lineHeight: "1" },
  ".cm-checkbox": {
    width: "15px",
    height: "15px",
    margin: "0 2px 0 0",
    verticalAlign: "-2px",
    accentColor: "var(--accent)",
  },
});
