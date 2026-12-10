// What plugins extend the editor with. They must use the app's own copy for that to work.
import { EditorState, type Extension } from "@codemirror/state";

export * as autocomplete from "@codemirror/autocomplete";
export * as commands from "@codemirror/commands";
export * as language from "@codemirror/language";
export * as state from "@codemirror/state";
export * as view from "@codemirror/view";

/** Throws if `extension` isn't something to extend an editor with. */
export function checkExtension(extension: unknown): Extension {
  EditorState.create({ extensions: extension as Extension });
  return extension as Extension;
}
