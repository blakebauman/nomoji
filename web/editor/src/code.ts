import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";

/** Colors for code. */
export const codeColors = syntaxHighlighting(
  HighlightStyle.define([
    // The language that a block of code says it is in.
    { tag: tags.labelName, color: "var(--muted)" },
    { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: "var(--code-keyword)" },
    { tag: [tags.string, tags.special(tags.string), tags.regexp], color: "var(--code-string)" },
    { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--code-number)" },
    {
      tag: [
        tags.function(tags.variableName),
        tags.definition(tags.variableName),
        tags.typeName,
        tags.className,
        tags.tagName,
        tags.propertyName,
        tags.attributeName,
      ],
      color: "var(--code-name)",
    },
    {
      tag: [tags.lineComment, tags.blockComment, tags.docComment],
      color: "var(--muted)",
      fontStyle: "italic",
    },
  ]),
);
