import type { Embed, Host } from "@nomoji/editor";
import { commands } from "@nomoji/ipc";
import { drawDiagram } from "../features/diagrams/diagram";
import { title } from "./paths";
import type { Workspace } from "./workspace.svelte";

/** What the editor of a note, which is at `path()`, needs from the app. */
export function createHost(workspace: Workspace, path: () => string): Host {
  return {
    follow: (link, from) => workspace.followLink(from ?? path(), link),
    async embed({ target, wiki }, from): Promise<Embed | null> {
      const result = await commands.embed(from ?? path(), target, wiki);
      if (result.status === "error" || !result.data) return null;
      const embed = result.data;
      if (embed.kind === "image") {
        return { kind: "image", url: `data:${embed.media};base64,${embed.data}` };
      }
      if (embed.kind === "file") return { kind: "file" };
      const heading = target.split("#")[1]?.trim();
      const name = title(embed.path);
      return {
        kind: "note",
        path: embed.path,
        title: heading && !heading.startsWith("^") ? `${name}, ${heading}` : name,
        text: embed.text,
      };
    },
    codeBlock: (language) =>
      workspace.plugins.drawCode(language) ?? (language === "mermaid" ? drawDiagram : null),
    drawn: (element, kind, from) => workspace.plugins.process(element, kind, from),
    math,
  };
}

/** Draws TeX. Loads what that takes the first time. */
async function math(source: string, display: boolean): Promise<HTMLElement> {
  const [{ default: katex }] = await Promise.all([
    import("katex"),
    import("katex/dist/katex.min.css"),
  ]);
  const element = document.createElement("span");
  katex.render(source, element, { displayMode: display, throwOnError: false });
  return element;
}
